import { Plus } from "lucide-react";
import { useEffect, useMemo, useState, type RefObject } from "react";

import { Button } from "@/components/ui/button";
import { Kbd } from "@/components/Kbd";
import { cn } from "@/lib/utils";
import type { ColumnInfo, Engine, RowQuery } from "@/types/ipc";

import { FilterRow } from "./FilterRow";
import { defaultOperator, draftsToFilters, filterToDraft, type FilterDraft } from "./rowFilter";
import { SingleLineEditor } from "./SingleLineEditor";
import { whereExtension } from "./whereCompletion";

type Mode = "builder" | "where";

interface SqlFilterPanelProps {
  columns: readonly ColumnInfo[];
  engine: Engine | undefined;
  query: RowQuery;
  error: string | null;
  panelRef: RefObject<HTMLDivElement | null>;
  onApply: (filters: RowQuery["filters"], rawWhere: string | null) => void;
  onClose: () => void;
}

function newDraft(columns: readonly ColumnInfo[]): FilterDraft {
  const first = columns.at(0);
  return {
    id: crypto.randomUUID(),
    column: first?.name ?? "",
    op: first ? defaultOperator(first.kind) : "eq",
    text: "",
    text2: "",
  };
}

function initialDrafts(query: RowQuery, columns: readonly ColumnInfo[]): FilterDraft[] {
  if (query.filters.length > 0) {
    return query.filters.map((filter) => filterToDraft(filter, crypto.randomUUID()));
  }
  return [newDraft(columns)];
}

function ModeToggle({ mode, onChange }: { mode: Mode; onChange: (mode: Mode) => void }) {
  const options: { id: Mode; label: string }[] = [
    { id: "builder", label: "Builder" },
    { id: "where", label: "WHERE" },
  ];
  return (
    <div role="group" aria-label="Filter mode" className="bg-muted flex rounded-md p-0.5">
      {options.map(({ id, label }) => (
        <button
          key={id}
          type="button"
          aria-pressed={mode === id}
          className={cn(
            "rounded-[5px] px-2 py-0.5 text-xs transition-colors",
            mode === id
              ? "bg-background text-foreground shadow-sm"
              : "text-muted-foreground hover:text-foreground",
          )}
          onClick={() => {
            onChange(id);
          }}
        >
          {label}
        </button>
      ))}
    </div>
  );
}

export function SqlFilterPanel({
  columns,
  engine,
  query,
  error,
  panelRef,
  onApply,
  onClose,
}: SqlFilterPanelProps) {
  const [mode, setMode] = useState<Mode>(query.rawWhere === null ? "builder" : "where");
  const [drafts, setDrafts] = useState<FilterDraft[]>(() => initialDrafts(query, columns));
  const [where, setWhere] = useState(query.rawWhere ?? "");
  const extensions = useMemo(() => [whereExtension(engine, columns)], [engine, columns]);

  useEffect(() => {
    panelRef.current?.querySelector<HTMLElement>("button[role=combobox], .cm-content")?.focus();
  }, [panelRef]);

  const complete = draftsToFilters(drafts, columns);
  const ignored = drafts.length - complete.length;

  function apply() {
    if (mode === "builder") onApply(complete, null);
    else onApply([], where.trim() === "" ? null : where.trim());
  }

  function reset() {
    setDrafts([newDraft(columns)]);
    setWhere("");
    onApply([], null);
  }

  function updateDraft(next: FilterDraft) {
    setDrafts((current) => current.map((draft) => (draft.id === next.id ? next : draft)));
  }

  return (
    <div
      ref={panelRef}
      className="border-border bg-muted/20 relative z-30 shrink-0 space-y-2 border-b px-2 py-2"
      onKeyDown={(event) => {
        if (event.key === "Escape" && !event.defaultPrevented) onClose();
      }}
    >
      <div className="flex items-center gap-2">
        <ModeToggle mode={mode} onChange={setMode} />
        {mode === "builder" && ignored > 0 && (
          <span className="text-muted-foreground text-xs">
            {`${String(ignored)} incomplete ${ignored === 1 ? "filter is" : "filters are"} ignored`}
          </span>
        )}
      </div>
      {mode === "builder" ? (
        <div className="space-y-1.5">
          {drafts.map((draft) => (
            <FilterRow
              key={draft.id}
              draft={draft}
              columns={columns}
              onChange={updateDraft}
              onRemove={() => {
                setDrafts((current) => current.filter((candidate) => candidate.id !== draft.id));
              }}
              onSubmit={apply}
            />
          ))}
          <Button
            variant="ghost"
            size="sm"
            className="text-muted-foreground h-7 gap-1 px-2 text-xs"
            onClick={() => {
              setDrafts((current) => [...current, newDraft(columns)]);
            }}
          >
            <Plus className="size-3.5" />
            Add filter
          </Button>
        </div>
      ) : (
        <SingleLineEditor
          label="WHERE condition"
          placeholder="status = 'active' AND created_at > '2024-01-01'"
          value={where}
          extensions={extensions}
          onChange={setWhere}
          onSubmit={apply}
        />
      )}
      {error && (
        <div role="alert" className="text-destructive font-mono text-xs whitespace-pre-wrap">
          {error}
        </div>
      )}
      <div className="flex items-center justify-end gap-2">
        <Button variant="outline" size="sm" className="h-7 gap-1.5" onClick={reset}>
          Reset
        </Button>
        <Button size="sm" className="h-7 gap-1.5" onClick={apply}>
          Apply
          <Kbd keys={["↵"]} />
        </Button>
      </div>
    </div>
  );
}
