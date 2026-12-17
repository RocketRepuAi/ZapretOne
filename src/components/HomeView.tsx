import { useEffect, useState } from "react";
import {
  Activity,
  ChevronDown,
  Loader2,
  ShieldAlert,
  Sparkles,
  X,
  Zap,
} from "lucide-react";
import type {
  AppConfig,
  EnvironmentStatus,
  ProbeProgressPayload,
  StatusSnapshot,
} from "../types";
import { CloudEmblem } from "./CloudEmblem";

interface HomeViewProps {
  status: StatusSnapshot;
  env: EnvironmentStatus;
  config: AppConfig;
  appVersion: string;
  probeProgress: ProbeProgressPayload | null;
  onConnect: () => void;
  onDisconnect: () => void;
  onStopStandby: () => void;
  onCancelProbe: () => void;
  onQuickAutoProbe: () => void;
  onSelectStrategy: (strategy: string) => void;
  onSelectCloudflareMode: (mode: string) => void;
  onOpenWizard: () => void;
}

export function HomeView({
  status,
  env,
  config,
  appVersion,
  probeProgress,
  onConnect,
  onDisconnect,
  onStopStandby,
  onCancelProbe,
  onQuickAutoProbe,
  onSelectStrategy,
  onSelectCloudflareMode,
  onOpenWizard,
}: HomeViewProps) {
  const [standbyLeftSecs, setStandbyLeftSecs] = useState(0);

  useEffect(() => {
    const expiresAt = status.standbyExpiresAtMs;
    if (status.phase !== "disconnected" || !expiresAt || !status.standbyStrategy) {
      setStandbyLeftSecs(0);
      return;
    }

    const update = () => {
      const left = Math.max(0, Math.ceil((expiresAt - Date.now()) / 1000));
      setStandbyLeftSecs(left);
    };
    update();
    const id = window.setInterval(update, 500);
    return () => window.clearInterval(id);
  }, [status.phase, status.standbyExpiresAtMs, status.standbyStrategy]);

  const isConnected = status.phase === "connected";
  const isProbing = status.phase === "probing";
  const isConnecting =
    status.phase === "startingZapret" || status.phase === "connectingCloudflare";
  const isDisconnecting = status.phase === "disconnecting";
  const isBusy = isConnecting || isDisconnecting;
  const isStandbyReady =
    status.phase === "disconnected" &&
    status.standbyStrategy !== null &&
    standbyLeftSecs > 0;

  const missingDeps = !env.zapretInstalled || !env.cloudflareInstalled;

  const titleMap: Record<StatusSnapshot["phase"], string> = {
    disconnected: "Отключено",
    startingZapret: "Запуск Zapret…",
    connectingCloudflare: "Подключение Cloudflare…",
    probing: "Подбор стратегии…",
    connected: "Подключено",
    disconnecting: "Отключение…",
    error: "Ошибка подключения",
  };

  const subtitleMap: Record<StatusSnapshot["phase"], string> = {
    disconnected: isStandbyReady
      ? "Cloudflare отключён. Тёплый резерв активен для мгновенного возврата."
      : "Ваше интернет-подключение не защищено.",
    startingZapret: "Инициализация WinDivert и запуск обхода DPI…",
    connectingCloudflare: "Запуск туннеля Cloudflare One Client (WARP)…",
    probing: probeProgress
      ? `Проверка ${probeProgress.currentIndex}/${probeProgress.total}: ${probeProgress.currentStrategy}`
      : "Тестирование доступных стратегий Zapret…",
    connected: "Zapret + Cloudflare One активны. Соединение защищено.",
    disconnecting: "Остановка туннеля Cloudflare…",
    error: status.errorMessage ?? "Не удалось установить соединение.",
  };

  const currentStrategy =
    config.selectedStrategy ?? env.strategies[0] ?? "";

  return (
    <div className="h-full flex flex-col items-center justify-between px-8 py-7 overflow-y-auto">
      <div className="w-full" />

      {/* Center Cloudflare-One-style hero */}
      <div className="flex flex-col items-center text-center max-w-md w-full">
        <CloudEmblem phase={status.phase} />

        <h1 className="mt-2 text-3xl font-bold tracking-tight text-white">
          {titleMap[status.phase]}
        </h1>

        <p
          className={`mt-2 text-sm leading-relaxed ${
            status.phase === "error" ? "text-red-300" : "text-zinc-400"
          }`}
        >
          {subtitleMap[status.phase]}
        </p>

        {/* Primary Action Button */}
        <div className="mt-6 flex items-center gap-3">
          {missingDeps ? (
            <button
              onClick={onOpenWizard}
              className="px-7 py-2.5 rounded-xl text-sm font-semibold bg-accent-500 hover:bg-accent-400 text-surface-950 transition shadow-lg shadow-accent-900/40 cursor-pointer flex items-center gap-2"
            >
              <ShieldAlert className="w-4 h-4" />
              Настроить компоненты
            </button>
          ) : isProbing ? (
            <button
              onClick={onCancelProbe}
              className="px-7 py-2.5 rounded-xl text-sm font-semibold bg-surface-800 hover:bg-surface-700 border border-surface-700 text-white transition cursor-pointer flex items-center gap-2"
            >
              <Loader2 className="w-4 h-4 animate-spin text-accent-400" />
              Отменить подбор
            </button>
          ) : isConnecting ? (
            <button
              onClick={onDisconnect}
              className="px-7 py-2.5 rounded-xl text-sm font-semibold bg-surface-800 hover:bg-red-950/70 border border-surface-700 hover:border-red-700/60 text-white transition cursor-pointer flex items-center gap-2"
            >
              <Loader2 className="w-4 h-4 animate-spin text-accent-400" />
              Отменить
            </button>
          ) : isDisconnecting ? (
            <button
              disabled
              className="px-8 py-2.5 rounded-xl text-sm font-semibold bg-surface-800 border border-surface-700 text-zinc-300 opacity-75 flex items-center gap-2"
            >
              <Loader2 className="w-4 h-4 animate-spin" />
              Отключение…
            </button>
          ) : isConnected ? (
            <button
              onClick={onDisconnect}
              className="px-8 py-2.5 rounded-xl text-sm font-semibold bg-surface-800 hover:bg-red-950/70 border border-surface-700 hover:border-red-700/60 text-white transition cursor-pointer"
            >
              Отключить
            </button>
          ) : (
            <button
              onClick={onConnect}
              className="px-8 py-2.5 rounded-xl text-sm font-semibold bg-accent-500 hover:bg-accent-400 active:bg-accent-600 text-surface-950 transition shadow-lg shadow-accent-900/40 cursor-pointer flex items-center gap-2"
            >
              {isStandbyReady && <Zap className="w-4 h-4" />}
              {isStandbyReady ? "Быстро подключить" : "Подключить"}
            </button>
          )}
        </div>

        {/* Warm Standby Badge when disconnected with Zapret held ready */}
        {isStandbyReady && (
          <div className="mt-3.5 inline-flex items-center gap-2 px-3 py-1 rounded-full bg-accent-900/40 border border-accent-700/40 text-xs text-accent-300">
            <Zap className="w-3 h-3 text-accent-400" />
            <span>Тёплый резерв · {standbyLeftSecs}с</span>
            <button
              onClick={onStopStandby}
              title="Остановить Zapret сейчас"
              className="ml-0.5 p-0.5 rounded-full hover:bg-accent-800/60 text-accent-300/80 hover:text-white transition cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        )}

        {/* Strategy & Cloudflare Mode selectors */}
        {!missingDeps && (
          <div className="mt-6 w-full max-w-xs text-left space-y-3">
            <div>
              <div className="flex items-center justify-between mb-1.5">
                <label className="text-xs font-medium text-zinc-400">
                  Стратегия Zapret
                </label>
                <button
                  onClick={onQuickAutoProbe}
                  disabled={isBusy || isProbing}
                  className="text-xs text-accent-400 hover:text-accent-300 transition flex items-center gap-1 cursor-pointer disabled:opacity-40"
                  title="Автоматически подобрать рабочую стратегию"
                >
                  <Sparkles className="w-3 h-3" />
                  Автоподбор
                </button>
              </div>

              <div className="relative">
                <select
                  value={currentStrategy}
                  disabled={isBusy || isProbing || env.strategies.length === 0}
                  onChange={(e) => onSelectStrategy(e.target.value)}
                  className="w-full appearance-none bg-surface-850 hover:bg-surface-800 border border-surface-700 focus:border-accent-500 rounded-xl px-3.5 py-2.5 pr-9 text-sm text-zinc-100 outline-none transition cursor-pointer disabled:opacity-50"
                >
                  {env.strategies.length === 0 ? (
                    <option value="">Нет доступных стратегий</option>
                  ) : (
                    env.strategies.map((s) => (
                      <option key={s} value={s} className="bg-surface-900">
                        {s.replace(/\.bat$/i, "")}
                      </option>
                    ))
                  )}
                </select>
                <ChevronDown className="w-4 h-4 text-zinc-400 pointer-events-none absolute right-3 top-1/2 -translate-y-1/2" />
              </div>
            </div>

            <div>
              <label className="block text-xs font-medium text-zinc-400 mb-1.5">
                Режим Cloudflare
              </label>
              <div className="relative">
                <select
                  value={config.cloudflareMode}
                  disabled={isBusy || isProbing}
                  onChange={(e) => onSelectCloudflareMode(e.target.value)}
                  className="w-full appearance-none bg-surface-850 hover:bg-surface-800 border border-surface-700 focus:border-accent-500 rounded-xl px-3.5 py-2.5 pr-9 text-sm text-zinc-100 outline-none transition cursor-pointer disabled:opacity-50"
                >
                  <option value="warp" className="bg-surface-900">
                    Трафик и DNS (WARP)
                  </option>
                  <option value="warp+doh" className="bg-surface-900">
                    WARP + DNS over HTTPS
                  </option>
                  <option value="doh" className="bg-surface-900">
                    Только DNS (DoH)
                  </option>
                </select>
                <ChevronDown className="w-4 h-4 text-zinc-400 pointer-events-none absolute right-3 top-1/2 -translate-y-1/2" />
              </div>
            </div>
          </div>
        )}

        {/* Live Telemetry Strip when connected */}
        {isConnected && (
          <div className="mt-6 flex items-center justify-center gap-3 flex-wrap">
            <div className="px-3 py-1.5 rounded-full bg-accent-900/60 border border-accent-700/50 text-xs text-accent-300 flex items-center gap-1.5">
              <span className="w-1.5 h-1.5 rounded-full bg-accent-400" />
              Cloudflare: {config.cloudflareMode.toUpperCase()}
            </div>
            {status.latencyMs !== null && (
              <div className="px-3 py-1.5 rounded-full bg-surface-850 border border-surface-700 text-xs text-zinc-300 flex items-center gap-1.5">
                <Activity className="w-3.5 h-3.5 text-accent-400" />
                {status.latencyMs} мс
              </div>
            )}
          </div>
        )}
      </div>

      {/* Footer version line matching Cloudflare One Client */}
      <div className="text-[11px] text-zinc-500 pt-4">
        ZapretOne {appVersion} &nbsp;|&nbsp; Zapret {env.zapretVersion ?? "не установлен"}
      </div>
    </div>
  );
}
