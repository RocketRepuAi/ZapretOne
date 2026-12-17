import { useState } from "react";
import { FolderOpen, Wand2 } from "lucide-react";
import { openZapretFolder } from "../api";
import type { AppConfig, EnvironmentStatus } from "../types";

interface SettingsViewProps {
  config: AppConfig;
  env: EnvironmentStatus;
  onChangeConfig: (next: AppConfig) => Promise<void>;
  onOpenWizard: () => void;
}

export function SettingsView({
  config,
  env,
  onChangeConfig,
  onOpenWizard,
}: SettingsViewProps) {
  const [configError, setConfigError] = useState<string | null>(null);

  const patch = async (partial: Partial<AppConfig>) => {
    setConfigError(null);
    try {
      await onChangeConfig({ ...config, ...partial });
    } catch (e) {
      setConfigError(String(e));
    }
  };

  return (
    <div className="h-full flex flex-col p-6 overflow-y-auto space-y-5">
      <div>
        <h2 className="text-xl font-semibold text-white">Настройки</h2>
        <p className="text-xs text-zinc-400 mt-1">
          Параметры Cloudflare One Client, модулей Zapret и поведения программы
        </p>
      </div>

      {configError && (
        <div className="p-3 rounded-xl bg-red-950/50 border border-red-800/60 text-xs text-red-200">
          {configError}
        </div>
      )}

      {/* Cloudflare Mode */}
      <div className="p-4 rounded-2xl bg-surface-850 border border-surface-700 space-y-3">
        <div className="text-sm font-medium text-white">Cloudflare One Client</div>
        <div>
          <label className="block text-xs text-zinc-400 mb-1.5">
            Режим подключения (warp-cli mode)
          </label>
          <select
            value={config.cloudflareMode}
            onChange={(e) => patch({ cloudflareMode: e.target.value })}
            className="w-full bg-surface-900 border border-surface-700 focus:border-accent-500 rounded-xl px-3 py-2 text-sm text-zinc-100 outline-none"
          >
            <option value="warp">Трафик и DNS (UDP) — warp</option>
            <option value="warp+doh">WARP + DNS over HTTPS — warp+doh</option>
            <option value="doh">Только DNS — doh</option>
          </select>
        </div>

        <div>
          <label className="block text-xs text-zinc-400 mb-1.5">
            Протокол туннеля WARP (если провайдер блокирует UDP/WireGuard)
          </label>
          <select
            value={config.cloudflareProtocol}
            onChange={(e) => patch({ cloudflareProtocol: e.target.value })}
            className="w-full bg-surface-900 border border-surface-700 focus:border-accent-500 rounded-xl px-3 py-2 text-sm text-zinc-100 outline-none"
          >
            <option value="auto">По умолчанию (не менять)</option>
            <option value="MASQUE">MASQUE (HTTP/3 QUIC — рекомендуется при блокировках)</option>
            <option value="WireGuard">WireGuard (UDP)</option>
          </select>
        </div>

        <div>
          <label className="block text-xs text-zinc-400 mb-1.5">
            URL проверки соединения при автоподборе
          </label>
          <input
            type="text"
            value={config.testUrl}
            onChange={(e) => patch({ testUrl: e.target.value })}
            className="w-full bg-surface-900 border border-surface-700 focus:border-accent-500 rounded-xl px-3 py-2 text-sm text-zinc-100 outline-none font-mono"
          />
        </div>
      </div>

      {/* Zapret Options */}
      <div className="p-4 rounded-2xl bg-surface-850 border border-surface-700 space-y-3">
        <div className="text-sm font-medium text-white">Параметры Zapret</div>

        <ToggleRow
          label="Game Filter (порты 1024–65535)"
          description="Включает обход для игрового TCP/UDP трафика (требуется переподключение)"
          checked={config.gameFilterEnabled}
          onChange={(v) => patch({ gameFilterEnabled: v })}
        />

        <div>
          <label className="block text-xs text-zinc-400 mb-1.5">
            Режим YouTube WS (для Zapret v2.0+)
          </label>
          <select
            value={config.youtubeWsMode}
            onChange={(e) => patch({ youtubeWsMode: e.target.value })}
            className="w-full bg-surface-900 border border-surface-700 focus:border-accent-500 rounded-xl px-3 py-2 text-sm text-zinc-100 outline-none"
          >
            <option value="ws-disorder">ws-disorder (рекомендуется)</option>
            <option value="ws-fake">ws-fake</option>
            <option value="ws-disorder2">ws-disorder2</option>
            <option value="disabled">Отключено</option>
          </select>
        </div>
      </div>

      {/* Fast Reconnect / Warm Standby */}
      <div className="p-4 rounded-2xl bg-surface-850 border border-surface-700 space-y-3">
        <div className="text-sm font-medium text-white">Подключение и стабильность</div>

        <ToggleRow
          label="Быстрое переподключение (тёплый резерв)"
          description="Удерживает Zapret в памяти после отключения Cloudflare, чтобы повторное подключение происходило почти мгновенно и без сбоев драйвера"
          checked={config.fastReconnectEnabled}
          onChange={(v) => patch({ fastReconnectEnabled: v })}
        />

        {config.fastReconnectEnabled && (
          <div>
            <label className="block text-xs text-zinc-400 mb-1.5">
              Время удержания тёплого резерва после отключения
            </label>
            <select
              value={config.warmStandbySecs}
              onChange={(e) => patch({ warmStandbySecs: Number(e.target.value) })}
              className="w-full bg-surface-900 border border-surface-700 focus:border-accent-500 rounded-xl px-3 py-2 text-sm text-zinc-100 outline-none"
            >
              <option value={30}>30 секунд</option>
              <option value={60}>60 секунд (рекомендуется)</option>
              <option value={120}>2 минуты</option>
              <option value={300}>5 минут</option>
            </select>
          </div>
        )}
      </div>

      {/* App Behavior */}
      <div className="p-4 rounded-2xl bg-surface-850 border border-surface-700 space-y-3">
        <div className="text-sm font-medium text-white">Приложение и автозапуск</div>

        <ToggleRow
          label="Запускать вместе с Windows"
          description="Добавляет задачу с правами администратора в Планировщик задач (запуск без окна UAC)"
          checked={config.autoStart}
          onChange={(v) => patch({ autoStart: v })}
        />

        {config.autoStart && (
          <ToggleRow
            label="Запускать свёрнутым в трей"
            description="При автозапуске системы окно не появляется на экране — программа сразу работает в трее"
            checked={config.startMinimized}
            onChange={(v) => patch({ startMinimized: v })}
          />
        )}

        <ToggleRow
          label="Сворачивать в системный трей при закрытии"
          description="Программа продолжит работу в фоне в трее Windows"
          checked={config.minimizeToTray}
          onChange={(v) => patch({ minimizeToTray: v })}
        />

        <ToggleRow
          label="Автоподключение при запуске программы"
          description="Сразу запускает последнюю рабочую стратегию и Cloudflare"
          checked={config.autoConnect}
          onChange={(v) => patch({ autoConnect: v })}
        />

        <ToggleRow
          label="Проверять обновления Zapret автоматически"
          description="Уведомлять о новых релизах flowseal/zapret-discord-youtube"
          checked={config.autoCheckUpdates}
          onChange={(v) => patch({ autoCheckUpdates: v })}
        />
      </div>

      {/* Utility Buttons */}
      <div className="flex items-center gap-3 pt-1">
        <button
          onClick={() => openZapretFolder()}
          className="px-4 py-2 rounded-xl text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer flex items-center gap-2"
        >
          <FolderOpen className="w-4 h-4 text-accent-400" />
          Открыть папку Zapret
        </button>

        <button
          onClick={onOpenWizard}
          className="px-4 py-2 rounded-xl text-xs font-medium bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer flex items-center gap-2"
        >
          <Wand2 className="w-4 h-4 text-accent-400" />
          Мастер первичной настройки
        </button>
      </div>

      <div className="text-[11px] text-zinc-500 font-mono truncate">
        Путь Zapret: {env.zapretPath}
      </div>
    </div>
  );
}

interface ToggleRowProps {
  label: string;
  description: string;
  checked: boolean;
  onChange: (value: boolean) => void;
}

function ToggleRow({ label, description, checked, onChange }: ToggleRowProps) {
  return (
    <div className="flex items-center justify-between gap-4">
      <div>
        <div className="text-sm text-zinc-100">{label}</div>
        <div className="text-xs text-zinc-400">{description}</div>
      </div>
      <button
        type="button"
        onClick={() => onChange(!checked)}
        className={`w-10 h-6 rounded-full transition-colors p-0.5 cursor-pointer shrink-0 ${
          checked ? "bg-accent-500" : "bg-surface-700"
        }`}
      >
        <div
          className={`w-5 h-5 rounded-full bg-white transition-transform ${
            checked ? "translate-x-4" : "translate-x-0"
          }`}
        />
      </button>
    </div>
  );
}
