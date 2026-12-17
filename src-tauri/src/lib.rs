mod app_updater;
mod autostart;
mod cloudflare;
mod config;
mod zapret;

use app_updater::AppReleaseInfo;
use chrono::Local;
use cloudflare::WarpStatus;
use config::{load_config, save_config, AppConfig};
use serde::{Deserialize, Serialize};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tokio::sync::Mutex;
use zapret::ZapretReleaseInfo;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionPhase {
    Disconnected,
    StartingZapret,
    ConnectingCloudflare,
    Probing,
    Connected,
    Disconnecting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentStatus {
    pub zapret_installed: bool,
    pub cloudflare_installed: bool,
    pub zapret_version: Option<String>,
    pub strategies: Vec<String>,
    pub warp_status: WarpStatus,
    pub has_backup: bool,
    pub zapret_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    pub phase: ConnectionPhase,
    pub active_strategy: Option<String>,
    pub latency_ms: Option<u64>,
    pub error_message: Option<String>,
    pub warp_status: WarpStatus,
    pub standby_strategy: Option<String>,
    pub standby_expires_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub strategy: String,
    pub success: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeProgressPayload {
    pub current_index: usize,
    pub total: usize,
    pub current_strategy: String,
    pub results: Vec<ProbeResult>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZapretFingerprint {
    pub strategy: String,
    pub game_filter_enabled: bool,
    pub youtube_ws_mode: String,
}

pub struct ManagedZapret {
    pub child: Child,
    pub fingerprint: ZapretFingerprint,
}

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub zapret_proc: Mutex<Option<ManagedZapret>>,
    pub status: Mutex<StatusSnapshot>,
    pub logs: Mutex<Vec<LogEntry>>,
    pub cancel_probe: Arc<AtomicBool>,
    pub op_generation: Arc<AtomicU64>,
    pub standby_generation: Arc<AtomicU64>,
    pub op_lock: Arc<Mutex<()>>,
    pub warp_ready_mode: Mutex<Option<String>>,
}

impl AppState {
    pub fn new() -> Self {
        let mut cfg = load_config();
        #[cfg(target_os = "windows")]
        {
            cfg.auto_start = autostart::is_autostart_enabled();
        }
        let warp_status = cloudflare::get_status();
        Self {
            config: Mutex::new(cfg),
            zapret_proc: Mutex::new(None),
            status: Mutex::new(StatusSnapshot {
                phase: ConnectionPhase::Disconnected,
                active_strategy: None,
                latency_ms: None,
                error_message: None,
                warp_status,
                standby_strategy: None,
                standby_expires_at_ms: None,
            }),
            logs: Mutex::new(Vec::new()),
            cancel_probe: Arc::new(AtomicBool::new(false)),
            op_generation: Arc::new(AtomicU64::new(0)),
            standby_generation: Arc::new(AtomicU64::new(0)),
            op_lock: Arc::new(Mutex::new(())),
            warp_ready_mode: Mutex::new(None),
        }
    }
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

async fn push_log(app: &AppHandle, state: &AppState, level: &str, message: impl Into<String>) {
    let entry = LogEntry {
        timestamp: Local::now().format("%H:%M:%S").to_string(),
        level: level.to_string(),
        message: message.into(),
    };
    {
        let mut logs = state.logs.lock().await;
        logs.push(entry.clone());
        if logs.len() > 300 {
            let excess = logs.len() - 300;
            logs.drain(0..excess);
        }
    }
    let _ = app.emit("log-entry", &entry);
}

async fn emit_status(app: &AppHandle, state: &AppState) {
    let snap = state.status.lock().await.clone();
    let _ = app.emit("status-changed", &snap);
}

async fn warp_status_async() -> WarpStatus {
    tokio::task::spawn_blocking(cloudflare::get_status)
        .await
        .unwrap_or(WarpStatus::Disconnected)
}

async fn warp_connect_async() -> Result<String, String> {
    tokio::task::spawn_blocking(cloudflare::connect)
        .await
        .map_err(|e| format!("Ошибка потока warp-cli: {e}"))?
}

async fn warp_disconnect_async() -> Result<String, String> {
    tokio::task::spawn_blocking(cloudflare::disconnect)
        .await
        .map_err(|e| format!("Ошибка потока warp-cli: {e}"))?
}

async fn warp_prepare_async(
    mode: String,
    protocol: String,
) -> (Result<(), String>, Result<(), String>) {
    tokio::task::spawn_blocking(move || {
        let reg = cloudflare::ensure_registered();
        let set_m = cloudflare::set_mode(&mode);
        let _ = cloudflare::set_tunnel_protocol(&protocol);
        (reg, set_m)
    })
    .await
    .unwrap_or_else(|e| {
        (
            Err(format!("Ошибка потока warp-cli: {e}")),
            Err(format!("Ошибка потока warp-cli: {e}")),
        )
    })
}

async fn stop_zapret_internal(state: &AppState) {
    state.standby_generation.fetch_add(1, Ordering::SeqCst);
    let proc_opt = state.zapret_proc.lock().await.take();
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(mut managed) = proc_opt {
            let _ = managed.child.kill();
            let _ = managed.child.wait();
        }
        zapret::kill_stray_winws();
    })
    .await;

    let mut s = state.status.lock().await;
    s.standby_strategy = None;
    s.standby_expires_at_ms = None;
}

/// Checks if there is a live zapret process matching the requested fingerprint.
async fn has_live_matching_zapret(state: &AppState, fp: &ZapretFingerprint) -> bool {
    let mut guard = state.zapret_proc.lock().await;
    if let Some(managed) = guard.as_mut() {
        if managed.fingerprint == *fp {
            match managed.child.try_wait() {
                Ok(None) => return true,
                _ => {
                    // Process already exited — clean up the stale handle
                    *guard = None;
                }
            }
        }
    }
    false
}

/// Returns the strategy name of a currently alive zapret process, if any.
async fn live_zapret_strategy(state: &AppState) -> Option<String> {
    let mut guard = state.zapret_proc.lock().await;
    if let Some(managed) = guard.as_mut() {
        match managed.child.try_wait() {
            Ok(None) => return Some(managed.fingerprint.strategy.clone()),
            _ => {
                *guard = None;
            }
        }
    }
    None
}

async fn interruptible_sleep(ms: u64, op_gen: &AtomicU64, my_gen: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < deadline {
        if op_gen.load(Ordering::SeqCst) != my_gen {
            return false;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::sleep(remaining.min(Duration::from_millis(100))).await;
    }
    op_gen.load(Ordering::SeqCst) == my_gen
}

async fn measure_connectivity(test_url: &str) -> Result<u64, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .user_agent("ZapretOne/1.0")
        .build()
        .map_err(|e| format!("HTTP error: {e}"))?;

    let started = Instant::now();
    let resp = client
        .get(test_url)
        .send()
        .await
        .map_err(|e| format!("Нет ответа от {test_url}: {e}"))?;

    let elapsed = started.elapsed().as_millis() as u64;
    if resp.status().as_u16() < 500 {
        Ok(elapsed)
    } else {
        Err(format!("Сервер вернул статус {}", resp.status()))
    }
}

enum WarpWaitOutcome {
    Connected,
    Superseded,
    Failed(String),
}

async fn wait_for_warp_connected_gen(
    timeout_secs: u64,
    op_gen: &AtomicU64,
    my_gen: u64,
    cancel: &AtomicBool,
) -> WarpWaitOutcome {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut last_unknown: Option<String> = None;
    while Instant::now() < deadline {
        if op_gen.load(Ordering::SeqCst) != my_gen {
            return WarpWaitOutcome::Superseded;
        }
        if cancel.load(Ordering::Relaxed) {
            return WarpWaitOutcome::Failed("Отменено пользователем".to_string());
        }
        match warp_status_async().await {
            WarpStatus::Connected => return WarpWaitOutcome::Connected,
            WarpStatus::NotInstalled => {
                return WarpWaitOutcome::Failed("Cloudflare One Client не установлен".to_string());
            }
            WarpStatus::RegistrationMissing => {
                return WarpWaitOutcome::Failed(
                    "Требуется регистрация Cloudflare WARP (выберите «Приватный просмотр» в клиенте Cloudflare)."
                        .to_string(),
                );
            }
            WarpStatus::Unknown(msg) => {
                if msg.contains("MITM") {
                    return WarpWaitOutcome::Failed(msg);
                }
                last_unknown = Some(msg);
            }
            _ => {}
        }
        if !interruptible_sleep(150, op_gen, my_gen).await {
            return WarpWaitOutcome::Superseded;
        }
    }
    match last_unknown {
        Some(detail) => WarpWaitOutcome::Failed(format!("Таймаут Cloudflare: {detail}")),
        None => WarpWaitOutcome::Failed(
            "Таймаут подключения Cloudflare One Client. Попробуйте включить Game Filter или сменить протокол WARP (MASQUE/WireGuard) в Настройках."
                .to_string(),
        ),
    }
}

async fn wait_for_warp_disconnected_gen(timeout_ms: u64, op_gen: &AtomicU64, my_gen: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if op_gen.load(Ordering::SeqCst) != my_gen {
            return false;
        }
        match warp_status_async().await {
            WarpStatus::Disconnected | WarpStatus::NotInstalled => return true,
            _ => {}
        }
        if !interruptible_sleep(150, op_gen, my_gen).await {
            return false;
        }
    }
    op_gen.load(Ordering::SeqCst) == my_gen
}

async fn wait_for_warp_connected(timeout_secs: u64, cancel: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let mut last_unknown: Option<String> = None;
    while Instant::now() < deadline {
        if cancel.load(Ordering::Relaxed) {
            return Err("Отменено пользователем".to_string());
        }
        match warp_status_async().await {
            WarpStatus::Connected => return Ok(()),
            WarpStatus::NotInstalled => {
                return Err("Cloudflare One Client не установлен".to_string());
            }
            WarpStatus::RegistrationMissing => {
                return Err(
                    "Требуется регистрация Cloudflare WARP (выберите «Приватный просмотр»)."
                        .to_string(),
                );
            }
            WarpStatus::Unknown(msg) => {
                if msg.contains("MITM") {
                    return Err(msg);
                }
                last_unknown = Some(msg);
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    match last_unknown {
        Some(detail) => Err(format!("Таймаут Cloudflare: {detail}")),
        None => Err("Таймаут подключения Cloudflare One Client".to_string()),
    }
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    #[cfg(target_os = "windows")]
    {
        let os_enabled = tokio::task::spawn_blocking(autostart::is_autostart_enabled)
            .await
            .unwrap_or(false);
        let mut cfg = state.config.lock().await;
        if cfg.auto_start != os_enabled {
            cfg.auto_start = os_enabled;
            let _ = save_config(&cfg);
        }
        return Ok(cfg.clone());
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(state.config.lock().await.clone())
    }
}

#[tauri::command]
async fn update_config(
    new_config: AppConfig,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let prev = state.config.lock().await.clone();

    if new_config.auto_start != prev.auto_start {
        let target = new_config.auto_start;
        tokio::task::spawn_blocking(move || autostart::set_autostart(target))
            .await
            .map_err(|e| format!("Ошибка задачи автозапуска: {e}"))??;
        push_log(
            &app,
            &state,
            "info",
            if target {
                "Автозапуск ZapretOne с Windows включён."
            } else {
                "Автозапуск ZapretOne с Windows отключён."
            },
        )
        .await;
    }

    let mode_changed = new_config.cloudflare_mode != prev.cloudflare_mode;
    let proto_changed = new_config.cloudflare_protocol != prev.cloudflare_protocol;
    if mode_changed || proto_changed {
        *state.warp_ready_mode.lock().await = None;
    }

    save_config(&new_config)?;
    {
        let mut cfg = state.config.lock().await;
        *cfg = new_config.clone();
    }

    // Apply Cloudflare mode/protocol immediately if currently connected
    if mode_changed || proto_changed {
        let is_connected = state.status.lock().await.phase == ConnectionPhase::Connected;
        if mode_changed && is_connected {
            let mode = new_config.cloudflare_mode.clone();
            let mode_for_log = mode.clone();
            let res = tokio::task::spawn_blocking(move || cloudflare::set_mode(&mode)).await;
            match res {
                Ok(Ok(())) => {
                    push_log(
                        &app,
                        &state,
                        "success",
                        format!("Режим Cloudflare переключён на {mode_for_log}."),
                    )
                    .await;
                }
                Ok(Err(err)) => {
                    push_log(
                        &app,
                        &state,
                        "warn",
                        format!("Не удалось переключить режим Cloudflare на {mode_for_log}: {err}"),
                    )
                    .await;
                }
                Err(_) => {}
            }
        }
        if proto_changed {
            let proto = new_config.cloudflare_protocol.clone();
            let proto_for_log = proto.clone();
            let res =
                tokio::task::spawn_blocking(move || cloudflare::set_tunnel_protocol(&proto)).await;
            if let Ok(Ok(())) = res {
                if proto_for_log != "auto" {
                    push_log(
                        &app,
                        &state,
                        "info",
                        format!("Протокол Cloudflare WARP установлен: {proto_for_log}."),
                    )
                    .await;
                }
            }
        }
    }

    // If standby Zapret is running with outdated settings or fast reconnect was disabled, stop it cleanly
    let zapret_settings_changed = !new_config.fast_reconnect_enabled
        || new_config.game_filter_enabled != prev.game_filter_enabled
        || new_config.youtube_ws_mode != prev.youtube_ws_mode
        || new_config.selected_strategy != prev.selected_strategy;

    if zapret_settings_changed {
        let in_standby = {
            let s = state.status.lock().await;
            s.phase == ConnectionPhase::Disconnected && s.standby_strategy.is_some()
        };
        if in_standby {
            let _guard = state.op_lock.lock().await;
            let still_standby = {
                let s = state.status.lock().await;
                s.phase == ConnectionPhase::Disconnected && s.standby_strategy.is_some()
            };
            if still_standby {
                stop_zapret_internal(&state).await;
                emit_status(&app, &state).await;
            }
        }
    }

    Ok(new_config)
}

#[tauri::command]
async fn get_environment_status(state: State<'_, AppState>) -> Result<EnvironmentStatus, String> {
    let cfg = state.config.lock().await.clone();
    let (zapret_installed, cloudflare_installed, strategies, warp_status, has_backup) =
        tokio::task::spawn_blocking(|| {
            (
                zapret::is_zapret_installed(),
                cloudflare::is_cloudflare_installed(),
                zapret::list_strategies(),
                cloudflare::get_status(),
                zapret::has_backup(),
            )
        })
        .await
        .map_err(|e| format!("Ошибка проверки окружения: {e}"))?;

    Ok(EnvironmentStatus {
        zapret_installed,
        cloudflare_installed,
        zapret_version: cfg.installed_zapret_version,
        strategies,
        warp_status,
        has_backup,
        zapret_path: config::zapret_dir().to_string_lossy().to_string(),
    })
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<StatusSnapshot, String> {
    let warp_status = warp_status_async().await;
    let mut snap = state.status.lock().await;
    snap.warp_status = warp_status;
    Ok(snap.clone())
}

#[tauri::command]
async fn get_logs(state: State<'_, AppState>) -> Result<Vec<LogEntry>, String> {
    Ok(state.logs.lock().await.clone())
}

#[tauri::command]
async fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    state.logs.lock().await.clear();
    Ok(())
}

#[tauri::command]
async fn connect_all(
    strategy: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StatusSnapshot, String> {
    let my_gen = state.op_generation.fetch_add(1, Ordering::SeqCst) + 1;
    state.cancel_probe.store(false, Ordering::Relaxed);

    let _op_guard = state.op_lock.lock().await;
    if state.op_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(state.status.lock().await.clone());
    }

    let started_total = Instant::now();
    let mut cfg = state.config.lock().await.clone();

    // Fast path: check if we already have a strategy and warm-standby Zapret matching it
    let requested_strategy = strategy.or_else(|| cfg.selected_strategy.clone());
    let chosen = if let Some(s) = requested_strategy {
        s
    } else {
        let available = tokio::task::spawn_blocking(zapret::list_strategies)
            .await
            .map_err(|e| format!("Ошибка чтения стратегий: {e}"))?;
        available
            .first()
            .cloned()
            .ok_or_else(|| "Не найдено ни одной стратегии (.bat) в папке zapret".to_string())?
    };

    let desired_fp = ZapretFingerprint {
        strategy: chosen.clone(),
        game_filter_enabled: cfg.game_filter_enabled,
        youtube_ws_mode: cfg.youtube_ws_mode.clone(),
    };

    // Cancel any pending warm-standby expiration timer
    state.standby_generation.fetch_add(1, Ordering::SeqCst);

    // Phase 1: Start Zapret (or instantly reuse warm-standby process!)
    let warm_hit = has_live_matching_zapret(&state, &desired_fp).await;
    if !warm_hit {
        let (zapret_ok, cf_ok) = tokio::task::spawn_blocking(|| {
            (
                zapret::is_zapret_installed(),
                cloudflare::is_cloudflare_installed(),
            )
        })
        .await
        .map_err(|e| format!("Ошибка проверки окружения: {e}"))?;

        if !zapret_ok {
            return Err(
                "Zapret не установлен. Сначала выполните первичную настройку.".to_string(),
            );
        }
        if !cf_ok {
            return Err(
                "Cloudflare One Client не установлен. Сначала выполните первичную настройку."
                    .to_string(),
            );
        }
    }

    // Save selected strategy only when it actually changed
    if cfg.selected_strategy.as_deref() != Some(chosen.as_str()) {
        cfg.selected_strategy = Some(chosen.clone());
        let _ = save_config(&cfg);
        *state.config.lock().await = cfg.clone();
    }

    let zapret_elapsed_ms: u64;
    if warm_hit {
        zapret_elapsed_ms = 0;
        push_log(
            &app,
            &state,
            "info",
            format!("Тёплый резерв: Zapret ({chosen}) уже запущен, подключаю Cloudflare..."),
        )
        .await;
    } else {
        let zapret_started = Instant::now();
        {
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::StartingZapret;
            s.active_strategy = Some(chosen.clone());
            s.error_message = None;
            s.latency_ms = None;
            s.standby_strategy = None;
            s.standby_expires_at_ms = None;
        }
        emit_status(&app, &state).await;
        push_log(&app, &state, "info", format!("Запуск Zapret ({chosen})...")).await;

        stop_zapret_internal(&state).await;
        if state.op_generation.load(Ordering::SeqCst) != my_gen {
            return Ok(state.status.lock().await.clone());
        }

        let chosen_clone = chosen.clone();
        let cfg_clone = cfg.clone();
        let spawn_res = tokio::task::spawn_blocking(move || {
            zapret::start_zapret_process(&chosen_clone, &cfg_clone)
        })
        .await
        .map_err(|e| format!("Ошибка потока запуска Zapret: {e}"))?;

        match spawn_res {
            Ok(child) => {
                *state.zapret_proc.lock().await = Some(ManagedZapret {
                    child,
                    fingerprint: desired_fp.clone(),
                });
            }
            Err(err) => {
                push_log(&app, &state, "error", &err).await;
                let mut s = state.status.lock().await;
                s.phase = ConnectionPhase::Error;
                s.error_message = Some(err.clone());
                drop(s);
                emit_status(&app, &state).await;
                return Err(err);
            }
        }

        // Give WinDivert driver a moment to initialize (interruptible on rapid disconnect/switch)
        if !interruptible_sleep(900, &state.op_generation, my_gen).await {
            return Ok(state.status.lock().await.clone());
        }

        // Verify zapret didn't exit immediately
        let exited_code = {
            let mut guard = state.zapret_proc.lock().await;
            if let Some(managed) = guard.as_mut() {
                if let Ok(Some(exit_status)) = managed.child.try_wait() {
                    *guard = None;
                    Some(exit_status.code())
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some(code) = exited_code {
            let code_str = code
                .map(|c| c.to_string())
                .unwrap_or_else(|| "неизвестен".to_string());
            let details = zapret::read_last_zapret_error();
            let err = match details {
                Some(msg) => format!("Процесс Zapret завершился (код {code_str}): {msg}"),
                None => format!(
                    "Процесс Zapret неожиданно завершился (код {code_str}). Проверьте права администратора и исключения антивируса."
                ),
            };
            push_log(&app, &state, "error", &err).await;
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Error;
            s.error_message = Some(err.clone());
            drop(s);
            emit_status(&app, &state).await;
            return Err(err);
        }
        zapret_elapsed_ms = zapret_started.elapsed().as_millis() as u64;
    }

    if state.op_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(state.status.lock().await.clone());
    }

    // Phase 2: Connect Cloudflare One Client
    let cf_started = Instant::now();
    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::ConnectingCloudflare;
        s.active_strategy = Some(chosen.clone());
        s.error_message = None;
        s.standby_strategy = None;
        s.standby_expires_at_ms = None;
    }
    emit_status(&app, &state).await;
    if !warm_hit {
        push_log(
            &app,
            &state,
            "info",
            format!(
                "Подключение Cloudflare One Client (режим: {})...",
                cfg.cloudflare_mode
            ),
        )
        .await;
    }

    // Only run registration + mode/protocol checks when not already verified
    let ready_key = format!("{}|{}", cfg.cloudflare_mode, cfg.cloudflare_protocol);
    let needs_prepare = state.warp_ready_mode.lock().await.as_deref() != Some(ready_key.as_str());
    if needs_prepare {
        let (reg_res, mode_res) =
            warp_prepare_async(cfg.cloudflare_mode.clone(), cfg.cloudflare_protocol.clone()).await;
        if let Err(err) = reg_res {
            push_log(
                &app,
                &state,
                "warn",
                format!("Проверка регистрации WARP: {err}"),
            )
            .await;
        } else if mode_res.is_ok() {
            *state.warp_ready_mode.lock().await = Some(ready_key.clone());
        }
    }

    if state.op_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(state.status.lock().await.clone());
    }

    let mut connect_res = warp_connect_async().await;
    if let Err(ref err) = connect_res {
        let lower = err.to_lowercase();
        if lower.contains("registration") || lower.contains("tos") || lower.contains("not registered") {
            *state.warp_ready_mode.lock().await = None;
            let _ = warp_prepare_async(cfg.cloudflare_mode.clone(), cfg.cloudflare_protocol.clone())
                .await;
            connect_res = warp_connect_async().await;
        }
    }

    if let Err(err) = connect_res {
        if state.op_generation.load(Ordering::SeqCst) != my_gen {
            return Ok(state.status.lock().await.clone());
        }
        push_log(&app, &state, "error", format!("Ошибка warp-cli connect: {err}")).await;
        stop_zapret_internal(&state).await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Error;
        s.error_message = Some(err.clone());
        drop(s);
        emit_status(&app, &state).await;
        return Err(err);
    }

    match wait_for_warp_connected_gen(15, &state.op_generation, my_gen, &state.cancel_probe).await {
        WarpWaitOutcome::Connected => {}
        WarpWaitOutcome::Superseded => {
            return Ok(state.status.lock().await.clone());
        }
        WarpWaitOutcome::Failed(err) => {
            push_log(&app, &state, "error", &err).await;
            let _ = warp_disconnect_async().await;
            stop_zapret_internal(&state).await;
            let ws = warp_status_async().await;
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Error;
            s.error_message = Some(err.clone());
            s.warp_status = ws;
            drop(s);
            emit_status(&app, &state).await;
            return Err(err);
        }
    }

    let cf_elapsed_secs = cf_started.elapsed().as_secs_f32();
    let total_elapsed_secs = started_total.elapsed().as_secs_f32();
    let zapret_elapsed_secs = zapret_elapsed_ms as f32 / 1000.0;

    // Mark Connected immediately without blocking on HTTP latency probe
    let snap = {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Connected;
        s.active_strategy = Some(chosen.clone());
        s.latency_ms = None;
        s.error_message = None;
        s.warp_status = WarpStatus::Connected;
        s.standby_strategy = None;
        s.standby_expires_at_ms = None;
        s.clone()
    };
    emit_status(&app, &state).await;
    push_log(
        &app,
        &state,
        "success",
        if warm_hit {
            format!(
                "Быстро подключено за {total_elapsed_secs:.1}с (тёплый резерв Zapret: 0.0с, Cloudflare: {cf_elapsed_secs:.1}с) — {chosen}"
            )
        } else {
            format!(
                "Подключено за {total_elapsed_secs:.1}с (Zapret: {zapret_elapsed_secs:.1}с, Cloudflare: {cf_elapsed_secs:.1}с) — {chosen}"
            )
        },
    )
    .await;

    // Measure latency asynchronously so UI transitions to Connected instantly
    let app_bg = app.clone();
    let test_url = cfg.test_url.clone();
    tauri::async_runtime::spawn(async move {
        if let Ok(ms) = measure_connectivity(&test_url).await {
            if let Some(st) = app_bg.try_state::<AppState>() {
                if st.op_generation.load(Ordering::SeqCst) == my_gen {
                    let updated = {
                        let mut s = st.status.lock().await;
                        if s.phase == ConnectionPhase::Connected {
                            s.latency_ms = Some(ms);
                            true
                        } else {
                            false
                        }
                    };
                    if updated {
                        emit_status(&app_bg, &st).await;
                    }
                }
            }
        }
    });

    Ok(snap)
}

#[tauri::command]
async fn disconnect_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StatusSnapshot, String> {
    let my_gen = state.op_generation.fetch_add(1, Ordering::SeqCst) + 1;
    state.cancel_probe.store(true, Ordering::Relaxed);

    let _op_guard = state.op_lock.lock().await;
    if state.op_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(state.status.lock().await.clone());
    }

    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Disconnecting;
        s.error_message = None;
    }
    emit_status(&app, &state).await;
    push_log(&app, &state, "info", "Отключение Cloudflare One Client...").await;

    let cf_installed = tokio::task::spawn_blocking(cloudflare::is_cloudflare_installed)
        .await
        .unwrap_or(false);
    let final_warp_status = if cf_installed {
        let _ = warp_disconnect_async().await;
        if !wait_for_warp_disconnected_gen(2000, &state.op_generation, my_gen).await {
            return Ok(state.status.lock().await.clone());
        }
        WarpStatus::Disconnected
    } else {
        WarpStatus::NotInstalled
    };

    let cfg = state.config.lock().await.clone();
    let standby_secs = cfg.warm_standby_secs.clamp(10, 600);
    let live_strat = if cfg.fast_reconnect_enabled {
        live_zapret_strategy(&state).await
    } else {
        None
    };

    if let Some(strat_name) = live_strat {
        let expires_at_ms = now_epoch_ms() + standby_secs * 1000;
        let sb_gen = state.standby_generation.fetch_add(1, Ordering::SeqCst) + 1;

        let snap = {
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Disconnected;
            s.active_strategy = None;
            s.latency_ms = None;
            s.error_message = None;
            s.warp_status = final_warp_status;
            s.standby_strategy = Some(strat_name.clone());
            s.standby_expires_at_ms = Some(expires_at_ms);
            s.clone()
        };
        emit_status(&app, &state).await;
        push_log(
            &app,
            &state,
            "info",
            format!(
                "Отключено. Быстрое переподключение готово ({standby_secs} сек) — повторный запуск будет мгновенным."
            ),
        )
        .await;

        let app_clone = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(standby_secs)).await;
            if let Some(st) = app_clone.try_state::<AppState>() {
                if st.standby_generation.load(Ordering::SeqCst) != sb_gen {
                    return;
                }
                let _guard = st.op_lock.lock().await;
                if st.standby_generation.load(Ordering::SeqCst) != sb_gen {
                    return;
                }
                let should_stop = {
                    let s = st.status.lock().await;
                    s.phase == ConnectionPhase::Disconnected && s.standby_strategy.is_some()
                };
                if should_stop {
                    stop_zapret_internal(&st).await;
                    emit_status(&app_clone, &st).await;
                    push_log(
                        &app_clone,
                        &st,
                        "info",
                        "Тёплый резерв завершён: Zapret остановлен.",
                    )
                    .await;
                }
            }
        });

        Ok(snap)
    } else {
        push_log(&app, &state, "info", "Остановка Zapret...").await;
        stop_zapret_internal(&state).await;
        let ws = warp_status_async().await;

        let snap = {
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Disconnected;
            s.active_strategy = None;
            s.latency_ms = None;
            s.error_message = None;
            s.warp_status = ws;
            s.standby_strategy = None;
            s.standby_expires_at_ms = None;
            s.clone()
        };
        emit_status(&app, &state).await;
        push_log(&app, &state, "info", "Отключено.").await;
        Ok(snap)
    }
}

#[tauri::command]
async fn stop_standby(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StatusSnapshot, String> {
    let _op_guard = state.op_lock.lock().await;
    let is_standby = {
        let s = state.status.lock().await;
        s.phase == ConnectionPhase::Disconnected && s.standby_strategy.is_some()
    };
    if is_standby {
        stop_zapret_internal(&state).await;
        emit_status(&app, &state).await;
        push_log(
            &app,
            &state,
            "info",
            "Тёплый резерв остановлен вручную: Zapret выгружен.",
        )
        .await;
    }
    Ok(state.status.lock().await.clone())
}

#[tauri::command]
async fn cancel_probe(state: State<'_, AppState>) -> Result<(), String> {
    state.cancel_probe.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
async fn auto_probe_strategies(
    stop_on_first: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<ProbeResult>, String> {
    let my_gen = state.op_generation.fetch_add(1, Ordering::SeqCst) + 1;
    state.cancel_probe.store(false, Ordering::Relaxed);

    let _op_guard = state.op_lock.lock().await;
    if state.op_generation.load(Ordering::SeqCst) != my_gen {
        return Ok(Vec::new());
    }

    let (zapret_ok, cf_ok, strategies) = tokio::task::spawn_blocking(|| {
        (
            zapret::is_zapret_installed(),
            cloudflare::is_cloudflare_installed(),
            zapret::list_strategies(),
        )
    })
    .await
    .map_err(|e| format!("Ошибка проверки окружения: {e}"))?;

    if !zapret_ok || !cf_ok {
        return Err("Сначала установите Zapret и Cloudflare One Client".to_string());
    }

    if strategies.is_empty() {
        return Err("Список стратегий пуст".to_string());
    }

    let mut cfg = state.config.lock().await.clone();
    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Probing;
        s.error_message = None;
        s.standby_strategy = None;
        s.standby_expires_at_ms = None;
    }
    emit_status(&app, &state).await;

    push_log(
        &app,
        &state,
        "info",
        format!(
            "Начат автоподбор стратегий (всего: {}, режим: {})",
            strategies.len(),
            if stop_on_first {
                "до первой рабочей"
            } else {
                "полный тест"
            }
        ),
    )
    .await;

    let (reg_res, mode_res) =
        warp_prepare_async(cfg.cloudflare_mode.clone(), cfg.cloudflare_protocol.clone()).await;
    if reg_res.is_ok() && mode_res.is_ok() {
        let ready_key = format!("{}|{}", cfg.cloudflare_mode, cfg.cloudflare_protocol);
        *state.warp_ready_mode.lock().await = Some(ready_key);
    }

    let mut results: Vec<ProbeResult> = Vec::new();
    let total = strategies.len();

    for (idx, strat) in strategies.iter().enumerate() {
        if state.cancel_probe.load(Ordering::Relaxed)
            || state.op_generation.load(Ordering::SeqCst) != my_gen
        {
            push_log(&app, &state, "warn", "Автоподбор отменён пользователем").await;
            break;
        }

        let _ = app.emit(
            "probe-progress",
            &ProbeProgressPayload {
                current_index: idx + 1,
                total,
                current_strategy: strat.clone(),
                results: results.clone(),
            },
        );

        push_log(
            &app,
            &state,
            "info",
            format!("[{}/{}] Проверка стратегии: {strat}", idx + 1, total),
        )
        .await;

        let _ = warp_disconnect_async().await;
        stop_zapret_internal(&state).await;
        tokio::time::sleep(Duration::from_millis(400)).await;

        let strat_clone = strat.clone();
        let cfg_clone = cfg.clone();
        let spawn_res = tokio::task::spawn_blocking(move || {
            zapret::start_zapret_process(&strat_clone, &cfg_clone)
        })
        .await
        .map_err(|e| format!("Ошибка потока запуска Zapret: {e}"))?;

        let started_child = match spawn_res {
            Ok(child) => child,
            Err(err) => {
                results.push(ProbeResult {
                    strategy: strat.clone(),
                    success: false,
                    latency_ms: None,
                    error: Some(err),
                });
                continue;
            }
        };
        let fp = ZapretFingerprint {
            strategy: strat.clone(),
            game_filter_enabled: cfg.game_filter_enabled,
            youtube_ws_mode: cfg.youtube_ws_mode.clone(),
        };
        *state.zapret_proc.lock().await = Some(ManagedZapret {
            child: started_child,
            fingerprint: fp,
        });
        tokio::time::sleep(Duration::from_millis(1200)).await;

        let _ = warp_connect_async().await;
        let warp_ok = wait_for_warp_connected(9, &state.cancel_probe).await;

        let probe = match warp_ok {
            Ok(()) => match measure_connectivity(&cfg.test_url).await {
                Ok(ms) => {
                    push_log(
                        &app,
                        &state,
                        "success",
                        format!("✓ {strat} работает ({ms} мс)"),
                    )
                    .await;
                    ProbeResult {
                        strategy: strat.clone(),
                        success: true,
                        latency_ms: Some(ms),
                        error: None,
                    }
                }
                Err(err) => {
                    push_log(&app, &state, "warn", format!("✗ {strat}: {err}")).await;
                    ProbeResult {
                        strategy: strat.clone(),
                        success: false,
                        latency_ms: None,
                        error: Some(err),
                    }
                }
            },
            Err(err) => {
                push_log(&app, &state, "warn", format!("✗ {strat}: {err}")).await;
                ProbeResult {
                    strategy: strat.clone(),
                    success: false,
                    latency_ms: None,
                    error: Some(err),
                }
            }
        };

        let succeeded = probe.success;
        let ms = probe.latency_ms;
        results.push(probe);

        let _ = app.emit(
            "probe-progress",
            &ProbeProgressPayload {
                current_index: idx + 1,
                total,
                current_strategy: strat.clone(),
                results: results.clone(),
            },
        );

        if succeeded && stop_on_first {
            cfg.selected_strategy = Some(strat.clone());
            let _ = save_config(&cfg);
            *state.config.lock().await = cfg.clone();

            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Connected;
            s.active_strategy = Some(strat.clone());
            s.latency_ms = ms;
            s.warp_status = WarpStatus::Connected;
            s.error_message = None;
            s.standby_strategy = None;
            s.standby_expires_at_ms = None;
            drop(s);
            emit_status(&app, &state).await;
            return Ok(results);
        }
    }

    // Pick fastest working strategy if any succeeded
    let best = results
        .iter()
        .filter(|r| r.success)
        .min_by_key(|r| r.latency_ms.unwrap_or(u64::MAX))
        .cloned();

    if let Some(best_res) = best {
        cfg.selected_strategy = Some(best_res.strategy.clone());
        let _ = save_config(&cfg);
        *state.config.lock().await = cfg.clone();

        push_log(
            &app,
            &state,
            "success",
            format!(
                "Лучшая стратегия: {} ({} мс). Активация...",
                best_res.strategy,
                best_res.latency_ms.unwrap_or(0)
            ),
        )
        .await;

        let _ = warp_disconnect_async().await;
        stop_zapret_internal(&state).await;
        tokio::time::sleep(Duration::from_millis(400)).await;

        let best_strat_clone = best_res.strategy.clone();
        let cfg_clone = cfg.clone();
        let spawn_best = tokio::task::spawn_blocking(move || {
            zapret::start_zapret_process(&best_strat_clone, &cfg_clone)
        })
        .await;

        if let Ok(Ok(child)) = spawn_best {
            let fp = ZapretFingerprint {
                strategy: best_res.strategy.clone(),
                game_filter_enabled: cfg.game_filter_enabled,
                youtube_ws_mode: cfg.youtube_ws_mode.clone(),
            };
            *state.zapret_proc.lock().await = Some(ManagedZapret {
                child,
                fingerprint: fp,
            });
            tokio::time::sleep(Duration::from_millis(1200)).await;
            let _ = warp_connect_async().await;
            let _ = wait_for_warp_connected(12, &state.cancel_probe).await;
        }

        let ws = warp_status_async().await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Connected;
        s.active_strategy = Some(best_res.strategy);
        s.latency_ms = best_res.latency_ms;
        s.warp_status = ws;
        s.error_message = None;
        s.standby_strategy = None;
        s.standby_expires_at_ms = None;
    } else {
        let _ = warp_disconnect_async().await;
        stop_zapret_internal(&state).await;
        let ws = warp_status_async().await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Disconnected;
        s.active_strategy = None;
        s.latency_ms = None;
        s.warp_status = ws;
        s.standby_strategy = None;
        s.standby_expires_at_ms = None;
        if !state.cancel_probe.load(Ordering::Relaxed) {
            s.error_message = Some("Не удалось найти рабочую стратегию".to_string());
        }
    }

    emit_status(&app, &state).await;
    Ok(results)
}

#[tauri::command]
async fn check_zapret_update(state: State<'_, AppState>) -> Result<ZapretReleaseInfo, String> {
    let installed = state.config.lock().await.installed_zapret_version.clone();
    zapret::fetch_latest_release(installed).await
}

#[tauri::command]
async fn install_or_update_zapret(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ZapretReleaseInfo, String> {
    let was_connected = state.status.lock().await.phase == ConnectionPhase::Connected;
    let prev_strategy = state.status.lock().await.active_strategy.clone();

    push_log(&app, &state, "info", "Проверка последнего релиза zapret...").await;
    let installed = state.config.lock().await.installed_zapret_version.clone();
    let release = zapret::fetch_latest_release(installed).await?;
    let zip_url = release
        .zip_url
        .clone()
        .ok_or_else(|| "В последнем релизе не найден ZIP-архив".to_string())?;

    // Stop winws before overwriting files so WinDivert DLL/sys can be replaced
    if was_connected {
        push_log(&app, &state, "info", "Временная остановка Zapret для обновления...").await;
        let _ = cloudflare::disconnect();
        stop_zapret_internal(&state).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    } else {
        stop_zapret_internal(&state).await;
    }

    push_log(
        &app,
        &state,
        "info",
        format!("Скачивание zapret {}...", release.tag_name),
    )
    .await;

    let app_handle = app.clone();
    zapret::download_and_install_zapret(&zip_url, move |pct| {
        let _ = app_handle.emit("download-progress", pct);
    })
    .await?;

    {
        let mut cfg = state.config.lock().await;
        cfg.installed_zapret_version = Some(release.tag_name.clone());
        if cfg.selected_strategy.is_none() {
            cfg.selected_strategy = zapret::list_strategies().first().cloned();
        }
        let _ = save_config(&cfg);
    }

    push_log(
        &app,
        &state,
        "success",
        format!("Zapret {} успешно установлен!", release.tag_name),
    )
    .await;

    if was_connected {
        let _ = connect_all(prev_strategy, app.clone(), state).await;
    }

    Ok(ZapretReleaseInfo {
        installed_version: Some(release.tag_name.clone()),
        update_available: false,
        has_backup: zapret::has_backup(),
        ..release
    })
}

#[tauri::command]
async fn rollback_zapret_version(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _ = cloudflare::disconnect();
    stop_zapret_internal(&state).await;
    tokio::time::sleep(Duration::from_millis(400)).await;

    zapret::rollback_zapret()?;
    {
        let mut cfg = state.config.lock().await;
        cfg.installed_zapret_version = Some("backup".to_string());
        let _ = save_config(&cfg);
    }
    push_log(
        &app,
        &state,
        "success",
        "Выполнен откат к предыдущей версии Zapret",
    )
    .await;
    Ok(())
}

#[tauri::command]
async fn install_cloudflare(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    push_log(
        &app,
        &state,
        "info",
        "Установка Cloudflare One Client (WARP)...",
    )
    .await;
    let res = cloudflare::install_cloudflare_client().await;
    match &res {
        Ok(msg) => {
            push_log(&app, &state, "success", msg).await;
            let _ = cloudflare::ensure_registered();
            let _ = cloudflare::set_mode("warp");
        }
        Err(err) => {
            push_log(&app, &state, "error", err).await;
        }
    }
    res
}

#[tauri::command]
async fn get_app_version() -> String {
    app_updater::CURRENT_VERSION.to_string()
}

#[tauri::command]
async fn check_app_update() -> Result<AppReleaseInfo, String> {
    app_updater::fetch_latest_app_release().await
}

#[tauri::command]
async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    push_log(&app, &state, "info", "Проверка последнего релиза ZapretOne...").await;
    let release = app_updater::fetch_latest_app_release().await?;
    let installer_url = release
        .installer_url
        .ok_or_else(|| "В релизе ZapretOne не найден установщик (.exe / .msi)".to_string())?;

    push_log(
        &app,
        &state,
        "info",
        format!("Скачивание ZapretOne v{}...", release.latest_version),
    )
    .await;

    let app_handle = app.clone();
    let installer_path = app_updater::download_app_installer(&installer_url, move |pct| {
        let _ = app_handle.emit("app-download-progress", pct);
    })
    .await?;

    push_log(
        &app,
        &state,
        "info",
        "Остановка соединений и запуск тихого обновления с автоперезапуском...",
    )
    .await;

    // Cleanly stop Cloudflare and Zapret before launching the silent updater
    state.op_generation.fetch_add(1, Ordering::SeqCst);
    let cf_installed = tokio::task::spawn_blocking(cloudflare::is_cloudflare_installed)
        .await
        .unwrap_or(false);
    if cf_installed {
        let _ = warp_disconnect_async().await;
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    stop_zapret_internal(&state).await;

    #[cfg(target_os = "windows")]
    {
        app_updater::launch_silent_self_update(&installer_path)?;
        app.exit(0);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = installer_path;
        Err("Самообновление поддерживается только на Windows".to_string())
    }
}

#[tauri::command]
async fn open_zapret_folder() -> Result<(), String> {
    let dir = config::zapret_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    Ok(())
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Открыть ZapretOne", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Выход (с отключением)", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("ZapretOne — Zapret + Cloudflare One")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "quit" => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        state.op_generation.fetch_add(1, Ordering::SeqCst);
                        let _ = warp_disconnect_async().await;
                        stop_zapret_internal(&state).await;
                    }
                    app_handle.exit(0);
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .setup(|app| {
            let _ = setup_tray(app);
            if autostart::launched_from_autostart() {
                let start_minimized = tauri::async_runtime::block_on(async {
                    if let Some(s) = app.try_state::<AppState>() {
                        s.config.lock().await.start_minimized
                    } else {
                        true
                    }
                });
                if start_minimized {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let minimize = tauri::async_runtime::block_on(async {
                    if let Some(s) = window.app_handle().try_state::<AppState>() {
                        s.config.lock().await.minimize_to_tray
                    } else {
                        true
                    }
                });
                if minimize {
                    api.prevent_close();
                    let _ = window.hide();
                } else if let Some(state) = window.app_handle().try_state::<AppState>() {
                    state.op_generation.fetch_add(1, Ordering::SeqCst);
                    let _ = cloudflare::disconnect();
                    tauri::async_runtime::block_on(stop_zapret_internal(&state));
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            update_config,
            get_environment_status,
            get_status,
            get_logs,
            clear_logs,
            connect_all,
            disconnect_all,
            stop_standby,
            cancel_probe,
            auto_probe_strategies,
            check_zapret_update,
            install_or_update_zapret,
            rollback_zapret_version,
            install_cloudflare,
            open_zapret_folder,
            get_app_version,
            check_app_update,
            install_app_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ZapretOne");
}
