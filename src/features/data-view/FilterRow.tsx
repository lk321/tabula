import { X } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { ColumnInfo } from "@/types/ipc";

import { ColumnCombobox } from "./ColumnCombobox";
import {
  arityOf,
  defaultOperator,
  OPERATOR_LABELS,
  operatorsFor,
  type FilterDraft,
} from "./rowFilter";

interface FilterRowProps {
  draft: FilterDraft;
  columns: readonly ColumnInfo[];
  onChange: (draft: FilterDraft) => void;
  onRemove: () => void;
  onSubmit: () => void;
}

const VALUE_INPUT = "h-7 min-w-0 flex-1 font-mono text-xs";

export function FilterRow({ draft, columns, onChange, onRemove, onSubmit }: FilterRowProps) {
  const column = columns.find((candidate) => candidate.name === draft.column);
  const operators = operatorsFor(column?.kind ?? "other");
  const arity = arityOf(draft.op);

  function pickColumn(next: ColumnInfo) {
    const allowed = operatorsFor(next.kind);
    const op = allowed.includes(draft.op) ? draft.op : defaultOperator(next.kind);
    onChange({ ...draft, column: next.name, op });
  }

  function onKeyDown(event: React.KeyboardEvent) {
    if (event.key === "Enter") {
      event.preventDefault();
      onSubmit();
    }
  }

  return (
    <div className="flex items-center gap-1.5">
      <ColumnCombobox columns={columns} value={draft.column} onChange={pickColumn} />
      <Select
        value={draft.op}
        onValueChange={(value) => {
          const op = operators.find((candidate) => candidate === value);
          if (op) onChange({ ...draft, op });
        }}
      >
        <SelectTrigger size="sm" aria-label="Operator" className="h-7 w-32 text-xs">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {operators.map((op) => (
            <SelectItem key={op} value={op} className="text-xs">
              {OPERATOR_LABELS[op]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      {arity !== "none" && (
        <Input
          aria-label="Value"
          className={VALUE_INPUT}
          placeholder={arity === "many" ? "a, b, c" : arity === "two" ? "from" : "value"}
          value={draft.text}
          onKeyDown={onKeyDown}
          onChange={(event) => {
            onChange({ ...draft, text: event.target.value });
          }}
        />
      )}
      {arity === "two" && (
        <>
          <span className="text-muted-foreground text-xs">and</span>
          <Input
            aria-label="Upper value"
            className={VALUE_INPUT}
            placeholder="to"
            value={draft.text2}
            onKeyDown={onKeyDown}
            onChange={(event) => {
              onChange({ ...draft, text2: event.target.value });
            }}
          />
        </>
      )}
      {arity === "none" && <div className="flex-1" />}
      <Button
        variant="ghost"
        size="icon"
        className="size-7 shrink-0"
        aria-label="Remove filter"
        onClick={onRemove}
      >
        <X className="size-3.5" />
      </Button>
    </div>
  );
}
