import { useState } from "react";
import {
  CheckCircle2,
  CloudDownload,
  ExternalLink,
  History,
  Loader2,
  RefreshCw,
  Rocket,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  checkAppUpdate,
  checkZapretUpdate,
  installAppUpdate,
  installOrUpdateZapret,
  rollbackZapretVersion,
} from "../api";
import type {
  AppReleaseInfo,
  EnvironmentStatus,
  ZapretReleaseInfo,
} from "../types";

interface UpdatesViewProps {
  env: EnvironmentStatus;
  appVersion: string;
  downloadPct: number;
  appDownloadPct: number;
  onRefreshEnv: () => Promise<void>;
}

export function UpdatesView({
  env,
  appVersion,
  downloadPct,
  appDownloadPct,
  onRefreshEnv,
}: UpdatesViewProps) {
  // ZapretOne app self-updater state
  const [appRelease, setAppRelease] = useState<AppReleaseInfo | null>(null);
  const [checkingApp, setCheckingApp] = useState(false);
  const [updatingApp, setUpdatingApp] = useState(false);
  const [appMessage, setAppMessage] = useState<string | null>(null);
  const [appError, setAppError] = useState<string | null>(null);

  // Zapret core updater state
  const [release, setRelease] = useState<ZapretReleaseInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [rollingBack, setRollingBack] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const handleCheckApp = async () => {
    setAppError(null);
    setAppMessage(null);
    setCheckingApp(true);
    try {
      const info = await checkAppUpdate();
      setAppRelease(info);
      if (!info.updateAvailable) {
        setAppMessage(`У вас установлена последняя версия ZapretOne (${info.currentVersion}).`);
      }
    } catch (e) {
      setAppError(String(e));
    } finally {
      setCheckingApp(false);
    }
  };

  const handleUpdateApp = async () => {
    setAppError(null);
    setAppMessage(null);
    setUpdatingApp(true);
    try {
      await installAppUpdate();
    } catch (e) {
      setAppError(String(e));
      setUpdatingApp(false);
    }
  };

  const handleCheck = async () => {
    setError(null);
    setMessage(null);
    setChecking(true);
    try {
      const info = await checkZapretUpdate();
      setRelease(info);
      if (!info.updateAvailable) {
        setMessage("У вас установлена самая свежая версия Zapret.");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setChecking(false);
    }
  };

  const handleUpdate = async () => {
    setError(null);
    setMessage(null);
    setUpdating(true);
    try {
      const info = await installOrUpdateZapret();
      setRelease(info);
      await onRefreshEnv();
      setMessage(
        `Zapret успешно обновлён до версии ${info.tagName}. Пользовательские списки сохранены.`
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setUpdating(false);
    }
  };

  const handleRollback = async () => {
    setError(null);
    setMessage(null);
    setRollingBack(true);
    try {
      await rollbackZapretVersion();
      await onRefreshEnv();
      setMessage("Выполнен откат к предыдущей версии Zapret.");
    } catch (e) {
      setError(String(e));
    } finally {
      setRollingBack(false);
    }
  };

  return (
    <div className="h-full flex flex-col p-6 overflow-y-auto space-y-5">
      <div>
        <h2 className="text-xl font-semibold text-white">Обновления</h2>
        <p className="text-xs text-zinc-400 mt-1">
          Обновление самого приложения ZapretOne и ядра flowseal/zapret-discord-youtube
        </p>
      </div>

      {/* Card 1: ZapretOne Self-Updater */}
      <div className="p-5 rounded-2xl bg-surface-850 border border-surface-700 space-y-4">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-xs text-zinc-400">Приложение ZapretOne</div>
            <div className="text-lg font-semibold text-white mt-0.5">
              v{appVersion}
            </div>
            <div className="text-xs text-zinc-500 mt-0.5">
              Скачает новую версию, тихо обновит приложение и автоматически перезапустит его
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              onClick={handleCheckApp}
              disabled={checkingApp || updatingApp}
              className="px-3.5 py-2 rounded-lg text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
            >
              <RefreshCw
                className={`w-3.5 h-3.5 ${checkingApp ? "animate-spin" : ""}`}
              />
              Проверить
            </button>

            <button
              onClick={handleUpdateApp}
              disabled={
                updatingApp ||
                checkingApp ||
                (appRelease !== null && !appRelease.updateAvailable)
              }
              className="px-4 py-2 rounded-lg text-xs font-semibold bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
            >
              {updatingApp ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Rocket className="w-3.5 h-3.5" />
              )}
              {updatingApp
                ? appDownloadPct >= 100
                  ? "Установка и перезапуск…"
                  : `Загрузка ${appDownloadPct}%`
                : "Обновить приложение"}
            </button>
          </div>
        </div>

        {updatingApp && (
          <div className="w-full h-1.5 bg-surface-900 rounded-full overflow-hidden">
            <div
              className="h-full bg-accent-400 transition-all duration-300"
              style={{ width: `${Math.max(appDownloadPct, 6)}%` }}
            />
          </div>
        )}

        {appRelease && (
          <div className="pt-3 border-t border-surface-700 flex items-center justify-between text-xs">
            <div className="text-zinc-300">
              Последний релиз ZapretOne:{" "}
              <span className="font-semibold text-accent-300">
                v{appRelease.latestVersion}
              </span>
              {appRelease.updateAvailable && (
                <span className="ml-2 px-2 py-0.5 rounded-full bg-accent-900/70 text-accent-300 text-[11px]">
                  Доступно обновление
                </span>
              )}
            </div>
            <button
              onClick={() => openUrl(appRelease.htmlUrl)}
              className="text-zinc-400 hover:text-white transition flex items-center gap-1 cursor-pointer"
            >
              GitHub
              <ExternalLink className="w-3 h-3" />
            </button>
          </div>
        )}

        {appMessage && (
          <div className="p-3 rounded-xl bg-accent-900/40 border border-accent-700/50 text-xs text-accent-300 flex items-center gap-2">
            <CheckCircle2 className="w-4 h-4 shrink-0" />
            {appMessage}
          </div>
        )}

        {appError && (
          <div className="p-3 rounded-xl bg-red-950/50 border border-red-800/60 text-xs text-red-200">
            {appError}
          </div>
        )}
      </div>

      {/* Card 2: Zapret Core Updater */}
      <div className="p-5 rounded-2xl bg-surface-850 border border-surface-700 space-y-4">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-xs text-zinc-400">Ядро Zapret (flowseal)</div>
            <div className="text-lg font-semibold text-white mt-0.5">
              {env.zapretInstalled
                ? env.zapretVersion ?? "Локальная сборка"
                : "Не установлен"}
            </div>
            <div className="text-xs text-zinc-500 mt-0.5">
              Доступно стратегий: {env.strategies.length}
            </div>
          </div>

          <div className="flex items-center gap-2 shrink-0">
            <button
              onClick={handleCheck}
              disabled={checking || updating}
              className="px-3.5 py-2 rounded-lg text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checking ? "animate-spin" : ""}`} />
              Проверить
            </button>

            <button
              onClick={handleUpdate}
              disabled={updating || checking}
              className="px-4 py-2 rounded-lg text-xs font-semibold bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
            >
              {updating ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <CloudDownload className="w-3.5 h-3.5" />
              )}
              {updating
                ? `Установка ${downloadPct}%`
                : env.zapretInstalled
                  ? "Обновить Zapret"
                  : "Установить Zapret"}
            </button>
          </div>
        </div>

        {updating && (
          <div className="w-full h-1.5 bg-surface-900 rounded-full overflow-hidden">
            <div
              className="h-full bg-accent-400 transition-all duration-300"
              style={{ width: `${Math.max(downloadPct, 6)}%` }}
            />
          </div>
        )}

        {release && (
          <div className="pt-3 border-t border-surface-700 flex items-center justify-between text-xs">
            <div className="text-zinc-300">
              Последний релиз Zapret:{" "}
              <span className="font-semibold text-accent-300">
                {release.tagName}
              </span>
              {release.updateAvailable && (
                <span className="ml-2 px-2 py-0.5 rounded-full bg-accent-900/70 text-accent-300 text-[11px]">
                  Доступно обновление
                </span>
              )}
            </div>
            <button
              onClick={() => openUrl(release.htmlUrl)}
              className="text-zinc-400 hover:text-white transition flex items-center gap-1 cursor-pointer"
            >
              GitHub
              <ExternalLink className="w-3 h-3" />
            </button>
          </div>
        )}

        {message && (
          <div className="p-3 rounded-xl bg-accent-900/40 border border-accent-700/50 text-xs text-accent-300 flex items-center gap-2">
            <CheckCircle2 className="w-4 h-4 shrink-0" />
            {message}
          </div>
        )}

        {error && (
          <div className="p-3 rounded-xl bg-red-950/50 border border-red-800/60 text-xs text-red-200">
            {error}
          </div>
        )}
      </div>

      {/* Card 3: Zapret Rollback */}
      <div className="p-4 rounded-2xl bg-surface-850/70 border border-surface-700/70">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-medium text-white">
              Резервная копия Zapret
            </div>
            <div className="text-xs text-zinc-400 mt-0.5">
              Перед каждым обновлением сохраняется предыдущая версия и ваши файлы{" "}
              <code className="text-accent-300">*-user.txt</code>.
            </div>
          </div>

          <button
            onClick={handleRollback}
            disabled={!env.hasBackup || rollingBack || updating}
            className="px-3.5 py-2 rounded-lg text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-40 flex items-center gap-1.5 shrink-0"
          >
            {rollingBack ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <History className="w-3.5 h-3.5" />
            )}
            Откатить
          </button>
        </div>
      </div>
    </div>
  );
}
