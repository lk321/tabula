import { CheckCircle2, CircleSlash, XCircle, type LucideIcon } from "lucide-react";

import type { HistoryEntry, HistoryStatus } from "@/types/ipc";

import { firstLine, formatDuration, formatRows, relativeTime } from "./format";

const STATUS_ICONS: Record<HistoryStatus, { icon: LucideIcon; className: string; label: string }> =
  {
    ok: { icon: CheckCircle2, className: "text-emerald-500", label: "Succeeded" },
    error: { icon: XCircle, className: "text-destructive", label: "Failed" },
    cancelled: { icon: CircleSlash, className: "text-muted-foreground", label: "Cancelled" },
  };

interface HistoryEntryRowProps {
  entry: HistoryEntry;
  now: number;
  onOpen: (entry: HistoryEntry) => void;
}

export function HistoryEntryRow({ entry, now, onOpen }: HistoryEntryRowProps) {
  const { icon: Icon, className, label } = STATUS_ICONS[entry.status];
  return (
    <button
      type="button"
      title={entry.error ?? entry.sql}
      className="hover:bg-accent focus-visible:bg-accent flex w-full flex-col gap-1 border-b px-3 py-2 text-left outline-none"
      onClick={() => {
        onOpen(entry);
      }}
    >
      <span className="flex items-center gap-1.5 text-[11px]">
        <Icon aria-label={label} className={`size-3.5 shrink-0 ${className}`} />
        <span className="text-muted-foreground">{relativeTime(entry.executedAt, now)}</span>
        <span className="text-muted-foreground">{formatDuration(entry.elapsedMs)}</span>
        {entry.status === "ok" && (
          <span className="text-muted-foreground">{formatRows(entry.rows)}</span>
        )}
        {entry.database && (
          <span className="text-muted-foreground ml-auto truncate">{entry.database}</span>
        )}
      </span>
      <span className="truncate font-mono text-xs">{firstLine(entry.sql)}</span>
      {entry.status === "error" && entry.error && (
        <span className="text-destructive truncate text-[11px]">{entry.error}</span>
      )}
    </button>
  );
}
