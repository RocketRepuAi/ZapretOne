import { Copy, Trash2 } from "lucide-react";
import { useState } from "react";
import type { LogEntry } from "../types";

interface LogsViewProps {
  logs: LogEntry[];
  onClear: () => void;
}

export function LogsView({ logs, onClear }: LogsViewProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    const text = logs
      .map((l) => `[${l.timestamp}] [${l.level.toUpperCase()}] ${l.message}`)
      .join("\n");
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const levelColor = (level: string) => {
    switch (level) {
      case "success":
        return "text-accent-300";
      case "warn":
        return "text-amber-300";
      case "error":
        return "text-red-400";
      default:
        return "text-zinc-300";
    }
  };

  return (
    <div className="h-full flex flex-col p-6 overflow-hidden">
      <div className="flex items-center justify-between mb-4">
        <div>
          <h2 className="text-xl font-semibold text-white">Журнал событий</h2>
          <p className="text-xs text-zinc-400 mt-1">
            Подробная история запуска Zapret, Cloudflare One и автоподбора стратегий
          </p>
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={handleCopy}
            disabled={logs.length === 0}
            className="px-3 py-1.5 rounded-lg text-xs bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-40 flex items-center gap-1.5"
          >
            <Copy className="w-3.5 h-3.5" />
            {copied ? "Скопировано" : "Копировать"}
          </button>
          <button
            onClick={onClear}
            disabled={logs.length === 0}
            className="px-3 py-1.5 rounded-lg text-xs bg-surface-800 hover:bg-surface-700 border border-surface-700 text-zinc-200 transition cursor-pointer disabled:opacity-40 flex items-center gap-1.5"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Очистить
          </button>
        </div>
      </div>

      <div className="flex-1 bg-surface-950 border border-surface-700 rounded-xl p-4 overflow-y-auto font-mono text-xs space-y-1.5 select-text">
        {logs.length === 0 ? (
          <div className="text-zinc-500">Журнал пока пуст.</div>
        ) : (
          logs.map((entry, idx) => (
            <div key={idx} className="leading-relaxed">
              <span className="text-zinc-500 mr-2">[{entry.timestamp}]</span>
              <span className={levelColor(entry.level)}>{entry.message}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
