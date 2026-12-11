import { useState } from "react";
import {
  CheckCircle2,
  CloudDownload,
  Loader2,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Wrench,
} from "lucide-react";
import {
  installCloudflare,
  installOrUpdateZapret,
  updateConfig,
} from "../api";
import type { AppConfig, EnvironmentStatus } from "../types";
import { BrandLogo } from "./CloudEmblem";

interface SetupWizardProps {
  env: EnvironmentStatus;
  config: AppConfig;
  downloadPct: number;
  onRefresh: () => Promise<void>;
  onFinishAndProbe: () => void;
  onClose: () => void;
}

export function SetupWizard({
  env,
  config,
  downloadPct,
  onRefresh,
  onFinishAndProbe,
  onClose,
}: SetupWizardProps) {
  const [installingZapret, setInstallingZapret] = useState(false);
  const [installingCf, setInstallingCf] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const bothReady = env.zapretInstalled && env.cloudflareInstalled;

  const handleInstallZapret = async () => {
    setError(null);
    setInstallingZapret(true);
    try {
      await installOrUpdateZapret();
      await onRefresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setInstallingZapret(false);
    }
  };

  const handleInstallCloudflare = async () => {
    setError(null);
    setInstallingCf(true);
    try {
      await installCloudflare();
      await onRefresh();
    } catch (e) {
      setError(String(e));
    } finally {
      setInstallingCf(false);
    }
  };

  const handleComplete = async (runProbe: boolean) => {
    await updateConfig({ ...config, onboardingCompleted: true });
    await onRefresh();
    if (runProbe) {
      onFinishAndProbe();
    } else {
      onClose();
    }
  };

  return (
    <div className="h-full flex flex-col items-center justify-center p-6 overflow-y-auto">
      <div className="w-full max-w-lg bg-surface-850 border border-surface-700 rounded-2xl p-6 shadow-2xl">
        <div className="flex items-center gap-3 mb-2">
          <BrandLogo />
          <div>
            <h1 className="text-lg font-semibold text-white">
              Первичная настройка ZapretOne
            </h1>
            <p className="text-xs text-zinc-400">
              Подготовим оба компонента для автоматической работы в один клик
            </p>
          </div>
        </div>

        <div className="mt-5 space-y-3">
          {/* Step 1: Zapret */}
          <div className="p-4 rounded-xl bg-surface-900 border border-surface-700">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-3">
                {env.zapretInstalled ? (
                  <CheckCircle2 className="w-5 h-5 text-accent-400 shrink-0" />
                ) : (
                  <ShieldCheck className="w-5 h-5 text-zinc-400 shrink-0" />
                )}
                <div>
                  <div className="text-sm font-medium text-white">
                    1. Zapret (flowseal/zapret-discord-youtube)
                  </div>
                  <div className="text-xs text-zinc-400">
                    {env.zapretInstalled
                      ? `Установлен (версия ${env.zapretVersion ?? "локальная"}, стратегий: ${env.strategies.length})`
                      : "Скачает актуальный релиз напрямую с GitHub"}
                  </div>
                </div>
              </div>

              {!env.zapretInstalled && (
                <button
                  onClick={handleInstallZapret}
                  disabled={installingZapret}
                  className="px-3.5 py-2 rounded-lg text-xs font-medium bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5 shrink-0"
                >
                  {installingZapret ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <CloudDownload className="w-3.5 h-3.5" />
                  )}
                  {installingZapret ? `${downloadPct}%` : "Скачать"}
                </button>
              )}
            </div>

            {installingZapret && (
              <div className="mt-3 w-full h-1.5 bg-surface-800 rounded-full overflow-hidden">
                <div
                  className="h-full bg-accent-400 transition-all duration-300"
                  style={{ width: `${Math.max(downloadPct, 8)}%` }}
                />
              </div>
            )}
          </div>

          {/* Step 2: Cloudflare One Client */}
          <div className="p-4 rounded-xl bg-surface-900 border border-surface-700">
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-3">
                {env.cloudflareInstalled ? (
                  <CheckCircle2 className="w-5 h-5 text-accent-400 shrink-0" />
                ) : (
                  <Wrench className="w-5 h-5 text-zinc-400 shrink-0" />
                )}
                <div>
                  <div className="text-sm font-medium text-white">
                    2. Cloudflare One Client (WARP)
                  </div>
                  <div className="text-xs text-zinc-400">
                    {env.cloudflareInstalled
                      ? "Найден в системе и готов к управлению через warp-cli"
                      : "Установит официальный клиент и настроит режим Трафик и DNS"}
                  </div>
                </div>
              </div>

              {!env.cloudflareInstalled && (
                <button
                  onClick={handleInstallCloudflare}
                  disabled={installingCf}
                  className="px-3.5 py-2 rounded-lg text-xs font-medium bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer disabled:opacity-50 flex items-center gap-1.5 shrink-0"
                >
                  {installingCf ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <CloudDownload className="w-3.5 h-3.5" />
                  )}
                  {installingCf ? "Установка..." : "Установить"}
                </button>
              )}
            </div>
          </div>
        </div>

        {error && (
          <div className="mt-3 p-3 rounded-lg bg-red-950/50 border border-red-800/60 text-xs text-red-200">
            {error}
          </div>
        )}

        <div className="mt-6 flex items-center justify-between gap-3">
          <button
            onClick={onRefresh}
            className="px-3 py-2 rounded-lg text-xs text-zinc-400 hover:text-white hover:bg-surface-800 transition cursor-pointer flex items-center gap-1.5"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            Проверить снова
          </button>

          <div className="flex items-center gap-2">
            <button
              onClick={() => handleComplete(false)}
              className="px-3.5 py-2 rounded-lg text-xs text-zinc-300 hover:text-white bg-surface-800 hover:bg-surface-700 transition cursor-pointer"
            >
              {bothReady ? "На главную" : "Пропустить"}
            </button>

            {bothReady && (
              <button
                onClick={() => handleComplete(true)}
                className="px-4 py-2 rounded-lg text-xs font-semibold bg-accent-500 hover:bg-accent-400 text-surface-950 transition cursor-pointer flex items-center gap-1.5"
              >
                <Sparkles className="w-3.5 h-3.5" />
                Подобрать стратегию и подключить
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
