import { useCallback, useEffect, useState } from "react";
import {
  CloudDownload,
  Globe,
  Network,
  Settings,
  Terminal,
} from "lucide-react";
import {
  autoProbeStrategies,
  cancelProbe,
  checkAppUpdate,
  checkZapretUpdate,
  clearLogs,
  connectAll,
  disconnectAll,
  getAppVersion,
  getConfig,
  getEnvironmentStatus,
  getLogs,
  getStatus,
  isTauri,
  onAppDownloadProgress,
  onDownloadProgress,
  onLogEntry,
  onProbeProgress,
  onStatusChanged,
  stopStandby,
  updateConfig,
} from "./api";
import { BrandLogo } from "./components/CloudEmblem";
import { HomeView } from "./components/HomeView";
import { LogsView } from "./components/LogsView";
import { SettingsView } from "./components/SettingsView";
import { SetupWizard } from "./components/SetupWizard";
import { StrategiesView } from "./components/StrategiesView";
import { UpdatesView } from "./components/UpdatesView";
import type {
  AppConfig,
  EnvironmentStatus,
  LogEntry,
  ProbeProgressPayload,
  ProbeResult,
  StatusSnapshot,
} from "./types";

type TabId = "home" | "strategies" | "updates" | "settings" | "logs";

const DEFAULT_CONFIG: AppConfig = {
  selectedStrategy: null,
  cloudflareMode: "warp",
  cloudflareProtocol: "auto",
  gameFilterEnabled: false,
  youtubeWsMode: "ws-disorder",
  autoStart: false,
  startMinimized: true,
  autoConnect: false,
  autoCheckUpdates: true,
  minimizeToTray: true,
  fastReconnectEnabled: true,
  warmStandbySecs: 60,
  testUrl: "https://discord.com/api/v10/gateway",
  installedZapretVersion: null,
  onboardingCompleted: false,
};

const DEFAULT_ENV: EnvironmentStatus = {
  zapretInstalled: false,
  cloudflareInstalled: false,
  zapretVersion: null,
  strategies: [],
  warpStatus: "notInstalled",
  hasBackup: false,
  zapretPath: "",
};

const DEFAULT_STATUS: StatusSnapshot = {
  phase: "disconnected",
  activeStrategy: null,
  latencyMs: null,
  errorMessage: null,
  warpStatus: "disconnected",
  standbyStrategy: null,
  standbyExpiresAtMs: null,
};

export function App() {
  const [tab, setTab] = useState<TabId>("home");
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [env, setEnv] = useState<EnvironmentStatus>(DEFAULT_ENV);
  const [status, setStatus] = useState<StatusSnapshot>(DEFAULT_STATUS);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [probeProgress, setProbeProgress] =
    useState<ProbeProgressPayload | null>(null);
  const [probeResults, setProbeResults] = useState<ProbeResult[]>([]);
  const [downloadPct, setDownloadPct] = useState(0);
  const [appDownloadPct, setAppDownloadPct] = useState(0);
  const [appVersion, setAppVersion] = useState("1.0.7");
  const [showWizard, setShowWizard] = useState(false);
  const [hasUpdateBadge, setHasUpdateBadge] = useState(false);

  const refreshEnv = useCallback(async () => {
    if (!isTauri()) return;
    const [e, c, s] = await Promise.all([
      getEnvironmentStatus(),
      getConfig(),
      getStatus(),
    ]);
    setEnv(e);
    setConfig(c);
    setStatus(s);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;

    let mounted = true;
    const unlisteners: Array<() => void> = [];

    (async () => {
      const [e, c, s, initialLogs, ver] = await Promise.all([
        getEnvironmentStatus(),
        getConfig(),
        getStatus(),
        getLogs(),
        getAppVersion(),
      ]);
      if (!mounted) return;
      setEnv(e);
      setConfig(c);
      setStatus(s);
      setLogs(initialLogs);
      setAppVersion(ver);

      if (!e.zapretInstalled || !e.cloudflareInstalled) {
        if (!c.onboardingCompleted) {
          setShowWizard(true);
        }
      } else if (c.autoConnect && s.phase === "disconnected") {
        connectAll(c.selectedStrategy).catch(() => {});
      }

      if (c.autoCheckUpdates) {
        if (e.zapretInstalled) {
          checkZapretUpdate()
            .then((rel) => {
              if (mounted && rel.updateAvailable) {
                setHasUpdateBadge(true);
              }
            })
            .catch(() => {});
        }
        checkAppUpdate()
          .then((rel) => {
            if (mounted && rel.updateAvailable) {
              setHasUpdateBadge(true);
            }
          })
          .catch(() => {});
      }

      unlisteners.push(
        await onStatusChanged((next) => {
          if (mounted) setStatus(next);
        })
      );
      unlisteners.push(
        await onLogEntry((entry) => {
          if (mounted) setLogs((prev) => [...prev.slice(-299), entry]);
        })
      );
      unlisteners.push(
        await onProbeProgress((payload) => {
          if (mounted) {
            setProbeProgress(payload);
            setProbeResults(payload.results);
          }
        })
      );
      unlisteners.push(
        await onDownloadProgress((pct) => {
          if (mounted) setDownloadPct(pct);
        })
      );
      unlisteners.push(
        await onAppDownloadProgress((pct) => {
          if (mounted) setAppDownloadPct(pct);
        })
      );
    })();

    return () => {
      mounted = false;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  const handleConnect = async (strategyOverride?: string) => {
    try {
      await connectAll(strategyOverride ?? config.selectedStrategy);
    } catch {
      // Status and error details are pushed via status-changed & log-entry events
    }
  };

  const handleDisconnect = async () => {
    try {
      await disconnectAll();
    } catch {
      // Status updates arrive via status-changed event
    }
  };

  const handleStopStandby = async () => {
    try {
      await stopStandby();
    } catch {
      // Ignore errors
    }
  };

  const handleSelectStrategy = async (strategy: string) => {
    const prev = config;
    const next = { ...config, selectedStrategy: strategy };
    setConfig(next);
    if (isTauri()) {
      try {
        await updateConfig(next);
        if (status.phase === "connected") {
          await handleConnect(strategy);
        }
      } catch {
        setConfig(prev);
      }
    }
  };

  const handleSelectCloudflareMode = async (mode: string) => {
    const prev = config;
    const next = { ...config, cloudflareMode: mode };
    setConfig(next);
    if (isTauri()) {
      try {
        const saved = await updateConfig(next);
        setConfig(saved);
      } catch {
        setConfig(prev);
      }
    }
  };

  const handleUpdateConfig = async (next: AppConfig) => {
    const prev = config;
    setConfig(next);
    if (isTauri()) {
      try {
        const saved = await updateConfig(next);
        setConfig(saved);
      } catch (e) {
        setConfig(prev);
        throw e;
      }
    }
  };

  const handleRunProbe = async (stopOnFirst: boolean) => {
    setProbeResults([]);
    setProbeProgress(null);
    try {
      const results = await autoProbeStrategies(stopOnFirst);
      setProbeResults(results);
      await refreshEnv();
    } catch {
      await refreshEnv();
    } finally {
      setProbeProgress(null);
    }
  };

  const handleCancelProbe = async () => {
    await cancelProbe();
  };

  const handleClearLogs = async () => {
    if (isTauri()) await clearLogs();
    setLogs([]);
  };

  const navItems: Array<{
    id: TabId;
    label: string;
    icon: typeof Globe;
    badge?: boolean;
  }> = [
    { id: "home", label: "Главная", icon: Globe },
    { id: "strategies", label: "Стратегии", icon: Network },
    { id: "updates", label: "Обновления", icon: CloudDownload, badge: hasUpdateBadge },
    { id: "settings", label: "Настройки", icon: Settings },
    { id: "logs", label: "Логи", icon: Terminal },
  ];

  const isConnected = status.phase === "connected";

  return (
    <div className="h-screen w-screen flex bg-surface-900 text-zinc-100 overflow-hidden">
      {/* Left Sidebar matching Cloudflare One Client */}
      <aside className="w-52 bg-surface-950 border-r border-surface-700/60 flex flex-col justify-between p-3 shrink-0">
        <div>
          {/* Brand header */}
          <div className="flex items-center gap-2.5 px-2.5 py-2 mb-4">
            <BrandLogo />
            <span className="font-semibold text-sm tracking-tight text-white">
              ZapretOne
            </span>
          </div>

          {/* Navigation */}
          <nav className="space-y-1">
            {navItems.map((item) => {
              const Icon = item.icon;
              const active = !showWizard && tab === item.id;
              return (
                <button
                  key={item.id}
                  onClick={() => {
                    setShowWizard(false);
                    setTab(item.id);
                    if (item.id === "updates") setHasUpdateBadge(false);
                  }}
                  className={`w-full flex items-center justify-between px-3 py-2.5 rounded-xl text-sm font-medium transition cursor-pointer ${
                    active
                      ? "bg-surface-800 text-white"
                      : "text-zinc-400 hover:text-zinc-200 hover:bg-surface-900"
                  }`}
                >
                  <span className="flex items-center gap-3">
                    <Icon
                      className={`w-4 h-4 ${
                        active ? "text-accent-400" : "text-zinc-400"
                      }`}
                    />
                    {item.label}
                  </span>
                  {item.badge && (
                    <span className="w-2 h-2 rounded-full bg-accent-400" />
                  )}
                </button>
              );
            })}
          </nav>
        </div>

        {/* Bottom Status Indicator */}
        <div className="p-3 rounded-xl bg-surface-900 border border-surface-700/60 space-y-1.5 text-[11px]">
          <div className="flex items-center justify-between">
            <span className="text-zinc-400">Статус</span>
            <span
              className={`flex items-center gap-1.5 font-medium ${
                isConnected ? "text-accent-400" : "text-zinc-400"
              }`}
            >
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  isConnected ? "bg-accent-400" : "bg-zinc-500"
                }`}
              />
              {isConnected ? "Защищено" : "Отключено"}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">Zapret</span>
            <span className="text-zinc-300 font-mono">
              {env.zapretInstalled ? env.zapretVersion ?? "OK" : "Нет"}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">Cloudflare</span>
            <span className="text-zinc-300">
              {env.cloudflareInstalled ? "Установлен" : "Нет"}
            </span>
          </div>
        </div>
      </aside>

      {/* Main Content Area */}
      <main className="flex-1 min-w-0 h-full overflow-hidden">
        {showWizard ? (
          <SetupWizard
            env={env}
            config={config}
            downloadPct={downloadPct}
            onRefresh={refreshEnv}
            onClose={() => setShowWizard(false)}
            onFinishAndProbe={() => {
              setShowWizard(false);
              setTab("home");
              handleRunProbe(true);
            }}
          />
        ) : tab === "home" ? (
          <HomeView
            status={status}
            env={env}
            config={config}
            appVersion={appVersion}
            probeProgress={probeProgress}
            onConnect={() => handleConnect()}
            onDisconnect={handleDisconnect}
            onStopStandby={handleStopStandby}
            onCancelProbe={handleCancelProbe}
            onQuickAutoProbe={() => handleRunProbe(true)}
            onSelectStrategy={handleSelectStrategy}
            onSelectCloudflareMode={handleSelectCloudflareMode}
            onOpenWizard={() => setShowWizard(true)}
          />
        ) : tab === "strategies" ? (
          <StrategiesView
            env={env}
            config={config}
            status={status}
            probeProgress={probeProgress}
            probeResults={probeResults}
            onRunProbe={handleRunProbe}
            onCancelProbe={handleCancelProbe}
            onActivateStrategy={(s) => handleConnect(s)}
          />
        ) : tab === "updates" ? (
          <UpdatesView
            env={env}
            appVersion={appVersion}
            downloadPct={downloadPct}
            appDownloadPct={appDownloadPct}
            onRefreshEnv={refreshEnv}
          />
        ) : tab === "settings" ? (
          <SettingsView
            config={config}
            env={env}
            onChangeConfig={handleUpdateConfig}
            onOpenWizard={() => setShowWizard(true)}
          />
        ) : (
          <LogsView logs={logs} onClear={handleClearLogs} />
        )}
      </main>
    </div>
  );
}

export default App;
