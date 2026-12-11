import { useState } from "react";
import {
  CheckCircle2,
  CloudDownload,
  ExternalLink,
  History,
  Loader2,
  RefreshCw,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  checkZapretUpdate,
  installOrUpdateZapret,
  rollbackZapretVersion,
} from "../api";
import type { EnvironmentStatus, ZapretReleaseInfo } from "../types";

interface UpdatesViewProps {
  env: EnvironmentStatus;
  downloadPct: number;
  onRefreshEnv: () => Promise<void>;
}

export function UpdatesView({
  env,
  downloadPct,
  onRefreshEnv,
}: UpdatesViewProps) {
  const [release, setRelease] = useState<ZapretReleaseInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [rollingBack, setRollingBack] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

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
    <div className="h-full flex flex-col p-6 overflow-y-auto">
      <div className="mb-5">
        <h2 className="text-xl font-semibold text-white">Обновления Zapret</h2>
        <p className="text-xs text-zinc-400 mt-1">
          Автоматическая синхронизация с репозиторием flowseal/zapret-discord-youtube
        </p>
      </div>

      {/* Main Update Card */}
      <div className="p-5 rounded-2xl bg-surface-850 border border-surface-700 space-y-4">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-xs text-zinc-400">Установленная версия</div>
            <div className="text-lg font-semibold text-white mt-0.5">
              {env.zapretInstalled
                ? env.zapretVersion ?? "Локальная сборка"
                : "Не установлен"}
            </div>
            <div className="text-xs text-zinc-500 mt-0.5">
              Доступно стратегий: {env.strategies.length}
            </div>
          </div>

          <div className="flex items-center gap-2">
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
              className="px-4 py-2 rounded-lg text-xs font-semibold bg-khaki-500 hover:bg-khaki-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
            >
              {updating ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <CloudDownload className="w-3.5 h-3.5" />
              )}
              {updating
                ? `Установка ${downloadPct}%`
                : env.zapretInstalled
                  ? "Обновить сейчас"
                  : "Установить Zapret"}
            </button>
          </div>
        </div>

        {updating && (
          <div className="w-full h-1.5 bg-surface-900 rounded-full overflow-hidden">
            <div
              className="h-full bg-khaki-400 transition-all duration-300"
              style={{ width: `${Math.max(downloadPct, 6)}%` }}
            />
          </div>
        )}

        {release && (
          <div className="pt-3 border-t border-surface-700 flex items-center justify-between text-xs">
            <div className="text-zinc-300">
              Последний релиз на GitHub:{" "}
              <span className="font-semibold text-khaki-300">
                {release.tagName}
              </span>
              {release.updateAvailable && (
                <span className="ml-2 px-2 py-0.5 rounded-full bg-khaki-900/70 text-khaki-300 text-[11px]">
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
      </div>

      {message && (
        <div className="mt-4 p-3.5 rounded-xl bg-khaki-900/40 border border-khaki-700/50 text-xs text-khaki-300 flex items-center gap-2">
          <CheckCircle2 className="w-4 h-4 shrink-0" />
          {message}
        </div>
      )}

      {error && (
        <div className="mt-4 p-3.5 rounded-xl bg-red-950/50 border border-red-800/60 text-xs text-red-200">
          {error}
        </div>
      )}

      {/* Rollback & Safety Info */}
      <div className="mt-5 p-4 rounded-2xl bg-surface-850/70 border border-surface-700/70 space-y-3">
        <div className="flex items-center justify-between gap-3">
          <div>
            <div className="text-sm font-medium text-white">
              Резервная копия и откат
            </div>
            <div className="text-xs text-zinc-400 mt-0.5">
              Перед каждым обновлением ZapretOne сохраняет предыдущую версию и ваши файлы{" "}
              <code className="text-khaki-300">*-user.txt</code>.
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
