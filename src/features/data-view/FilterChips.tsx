import { X } from "lucide-react";

import type { RowQuery } from "@/types/ipc";

import { chipLabel } from "./rowFilter";

interface FilterChipsProps {
  query: RowQuery;
  onRemoveFilter: (index: number) => void;
  onRemoveWhere: () => void;
  onOpen: () => void;
}

interface Chip {
  id: string;
  label: string;
  remove: () => void;
}

function Chip({ chip, onOpen }: { chip: Chip; onOpen: () => void }) {
  return (
    <span className="bg-muted text-foreground flex h-6 max-w-64 shrink-0 items-center gap-1 rounded-full pr-1 pl-2.5 font-mono text-[11px]">
      <button type="button" className="truncate" title={chip.label} onClick={onOpen}>
        {chip.label}
      </button>
      <button
        type="button"
        aria-label={`Remove filter ${chip.label}`}
        className="text-muted-foreground hover:text-foreground hover:bg-background/60 flex size-4 shrink-0 items-center justify-center rounded-full"
        onClick={chip.remove}
      >
        <X className="size-3" />
      </button>
    </span>
  );
}

export function FilterChips({ query, onRemoveFilter, onRemoveWhere, onOpen }: FilterChipsProps) {
  const chips: Chip[] = query.filters.map((filter, index) => ({
    id: `${String(index)}:${chipLabel(filter)}`,
    label: chipLabel(filter),
    remove: () => {
      onRemoveFilter(index);
    },
  }));
  const where = query.rawWhere?.trim() ?? "";
  if (where !== "") chips.push({ id: "where", label: `WHERE ${where}`, remove: onRemoveWhere });
  if (chips.length === 0) return null;
  return (
    <div className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto">
      {chips.map((chip) => (
        <Chip key={chip.id} chip={chip} onOpen={onOpen} />
      ))}
    </div>
  );
}
