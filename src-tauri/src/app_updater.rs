use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

pub const APP_REPO: &str = "RocketRepuAi/ZapretOne";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppReleaseInfo {
    pub current_version: String,
    pub latest_version: String,
    pub installer_url: Option<String>,
    pub html_url: String,
    pub update_available: bool,
}

fn parse_semver(v: &str) -> Vec<u32> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|part| {
            part.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        })
        .collect()
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let cur = parse_semver(current);
    let lat = parse_semver(latest);
    let len = cur.len().max(lat.len());
    for i in 0..len {
        let c = *cur.get(i).unwrap_or(&0);
        let l = *lat.get(i).unwrap_or(&0);
        if l > c {
            return true;
        }
        if l < c {
            return false;
        }
    }
    false
}

/// Checks the latest published GitHub Release for ZapretOne using the rate-limit-free
/// web /releases/latest redirect (works reliably even over shared Cloudflare WARP IPs).
pub async fn fetch_latest_app_release() -> Result<AppReleaseInfo, String> {
    let client = reqwest::Client::builder()
        .user_agent("ZapretOne/1.0")
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let latest_url = format!("https://github.com/{APP_REPO}/releases/latest");
    let resp = client
        .get(&latest_url)
        .send()
        .await
        .map_err(|e| format!("Не удалось проверить обновления ZapretOne: {e}"))?;

    if resp.status().as_u16() == 404 {
        return Err(
            "Релиз не найден (404). Убедитесь, что репозиторий публичный и опубликован хотя бы один релиз."
                .to_string(),
        );
    }

    if !resp.status().is_success() {
        return Err(format!("GitHub вернул статус {}", resp.status()));
    }

    let final_url = resp.url().to_string();
    let tag = final_url
        .split("/releases/tag/")
        .nth(1)
        .map(|s| s.split(['?', '#']).next().unwrap_or(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Опубликованных релизов пока нет (перенаправление не содержит тег версии)."
                .to_string()
        })?;

    let expanded_url = format!("https://github.com/{APP_REPO}/releases/expanded_assets/{tag}");
    let mut exe_url: Option<String> = None;
    let mut msi_url: Option<String> = None;

    if let Ok(assets_resp) = client.get(&expanded_url).send().await {
        if let Ok(html) = assets_resp.text().await {
            for part in html.split("href=\"") {
                if let Some(href) = part.split('"').next() {
                    if !href.contains("/releases/download/") {
                        continue;
                    }
                    let full = if href.starts_with("http") {
                        href.to_string()
                    } else {
                        format!("https://github.com{href}")
                    };
                    let lower = full.to_lowercase();
                    if lower.ends_with(".exe") {
                        exe_url = Some(full);
                        break;
                    } else if lower.ends_with(".msi") && msi_url.is_none() {
                        msi_url = Some(full);
                    }
                }
            }
        }
    }

    let clean_latest = tag.trim_start_matches(['v', 'V']).to_string();
    let update_available = is_newer_version(CURRENT_VERSION, &clean_latest);

    Ok(AppReleaseInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: clean_latest,
        installer_url: exe_url.or(msi_url),
        html_url: final_url,
        update_available,
    })
}

pub async fn download_app_installer<F>(url: &str, on_progress: F) -> Result<PathBuf, String>
where
    F: Fn(u8),
{
    let client = reqwest::Client::builder()
        .user_agent("ZapretOne/1.0")
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Ошибка скачивания установщика: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Сервер вернул ошибку {} при скачивании установщика",
            resp.status()
        ));
    }

    let total_size = resp.content_length().unwrap_or(0);
    let ext = if url.to_lowercase().ends_with(".msi") {
        "msi"
    } else {
        "exe"
    };
    let dest = std::env::temp_dir().join(format!("ZapretOne_Update_Setup.{ext}"));
    let mut file =
        File::create(&dest).map_err(|e| format!("Не удалось создать временный файл: {e}"))?;

    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    on_progress(5);

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Ошибка загрузки файла: {e}"))?;
        file.write_all(&bytes)
            .map_err(|e| format!("Ошибка записи на диск: {e}"))?;
        downloaded += bytes.len() as u64;
        if total_size > 0 {
            let pct = ((downloaded as f64 / total_size as f64) * 90.0) as u8;
            on_progress(5 + pct.min(90));
        }
    }
    drop(file);
    on_progress(100);
    Ok(dest)
}

fn ps_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Builds a self-deleting PowerShell script that waits for the current ZapretOne process to exit,
/// runs the NSIS (`/S`) or MSI (`/qn`) installer silently in place, relaunches ZapretOne,
/// and removes the temporary installer and script.
pub fn build_silent_update_script(
    current_pid: u32,
    installer_path: &str,
    exe_path: &str,
    is_msi: bool,
) -> String {
    let installer_q = ps_single_quote(installer_path);
    let exe_q = ps_single_quote(exe_path);
    let is_msi_ps = if is_msi { "$true" } else { "$false" };

    format!(
        "\u{FEFF}$ErrorActionPreference = 'SilentlyContinue'\r\n\
$oldPid = {current_pid}\r\n\
$installer = {installer_q}\r\n\
$exePath = {exe_q}\r\n\
$isMsi = {is_msi_ps}\r\n\
\r\n\
try {{\r\n\
    $proc = Get-Process -Id $oldPid -ErrorAction SilentlyContinue\r\n\
    if ($proc) {{ $proc.WaitForExit(15000) | Out-Null }}\r\n\
}} catch {{}}\r\n\
Start-Sleep -Milliseconds 400\r\n\
\r\n\
if ($isMsi) {{\r\n\
    Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', $installer, '/qn', '/norestart') -Wait -WindowStyle Hidden\r\n\
}} else {{\r\n\
    Start-Process -FilePath $installer -ArgumentList @('/S') -Wait -WindowStyle Hidden\r\n\
}}\r\n\
\r\n\
Start-Sleep -Milliseconds 800\r\n\
$running = Get-Process -Name 'ZapretOne' -ErrorAction SilentlyContinue\r\n\
if (-not $running) {{\r\n\
    if (Test-Path -LiteralPath $exePath) {{\r\n\
        Start-Process -FilePath $exePath\r\n\
    }} elseif (Test-Path -LiteralPath 'C:\\Program Files\\ZapretOne\\ZapretOne.exe') {{\r\n\
        Start-Process -FilePath 'C:\\Program Files\\ZapretOne\\ZapretOne.exe'\r\n\
    }}\r\n\
}}\r\n\
\r\n\
Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue\r\n\
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue\r\n"
    )
}

#[cfg(target_os = "windows")]
pub fn launch_silent_self_update(installer_path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить путь к ZapretOne.exe: {e}"))?;
    let is_msi = installer_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);

    let script_content = build_silent_update_script(
        std::process::id(),
        &installer_path.to_string_lossy(),
        &current_exe.to_string_lossy(),
        is_msi,
    );

    let script_path = std::env::temp_dir().join("ZapretOne_SilentUpdate.ps1");
    std::fs::write(&script_path, script_content.as_bytes())
        .map_err(|e| format!("Не удалось создать скрипт обновления: {e}"))?;

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
            &script_path.to_string_lossy(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Не удалось запустить тихое обновление: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ps_single_quote_escaping() {
        assert_eq!(ps_single_quote(r"C:\Users\O'Connor\App.exe"), r"'C:\Users\O''Connor\App.exe'");
    }

    #[test]
    fn test_build_silent_update_script_has_bom_and_relaunch() {
        let script = build_silent_update_script(
            4242,
            r"C:\Users\Иван\AppData\Local\Temp\ZapretOne_Update_Setup.exe",
            r"C:\Program Files\ZapretOne\ZapretOne.exe",
            false,
        );
        assert!(script.starts_with('\u{FEFF}'));
        assert!(script.contains("$oldPid = 4242"));
        assert!(script.contains("'/S'"));
        assert!(script.contains("Start-Process -FilePath $exePath"));
        assert!(script.contains(r"C:\Users\Иван\AppData\Local\Temp\ZapretOne_Update_Setup.exe"));
    }
}
