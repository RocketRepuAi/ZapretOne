import {
  CheckCircle2,
  Gauge,
  Loader2,
  Play,
  Sparkles,
  StopCircle,
  XCircle,
} from "lucide-react";
import type {
  AppConfig,
  EnvironmentStatus,
  ProbeProgressPayload,
  ProbeResult,
  StatusSnapshot,
} from "../types";

interface StrategiesViewProps {
  env: EnvironmentStatus;
  config: AppConfig;
  status: StatusSnapshot;
  probeProgress: ProbeProgressPayload | null;
  probeResults: ProbeResult[];
  onRunProbe: (stopOnFirst: boolean) => void;
  onCancelProbe: () => void;
  onActivateStrategy: (strategy: string) => void;
}

export function StrategiesView({
  env,
  config,
  status,
  probeProgress,
  probeResults,
  onRunProbe,
  onCancelProbe,
  onActivateStrategy,
}: StrategiesViewProps) {
  const isProbing = status.phase === "probing";
  const isBusy =
    status.phase === "startingZapret" ||
    status.phase === "connectingCloudflare" ||
    status.phase === "disconnecting";

  const resultMap = new Map(probeResults.map((r) => [r.strategy, r]));

  return (
    <div className="h-full flex flex-col p-6 overflow-hidden">
      <div className="flex items-start justify-between gap-4 mb-5">
        <div>
          <h2 className="text-xl font-semibold text-white">Стратегии Zapret</h2>
          <p className="text-xs text-zinc-400 mt-1">
            Выберите стратегию вручную или запустите автоматический подбор в связке с Cloudflare
          </p>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          {isProbing ? (
            <button
              onClick={onCancelProbe}
              className="px-3.5 py-2 rounded-lg text-xs font-medium bg-red-950/70 hover:bg-red-900/70 border border-red-800/60 text-red-200 transition cursor-pointer flex items-center gap-1.5"
            >
              <StopCircle className="w-3.5 h-3.5" />
              Остановить
            </button>
          ) : (
            <>
              <button
                onClick={() => onRunProbe(true)}
                disabled={isBusy || env.strategies.length === 0}
                className="px-3.5 py-2 rounded-lg text-xs font-semibold bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
              >
                <Sparkles className="w-3.5 h-3.5" />
                Быстрый подбор
              </button>
              <button
                onClick={() => onRunProbe(false)}
                disabled={isBusy || env.strategies.length === 0}
                className="px-3.5 py-2 rounded-lg text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5"
              >
                <Gauge className="w-3.5 h-3.5 text-accent-400" />
                Тест всех
              </button>
            </>
          )}
        </div>
      </div>

      {/* Live Probe Progress Bar */}
      {isProbing && probeProgress && (
        <div className="mb-4 p-3.5 rounded-xl bg-surface-850 border border-accent-700/50">
          <div className="flex items-center justify-between text-xs mb-2">
            <span className="text-accent-300 flex items-center gap-2">
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
              Тестирование: <b>{probeProgress.currentStrategy}</b>
            </span>
            <span className="text-zinc-400">
              {probeProgress.currentIndex} / {probeProgress.total}
            </span>
          </div>
          <div className="w-full h-1.5 bg-surface-900 rounded-full overflow-hidden">
            <div
              className="h-full bg-accent-400 transition-all duration-300"
              style={{
                width: `${Math.round(
                  (probeProgress.currentIndex / Math.max(probeProgress.total, 1)) * 100
                )}%`,
              }}
            />
          </div>
        </div>
      )}

      {/* Strategy List */}
      <div className="flex-1 overflow-y-auto space-y-2 pr-1">
        {env.strategies.length === 0 ? (
          <div className="p-8 text-center rounded-xl bg-surface-850 border border-surface-700 text-sm text-zinc-400">
            Стратегии не найдены. Установите или обновите Zapret во вкладке «Обновления».
          </div>
        ) : (
          env.strategies.map((strat) => {
            const isSelected = config.selectedStrategy === strat;
            const isActive =
              status.phase === "connected" && status.activeStrategy === strat;
            const res = resultMap.get(strat);
            const isTestingNow =
              isProbing && probeProgress?.currentStrategy === strat;

            return (
              <div
                key={strat}
                className={`flex items-center justify-between gap-3 px-4 py-3 rounded-xl border transition ${
                  isActive
                    ? "bg-accent-900/40 border-accent-600/60"
                    : isSelected
                      ? "bg-surface-850 border-accent-700/50"
                      : "bg-surface-850/70 border-surface-700/70 hover:border-surface-700"
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  {isTestingNow ? (
                    <Loader2 className="w-4 h-4 text-accent-400 animate-spin shrink-0" />
                  ) : res ? (
                    res.success ? (
                      <CheckCircle2 className="w-4 h-4 text-accent-400 shrink-0" />
                    ) : (
                      <XCircle className="w-4 h-4 text-red-400/80 shrink-0" />
                    )
                  ) : (
                    <span
                      className={`w-2.5 h-2.5 rounded-full shrink-0 ${
                        isActive
                          ? "bg-accent-400"
                          : isSelected
                            ? "bg-accent-600"
                            : "bg-zinc-600"
                      }`}
                    />
                  )}

                  <div className="min-w-0">
                    <div className="text-sm font-medium text-zinc-100 truncate">
                      {strat.replace(/\.bat$/i, "")}
                    </div>
                    {res?.error && (
                      <div className="text-[11px] text-red-300/80 truncate">
                        {res.error}
                      </div>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-2.5 shrink-0">
                  {res?.success && res.latencyMs !== null && (
                    <span className="text-xs font-mono text-accent-300 bg-accent-900/50 px-2 py-0.5 rounded-md">
                      {res.latencyMs} мс
                    </span>
                  )}

                  {isActive ? (
                    <span className="text-xs font-medium text-accent-300 px-2.5 py-1 rounded-lg bg-accent-900/70">
                      Активна
                    </span>
                  ) : (
                    <button
                      onClick={() => onActivateStrategy(strat)}
                      disabled={isProbing || isBusy}
                      className="px-3 py-1.5 rounded-lg text-xs font-medium bg-surface-800 hover:bg-accent-500 hover:text-surface-950 text-zinc-200 transition cursor-pointer disabled:opacity-40 flex items-center gap-1"
                    >
                      <Play className="w-3 h-3" />
                      Запустить
                    </button>
                  )}
                </div>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}
