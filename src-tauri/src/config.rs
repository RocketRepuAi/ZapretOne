use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub selected_strategy: Option<String>,
    pub cloudflare_mode: String,
    pub cloudflare_protocol: String,
    pub game_filter_enabled: bool,
    pub youtube_ws_mode: String,
    pub auto_start: bool,
    pub start_minimized: bool,
    pub auto_connect: bool,
    pub auto_check_updates: bool,
    pub minimize_to_tray: bool,
    pub fast_reconnect_enabled: bool,
    pub warm_standby_secs: u64,
    pub test_url: String,
    pub installed_zapret_version: Option<String>,
    pub onboarding_completed: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            selected_strategy: None,
            cloudflare_mode: "warp".to_string(),
            cloudflare_protocol: "auto".to_string(),
            game_filter_enabled: false,
            youtube_ws_mode: "ws-disorder".to_string(),
            auto_start: false,
            start_minimized: true,
            auto_connect: false,
            auto_check_updates: true,
            minimize_to_tray: true,
            fast_reconnect_enabled: true,
            warm_standby_secs: 60,
            test_url: "https://discord.com/api/v10/gateway".to_string(),
            installed_zapret_version: None,
            onboarding_completed: false,
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("ZapretOne");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn zapret_stderr_log_path() -> PathBuf {
    app_data_dir().join("zapret_stderr.log")
}

fn path_needs_ascii_fallback(path: &std::path::Path) -> bool {
    let s = path.to_string_lossy();
    !s.is_ascii() || s.contains(' ')
}

/// Returns an ASCII-safe directory for Zapret binaries/drivers (Cygwin winws2.exe and WinDivert
/// fail with exit code 2 when paths contain Cyrillic/non-ASCII characters).
fn zapret_root_base() -> PathBuf {
    let default_dir = app_data_dir();

    #[cfg(target_os = "windows")]
    {
        if path_needs_ascii_fallback(&default_dir) {
            let program_data = std::env::var("ProgramData")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| r"C:\ProgramData".to_string());
            let safe_dir = PathBuf::from(program_data).join("ZapretOne");
            if fs::create_dir_all(&safe_dir).is_ok() {
                // One-time migration if zapret was previously installed under a Cyrillic user profile
                let old_zapret = default_dir.join("zapret");
                let new_zapret = safe_dir.join("zapret");
                if old_zapret.exists() && !new_zapret.exists() {
                    let _ = fs::rename(&old_zapret, &new_zapret);
                }
                return safe_dir;
            }
        }
    }

    default_dir
}

pub fn zapret_dir() -> PathBuf {
    zapret_root_base().join("zapret")
}

pub fn zapret_backup_dir() -> PathBuf {
    zapret_root_base().join("zapret_backup")
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<AppConfig>(&content) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))
}
