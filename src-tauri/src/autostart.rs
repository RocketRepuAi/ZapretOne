#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const AUTOSTART_TASK_NAME: &str = "ZapretOne";
pub const AUTOSTART_ARG: &str = "--autostart";

/// Escapes XML special characters for Task Scheduler task definition.
fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Builds a Windows Task Scheduler 1.2 XML definition that runs ZapretOne at user logon
/// with HighestAvailable privileges (required because ZapretOne uses WinDivert / requireAdministrator),
/// without battery restrictions or the default 72-hour execution limit.
pub fn build_task_xml(exe_path: &str, working_dir: &str, user_id: Option<&str>) -> String {
    let exe_xml = xml_escape(exe_path);
    let dir_xml = xml_escape(working_dir);
    let user_block = match user_id.filter(|s| !s.trim().is_empty()) {
        Some(uid) => format!("<UserId>{}</UserId>\n      ", xml_escape(uid)),
        None => String::new(),
    };
    let trigger_user = match user_id.filter(|s| !s.trim().is_empty()) {
        Some(uid) => format!("\n      <UserId>{}</UserId>", xml_escape(uid)),
        None => String::new(),
    };

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Автозапуск ZapretOne при входе в Windows</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>{trigger_user}
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      {user_block}<LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe_xml}</Command>
      <Arguments>{AUTOSTART_ARG}</Arguments>
      <WorkingDirectory>{dir_xml}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Checks if the current process was launched with the `--autostart` CLI flag.
pub fn launched_from_autostart() -> bool {
    std::env::args().any(|arg| arg == AUTOSTART_ARG)
}

/// Returns whether the Windows Task Scheduler autostart entry currently exists.
pub fn is_autostart_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        Command::new("schtasks")
            .args(["/Query", "/TN", AUTOSTART_TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Enables or disables system autostart via Windows Task Scheduler (with HighestAvailable privileges).
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        if !enabled {
            let output = Command::new("schtasks")
                .args(["/Delete", "/TN", AUTOSTART_TASK_NAME, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .output()
                .map_err(|e| format!("Не удалось запустить schtasks: {e}"))?;

            // If task didn't exist, deleting it returns non-zero — treat as success if it's gone
            if output.status.success() || !is_autostart_enabled() {
                return Ok(());
            }

            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(format!("Не удалось отключить автозапуск: {stderr}"));
        }

        let exe_path = std::env::current_exe()
            .map_err(|e| format!("Не удалось определить путь к ZapretOne.exe: {e}"))?;
        let exe_str = exe_path.to_string_lossy().to_string();
        let working_dir = exe_path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let user_id = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(domain), Ok(user)) if !domain.is_empty() && !user.is_empty() => {
                Some(format!("{domain}\\{user}"))
            }
            (_, Ok(user)) if !user.is_empty() => Some(user),
            _ => None,
        };

        let xml_content = build_task_xml(&exe_str, &working_dir, user_id.as_deref());
        let xml_path = crate::config::app_data_dir().join("autostart_task.xml");
        std::fs::write(&xml_path, xml_content.as_bytes())
            .map_err(|e| format!("Не удалось записать XML задачи автозапуска: {e}"))?;

        let xml_output = Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                AUTOSTART_TASK_NAME,
                "/XML",
                &xml_path.to_string_lossy(),
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output();

        let _ = std::fs::remove_file(&xml_path);

        if let Ok(out) = xml_output {
            if out.status.success() {
                return Ok(());
            }
        }

        // Fallback to direct CLI flags if XML import failed on a restricted policy
        let task_run = format!("\"{exe_str}\" {AUTOSTART_ARG}");
        let fallback = Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                AUTOSTART_TASK_NAME,
                "/TR",
                &task_run,
                "/SC",
                "ONLOGON",
                "/RL",
                "HIGHEST",
                "/F",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("Не удалось создать задачу автозапуска: {e}"))?;

        if fallback.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&fallback.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&fallback.stdout).trim().to_string();
            Err(format!(
                "Ошибка настройки автозапуска: {}",
                if !err.is_empty() { err } else { out }
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_xml_escape() {
        assert_eq!(
            xml_escape(r#"C:\Program Files\A&B\"Zapret"<1>"#),
            r#"C:\Program Files\A&amp;B\&quot;Zapret&quot;&lt;1&gt;"#
        );
    }

    #[test]
    fn test_build_task_xml_contains_required_flags() {
        let xml = build_task_xml(
            r"C:\Program Files\ZapretOne\ZapretOne.exe",
            r"C:\Program Files\ZapretOne",
            Some(r"DESKTOP\User"),
        );
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<Arguments>--autostart</Arguments>"));
        assert!(xml.contains(r"<UserId>DESKTOP\User</UserId>"));
    }
}
