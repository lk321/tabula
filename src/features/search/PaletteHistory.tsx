import { CheckCircle2, CircleSlash, XCircle, type LucideIcon } from "lucide-react";

import { HighlightedText } from "@/components/HighlightedText";
import { CommandGroup, CommandItem, CommandSeparator } from "@/components/ui/command";
import { firstLine } from "@/features/history/format";
import type { HistoryEntry, HistoryStatus } from "@/types/ipc";

const STATUS_ICONS: Record<HistoryStatus, { icon: LucideIcon; className: string }> = {
  ok: { icon: CheckCircle2, className: "text-emerald-500" },
  error: { icon: XCircle, className: "text-destructive" },
  cancelled: { icon: CircleSlash, className: "text-muted-foreground" },
};

export interface PaletteHistoryItem {
  entry: HistoryEntry;
  connectionName: string;
}

interface PaletteHistoryProps {
  items: PaletteHistoryItem[];
  normalizedTerm: string;
  onOpen: (entry: HistoryEntry) => void;
}

export function PaletteHistory({ items, normalizedTerm, onOpen }: PaletteHistoryProps) {
  if (items.length === 0) return null;
  return (
    <>
      <CommandSeparator />
      <CommandGroup heading="History">
        {items.map(({ entry, connectionName }) => {
          const { icon: Icon, className } = STATUS_ICONS[entry.status];
          const id = `history:${entry.id}`;
          return (
            <CommandItem
              key={id}
              value={id}
              onSelect={() => {
                onOpen(entry);
              }}
            >
              <Icon className={`size-3.5 shrink-0 ${className}`} />
              <span className="truncate font-mono text-xs">
                <HighlightedText text={firstLine(entry.sql)} normalizedTerm={normalizedTerm} />
              </span>
              <span className="text-muted-foreground ml-auto truncate text-[11px]">
                {connectionName}
              </span>
            </CommandItem>
          );
        })}
      </CommandGroup>
    </>
  );
}
