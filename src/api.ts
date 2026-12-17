import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppReleaseInfo,
  EnvironmentStatus,
  LogEntry,
  ProbeProgressPayload,
  ProbeResult,
  StatusSnapshot,
  ZapretReleaseInfo,
} from "./types";

export const isTauri = () =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function getConfig(): Promise<AppConfig> {
  return invoke<AppConfig>("get_config");
}

export async function updateConfig(newConfig: AppConfig): Promise<AppConfig> {
  return invoke<AppConfig>("update_config", { newConfig });
}

export async function getEnvironmentStatus(): Promise<EnvironmentStatus> {
  return invoke<EnvironmentStatus>("get_environment_status");
}

export async function getStatus(): Promise<StatusSnapshot> {
  return invoke<StatusSnapshot>("get_status");
}

export async function getLogs(): Promise<LogEntry[]> {
  return invoke<LogEntry[]>("get_logs");
}

export async function clearLogs(): Promise<void> {
  return invoke("clear_logs");
}

export async function connectAll(strategy?: string | null): Promise<StatusSnapshot> {
  return invoke<StatusSnapshot>("connect_all", { strategy: strategy ?? null });
}

export async function disconnectAll(): Promise<StatusSnapshot> {
  return invoke<StatusSnapshot>("disconnect_all");
}

export async function stopStandby(): Promise<StatusSnapshot> {
  return invoke<StatusSnapshot>("stop_standby");
}

export async function cancelProbe(): Promise<void> {
  return invoke("cancel_probe");
}

export async function autoProbeStrategies(stopOnFirst: boolean): Promise<ProbeResult[]> {
  return invoke<ProbeResult[]>("auto_probe_strategies", { stopOnFirst });
}

export async function checkZapretUpdate(): Promise<ZapretReleaseInfo> {
  return invoke<ZapretReleaseInfo>("check_zapret_update");
}

export async function installOrUpdateZapret(): Promise<ZapretReleaseInfo> {
  return invoke<ZapretReleaseInfo>("install_or_update_zapret");
}

export async function rollbackZapretVersion(): Promise<void> {
  return invoke("rollback_zapret_version");
}

export async function installCloudflare(): Promise<string> {
  return invoke<string>("install_cloudflare");
}

export async function openZapretFolder(): Promise<void> {
  return invoke("open_zapret_folder");
}

export function onStatusChanged(cb: (s: StatusSnapshot) => void): Promise<UnlistenFn> {
  return listen<StatusSnapshot>("status-changed", (e) => cb(e.payload));
}

export function onLogEntry(cb: (entry: LogEntry) => void): Promise<UnlistenFn> {
  return listen<LogEntry>("log-entry", (e) => cb(e.payload));
}

export function onProbeProgress(
  cb: (payload: ProbeProgressPayload) => void
): Promise<UnlistenFn> {
  return listen<ProbeProgressPayload>("probe-progress", (e) => cb(e.payload));
}

export function onDownloadProgress(cb: (pct: number) => void): Promise<UnlistenFn> {
  return listen<number>("download-progress", (e) => cb(e.payload));
}

export async function getAppVersion(): Promise<string> {
  return invoke<string>("get_app_version");
}

export async function checkAppUpdate(): Promise<AppReleaseInfo> {
  return invoke<AppReleaseInfo>("check_app_update");
}

export async function installAppUpdate(): Promise<void> {
  return invoke("install_app_update");
}

export function onAppDownloadProgress(cb: (pct: number) => void): Promise<UnlistenFn> {
  return listen<number>("app-download-progress", (e) => cb(e.payload));
}
