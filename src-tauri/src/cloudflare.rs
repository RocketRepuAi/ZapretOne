use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

const CLOUDFLARE_MSI_URL: &str = "https://1111-releases.cloudflareclient.com/win/latest";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum WarpStatus {
    Connected,
    Connecting,
    Disconnected,
    RegistrationMissing,
    NotInstalled,
    Unknown(String),
}

use std::sync::Mutex;

static CACHED_WARP_CLI: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn find_warp_cli() -> Option<PathBuf> {
    if let Ok(guard) = CACHED_WARP_CLI.lock() {
        if let Some(ref cached) = *guard {
            if cached == Path::new("warp-cli") || cached.exists() {
                return Some(cached.clone());
            }
        }
    }

    let found = find_warp_cli_uncached();
    if let Some(ref path) = found {
        if let Ok(mut guard) = CACHED_WARP_CLI.lock() {
            *guard = Some(path.clone());
        }
    }
    found
}

fn find_warp_cli_uncached() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let candidates = [
            r"C:\Program Files\Cloudflare\Cloudflare WARP\warp-cli.exe",
            r"C:\Program Files\Cloudflare\Cloudflare One\warp-cli.exe",
            r"C:\Program Files (x86)\Cloudflare\Cloudflare WARP\warp-cli.exe",
        ];
        for path in candidates {
            let p = PathBuf::from(path);
            if p.exists() {
                return Some(p);
            }
        }
    }

    // Fallback to PATH lookup
    let mut cmd = Command::new("warp-cli");
    cmd.arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    if cmd.status().map(|s| s.success()).unwrap_or(false) {
        return Some(PathBuf::from("warp-cli"));
    }

    None
}

pub fn is_cloudflare_installed() -> bool {
    find_warp_cli().is_some()
}

fn run_warp_cli_with(cli: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(cli);
    cmd.arg("--accept-tos")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Не удалось запустить warp-cli: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if output.status.success() {
        Ok(if stdout.is_empty() { stderr } else { stdout })
    } else {
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(msg)
    }
}

fn run_warp_cli(args: &[&str]) -> Result<String, String> {
    let cli = find_warp_cli()
        .ok_or_else(|| "Cloudflare One Client (warp-cli) не найден в системе".to_string())?;
    run_warp_cli_with(&cli, args)
}

pub fn get_status() -> WarpStatus {
    let Some(cli) = find_warp_cli() else {
        return WarpStatus::NotInstalled;
    };

    match run_warp_cli_with(&cli, &["status"]) {
        Ok(out) => parse_warp_status(&out),
        Err(err) => {
            let lower = err.to_lowercase();
            if lower.contains("registration") || lower.contains("missing") {
                WarpStatus::RegistrationMissing
            } else {
                WarpStatus::Unknown(err)
            }
        }
    }
}

fn parse_warp_status(output: &str) -> WarpStatus {
    let lower = output.to_lowercase();
    if lower.contains("registration missing") || lower.contains("no registration") {
        WarpStatus::RegistrationMissing
    } else if lower.contains("mitm") || lower.contains("cf_happy_eyeballs_mitm") {
        WarpStatus::Unknown(
            "Обнаружена подмена сертификата (MITM). Добавьте warp-svc.exe в исключения проверки HTTPS в антивирусе (например, Kaspersky) и включите Game Filter."
                .to_string(),
        )
    } else if lower.contains("status update: connected")
        || (lower.contains("connected") && !lower.contains("disconnected") && !lower.contains("unable"))
    {
        WarpStatus::Connected
    } else if lower.contains("connecting") {
        WarpStatus::Connecting
    } else if lower.contains("unable") || lower.contains("blocked") || lower.contains("reason:") {
        WarpStatus::Unknown(output.lines().take(2).collect::<Vec<_>>().join(" ").trim().to_string())
    } else if lower.contains("disconnected") {
        WarpStatus::Disconnected
    } else {
        WarpStatus::Unknown(output.to_string())
    }
}

pub fn ensure_registered() -> Result<(), String> {
    let reg = run_warp_cli(&["registration", "show"]);
    if reg.is_ok() {
        return Ok(());
    }
    // Create free consumer WARP registration automatically
    run_warp_cli(&["registration", "new"]).map(|_| ())
}

pub fn set_mode(mode: &str) -> Result<(), String> {
    let valid_mode = match mode {
        "warp" | "doh" | "warp+doh" | "dot" | "warp+dot" => mode,
        _ => "warp",
    };
    run_warp_cli(&["mode", valid_mode]).map(|_| ())
}

pub fn set_tunnel_protocol(protocol: &str) -> Result<(), String> {
    match protocol {
        "MASQUE" | "masque" => run_warp_cli(&["tunnel", "protocol", "set", "MASQUE"]).map(|_| ()),
        "WireGuard" | "wireguard" => {
            run_warp_cli(&["tunnel", "protocol", "set", "WireGuard"]).map(|_| ())
        }
        _ => Ok(()),
    }
}

pub fn connect() -> Result<String, String> {
    run_warp_cli(&["connect"])
}

pub fn disconnect() -> Result<String, String> {
    run_warp_cli(&["disconnect"])
}

/// Installs Cloudflare One Client (WARP) automatically on Windows
/// First tries winget, then falls back to downloading the official MSI installer.
pub async fn install_cloudflare_client() -> Result<String, String> {
    #[cfg(not(target_os = "windows"))]
    {
        Err("Автоустановка Cloudflare One Client поддерживается только на Windows".to_string())
    }

    #[cfg(target_os = "windows")]
    {
        // Try winget first for a clean silent installation
        let winget_res = Command::new("winget")
            .args([
                "install",
                "--id",
                "Cloudflare.Warp",
                "--exact",
                "--accept-source-agreements",
                "--accept-package-agreements",
                "--silent",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        if let Ok(out) = winget_res {
            if out.status.success() && is_cloudflare_installed() {
                return Ok("Cloudflare One Client установлен через winget".to_string());
            }
        }

        // Fallback: download official MSI directly from Cloudflare
        let client = reqwest::Client::builder()
            .user_agent("ZapretOne/1.0")
            .timeout(std::time::Duration::from_secs(180))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        let resp = client
            .get(CLOUDFLARE_MSI_URL)
            .send()
            .await
            .map_err(|e| format!("Не удалось скачать установщик Cloudflare: {e}"))?;

        if !resp.status().is_success() {
            return Err(format!(
                "Ошибка скачивания установщика Cloudflare (код {})",
                resp.status()
            ));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Ошибка чтения установщика Cloudflare: {e}"))?;

        let msi_path = crate::config::app_data_dir().join("Cloudflare_WARP_Installer.msi");
        std::fs::write(&msi_path, &bytes)
            .map_err(|e| format!("Не удалось сохранить MSI: {e}"))?;

        let status = Command::new("msiexec")
            .args(["/i", &msi_path.to_string_lossy(), "/qb", "/norestart"])
            .status()
            .map_err(|e| format!("Не удалось запустить msiexec: {e}"))?;

        let _ = std::fs::remove_file(&msi_path);

        if status.success() {
            Ok("Cloudflare One Client успешно установлен".to_string())
        } else {
            Err(format!(
                "Установщик Cloudflare завершился с кодом {:?}",
                status.code()
            ))
        }
    }
}
