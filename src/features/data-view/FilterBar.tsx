import { useState, type KeyboardEvent } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import {
  EMPTY_FILTER,
  isEmptyFilter,
  validateFilterBar,
  type FilterBarField,
  type FilterBarValues,
} from "./filterSpec";

interface FilterBarProps {
  applied: FilterBarValues;
  onApply: (values: FilterBarValues) => void;
  error: string | null;
}

const INPUTS: { field: FilterBarField; label: string; placeholder: string }[] = [
  { field: "filter", label: "Filter", placeholder: "{}" },
  { field: "projection", label: "Projection", placeholder: "{ field: 1 }" },
  { field: "sort", label: "Sort", placeholder: "{ field: -1 }" },
];

export function FilterBar({ applied, onApply, error }: FilterBarProps) {
  const [draft, setDraft] = useState<FilterBarValues>(applied);
  const issue = validateFilterBar(draft);
  const message = issue?.message ?? error;

  function apply() {
    if (issue === null) onApply(draft);
  }

  function reset() {
    setDraft(EMPTY_FILTER);
    onApply(EMPTY_FILTER);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Enter") {
      event.preventDefault();
      apply();
    }
  }

  return (
    <div className="border-border shrink-0 border-b px-2 py-1.5">
      <div className="flex items-center gap-2">
        {INPUTS.map(({ field, label, placeholder }) => (
          <label key={field} className="flex min-w-0 flex-1 items-center gap-1.5 text-xs">
            <span className="text-muted-foreground shrink-0">{label}</span>
            <Input
              aria-label={label}
              className="h-7 font-mono text-xs"
              placeholder={placeholder}
              value={draft[field]}
              onKeyDown={onKeyDown}
              onChange={(event) => {
                setDraft({ ...draft, [field]: event.target.value });
              }}
            />
          </label>
        ))}
        <Button size="sm" className="h-7" disabled={issue !== null} onClick={apply}>
          Apply
        </Button>
        <Button
          variant="outline"
          size="sm"
          className="h-7"
          disabled={isEmptyFilter(draft) && isEmptyFilter(applied)}
          onClick={reset}
        >
          Reset
        </Button>
      </div>
      {message && (
        <div role="alert" className="text-destructive mt-1 font-mono text-xs whitespace-pre-wrap">
          {message}
        </div>
      )}
    </div>
  );
}
