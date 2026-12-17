use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppConfig {
    pub selected_strategy: Option<String>,
    pub cloudflare_mode: String,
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

pub fn zapret_dir() -> PathBuf {
    app_data_dir().join("zapret")
}

pub fn zapret_backup_dir() -> PathBuf {
    app_data_dir().join("zapret_backup")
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
