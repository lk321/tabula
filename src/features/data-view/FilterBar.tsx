import { useState } from "react";

import { Button } from "@/components/ui/button";
import type { BarKind } from "@/features/sql-editor/mongo-completion/barContext";
import type { ObjectRef } from "@/types/ipc";

import {
  EMPTY_FILTER,
  isEmptyFilter,
  validateFilterBar,
  type FilterBarField,
  type FilterBarValues,
} from "./filterSpec";
import { SingleLineEditor } from "./SingleLineEditor";
import { useBarExtensions } from "./useBarExtensions";

interface FilterBarProps {
  connectionId: string;
  object: ObjectRef;
  applied: FilterBarValues;
  onApply: (values: FilterBarValues) => void;
  error: string | null;
}

const INPUTS: { field: FilterBarField; label: string; placeholder: string }[] = [
  { field: "filter", label: "Filter", placeholder: "{}" },
  { field: "projection", label: "Projection", placeholder: "{ field: 1 }" },
  { field: "sort", label: "Sort", placeholder: "{ field: -1 }" },
];

interface BarFieldProps {
  field: FilterBarField;
  label: string;
  placeholder: string;
  value: string;
  connectionId: string;
  object: ObjectRef;
  onChange: (value: string) => void;
  onSubmit: () => void;
}

function BarField({
  field,
  label,
  placeholder,
  value,
  connectionId,
  object,
  onChange,
  onSubmit,
}: BarFieldProps) {
  const kind: BarKind = field;
  const extensions = useBarExtensions(kind, connectionId, object);
  return (
    <div className="flex min-w-0 flex-1 items-center gap-1.5 text-xs">
      <span className="text-muted-foreground shrink-0">{label}</span>
      <SingleLineEditor
        className="min-w-0 flex-1"
        label={label}
        placeholder={placeholder}
        value={value}
        extensions={extensions}
        onChange={onChange}
        onSubmit={onSubmit}
      />
    </div>
  );
}

export function FilterBar({ connectionId, object, applied, onApply, error }: FilterBarProps) {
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

  return (
    <div className="border-border shrink-0 border-b px-2 py-1.5">
      <div className="flex items-center gap-2">
        {INPUTS.map(({ field, label, placeholder }) => (
          <BarField
            key={field}
            field={field}
            label={label}
            placeholder={placeholder}
            value={draft[field]}
            connectionId={connectionId}
            object={object}
            onChange={(value) => {
              setDraft((current) => ({ ...current, [field]: value }));
            }}
            onSubmit={apply}
          />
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
