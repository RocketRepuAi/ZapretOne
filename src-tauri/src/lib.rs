mod app_updater;
mod cloudflare;
mod config;
mod zapret;

use app_updater::AppReleaseInfo;
use chrono::Local;
use cloudflare::WarpStatus;
use config::{load_config, save_config, AppConfig};
use serde::{Deserialize, Serialize};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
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

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub zapret_child: Mutex<Option<Child>>,
    pub status: Mutex<StatusSnapshot>,
    pub logs: Mutex<Vec<LogEntry>>,
    pub cancel_probe: Arc<AtomicBool>,
}

impl AppState {
    pub fn new() -> Self {
        let cfg = load_config();
        let warp_status = cloudflare::get_status();
        Self {
            config: Mutex::new(cfg),
            zapret_child: Mutex::new(None),
            status: Mutex::new(StatusSnapshot {
                phase: ConnectionPhase::Disconnected,
                active_strategy: None,
                latency_ms: None,
                error_message: None,
                warp_status,
            }),
            logs: Mutex::new(Vec::new()),
            cancel_probe: Arc::new(AtomicBool::new(false)),
        }
    }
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

async fn stop_zapret_internal(state: &AppState) {
    let mut guard = state.zapret_child.lock().await;
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    drop(guard);
    zapret::kill_stray_winws();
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

async fn wait_for_warp_connected(timeout_secs: u64, cancel: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    while Instant::now() < deadline {
        if cancel.load(Ordering::Relaxed) {
            return Err("Отменено пользователем".to_string());
        }
        match cloudflare::get_status() {
            WarpStatus::Connected => return Ok(()),
            WarpStatus::NotInstalled => {
                return Err("Cloudflare One Client не установлен".to_string());
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    Err("Таймаут подключения Cloudflare One Client".to_string())
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(state.config.lock().await.clone())
}

#[tauri::command]
async fn update_config(
    new_config: AppConfig,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    save_config(&new_config)?;
    let mut cfg = state.config.lock().await;
    *cfg = new_config.clone();
    Ok(new_config)
}

#[tauri::command]
async fn get_environment_status(state: State<'_, AppState>) -> Result<EnvironmentStatus, String> {
    let cfg = state.config.lock().await.clone();
    let strategies = zapret::list_strategies();
    let warp_status = cloudflare::get_status();

    Ok(EnvironmentStatus {
        zapret_installed: zapret::is_zapret_installed(),
        cloudflare_installed: cloudflare::is_cloudflare_installed(),
        zapret_version: cfg.installed_zapret_version,
        strategies,
        warp_status,
        has_backup: zapret::has_backup(),
        zapret_path: config::zapret_dir().to_string_lossy().to_string(),
    })
}

#[tauri::command]
async fn get_status(state: State<'_, AppState>) -> Result<StatusSnapshot, String> {
    let mut snap = state.status.lock().await;
    snap.warp_status = cloudflare::get_status();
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
    state.cancel_probe.store(false, Ordering::Relaxed);

    if !zapret::is_zapret_installed() {
        return Err("Zapret не установлен. Сначала выполните первичную настройку.".to_string());
    }
    if !cloudflare::is_cloudflare_installed() {
        return Err(
            "Cloudflare One Client не установлен. Сначала выполните первичную настройку."
                .to_string(),
        );
    }

    let mut cfg = state.config.lock().await.clone();
    let available = zapret::list_strategies();
    let chosen = strategy
        .or_else(|| cfg.selected_strategy.clone())
        .or_else(|| available.first().cloned())
        .ok_or_else(|| "Не найдено ни одной стратегии (.bat) в папке zapret".to_string())?;

    // Save selected strategy
    cfg.selected_strategy = Some(chosen.clone());
    let _ = save_config(&cfg);
    *state.config.lock().await = cfg.clone();

    // Phase 1: Start Zapret
    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::StartingZapret;
        s.active_strategy = Some(chosen.clone());
        s.error_message = None;
        s.latency_ms = None;
    }
    emit_status(&app, &state).await;
    push_log(&app, &state, "info", format!("Запуск Zapret ({chosen})...")).await;

    stop_zapret_internal(&state).await;
    match zapret::start_zapret_process(&chosen, &cfg) {
        Ok(child) => {
            *state.zapret_child.lock().await = Some(child);
        }
        Err(err) => {
            push_log(&app, &state, "error", &err).await;
            let mut s = state.status.lock().await;
            s.phase = ConnectionPhase::Error;
            s.error_message = Some(err.clone());
            emit_status(&app, &state).await;
            return Err(err);
        }
    }

    // Give WinDivert driver a moment to initialize before Cloudflare connects
    tokio::time::sleep(Duration::from_millis(1400)).await;

    // Verify zapret didn't exit immediately
    {
        let mut guard = state.zapret_child.lock().await;
        if let Some(child) = guard.as_mut() {
            if let Ok(Some(exit_status)) = child.try_wait() {
                let err = format!(
                    "Процесс Zapret неожиданно завершился (код {:?}). Проверьте права администратора.",
                    exit_status.code()
                );
                push_log(&app, &state, "error", &err).await;
                let mut s = state.status.lock().await;
                s.phase = ConnectionPhase::Error;
                s.error_message = Some(err.clone());
                drop(s);
                emit_status(&app, &state).await;
                return Err(err);
            }
        }
    }

    // Phase 2: Connect Cloudflare One Client
    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::ConnectingCloudflare;
    }
    emit_status(&app, &state).await;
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

    if let Err(err) = cloudflare::ensure_registered() {
        push_log(
            &app,
            &state,
            "warn",
            format!("Проверка регистрации WARP: {err}"),
        )
        .await;
    }
    let _ = cloudflare::set_mode(&cfg.cloudflare_mode);

    if let Err(err) = cloudflare::connect() {
        push_log(&app, &state, "error", format!("Ошибка warp-cli connect: {err}")).await;
        stop_zapret_internal(&state).await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Error;
        s.error_message = Some(err.clone());
        emit_status(&app, &state).await;
        return Err(err);
    }

    if let Err(err) = wait_for_warp_connected(15, &state.cancel_probe).await {
        push_log(&app, &state, "error", &err).await;
        let _ = cloudflare::disconnect();
        stop_zapret_internal(&state).await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Error;
        s.error_message = Some(err.clone());
        s.warp_status = cloudflare::get_status();
        emit_status(&app, &state).await;
        return Err(err);
    }

    let latency = measure_connectivity(&cfg.test_url).await.ok();
    push_log(
        &app,
        &state,
        "success",
        match latency {
            Some(ms) => format!("Подключено! Стратегия: {chosen} ({ms} мс)"),
            None => format!("Подключено! Стратегия: {chosen}"),
        },
    )
    .await;

    let snap = {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Connected;
        s.active_strategy = Some(chosen);
        s.latency_ms = latency;
        s.error_message = None;
        s.warp_status = WarpStatus::Connected;
        s.clone()
    };
    emit_status(&app, &state).await;
    Ok(snap)
}

#[tauri::command]
async fn disconnect_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StatusSnapshot, String> {
    state.cancel_probe.store(true, Ordering::Relaxed);

    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Disconnecting;
        s.error_message = None;
    }
    emit_status(&app, &state).await;
    push_log(&app, &state, "info", "Отключение Cloudflare One Client...").await;

    if cloudflare::is_cloudflare_installed() {
        let _ = cloudflare::disconnect();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    push_log(&app, &state, "info", "Остановка Zapret...").await;
    stop_zapret_internal(&state).await;

    let snap = {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Disconnected;
        s.active_strategy = None;
        s.latency_ms = None;
        s.error_message = None;
        s.warp_status = cloudflare::get_status();
        s.clone()
    };
    emit_status(&app, &state).await;
    push_log(&app, &state, "info", "Отключено.").await;
    Ok(snap)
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
    state.cancel_probe.store(false, Ordering::Relaxed);

    if !zapret::is_zapret_installed() || !cloudflare::is_cloudflare_installed() {
        return Err("Сначала установите Zapret и Cloudflare One Client".to_string());
    }

    let strategies = zapret::list_strategies();
    if strategies.is_empty() {
        return Err("Список стратегий пуст".to_string());
    }

    let mut cfg = state.config.lock().await.clone();
    {
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Probing;
        s.error_message = None;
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

    let _ = cloudflare::ensure_registered();
    let _ = cloudflare::set_mode(&cfg.cloudflare_mode);

    let mut results: Vec<ProbeResult> = Vec::new();
    let total = strategies.len();

    for (idx, strat) in strategies.iter().enumerate() {
        if state.cancel_probe.load(Ordering::Relaxed) {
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

        let _ = cloudflare::disconnect();
        stop_zapret_internal(&state).await;
        tokio::time::sleep(Duration::from_millis(400)).await;

        let started_child = match zapret::start_zapret_process(strat, &cfg) {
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
        *state.zapret_child.lock().await = Some(started_child);
        tokio::time::sleep(Duration::from_millis(1200)).await;

        let _ = cloudflare::connect();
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

        let _ = cloudflare::disconnect();
        stop_zapret_internal(&state).await;
        tokio::time::sleep(Duration::from_millis(400)).await;

        if let Ok(child) = zapret::start_zapret_process(&best_res.strategy, &cfg) {
            *state.zapret_child.lock().await = Some(child);
            tokio::time::sleep(Duration::from_millis(1200)).await;
            let _ = cloudflare::connect();
            let _ = wait_for_warp_connected(12, &state.cancel_probe).await;
        }

        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Connected;
        s.active_strategy = Some(best_res.strategy);
        s.latency_ms = best_res.latency_ms;
        s.warp_status = cloudflare::get_status();
        s.error_message = None;
    } else {
        let _ = cloudflare::disconnect();
        stop_zapret_internal(&state).await;
        let mut s = state.status.lock().await;
        s.phase = ConnectionPhase::Disconnected;
        s.active_strategy = None;
        s.latency_ms = None;
        s.warp_status = cloudflare::get_status();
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
        "Остановка соединений и запуск установщика обновления...",
    )
    .await;

    // Cleanly stop Cloudflare and Zapret before launching the installer
    if cloudflare::is_cloudflare_installed() {
        let _ = cloudflare::disconnect();
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    stop_zapret_internal(&state).await;

    #[cfg(target_os = "windows")]
    {
        let ext = installer_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let spawn_res = if ext == "msi" {
            std::process::Command::new("msiexec")
                .args(["/i", &installer_path.to_string_lossy(), "/qb"])
                .spawn()
        } else {
            std::process::Command::new(&installer_path).spawn()
        };
        spawn_res.map_err(|e| format!("Не удалось запустить установщик: {e}"))?;
        app.exit(0);
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = installer_path;
        Err("Самообновление установщиком поддерживается только на Windows".to_string())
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
                        let _ = cloudflare::disconnect();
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
