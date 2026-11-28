import { useRef, useState, type KeyboardEvent } from "react";

import { cn } from "@/lib/utils";
import type { CellValue, ResultColumn } from "@/types/ipc";

import { isMultiline, parseInput } from "./parseInput";

export type CommitMove = "stay" | "down" | "right";

interface CellEditorProps {
  column: ResultColumn;
  value: CellValue;
  width: number;
  onCommit: (value: CellValue, move: CommitMove) => void;
  onCancel: () => void;
}

function initialText(value: CellValue): string {
  return value === null ? "" : String(value);
}

export function CellEditor({ column, value, width, onCommit, onCancel }: CellEditorProps) {
  const [text, setText] = useState(initialText(value));
  const [error, setError] = useState<string | null>(null);
  const finished = useRef(false);
  const multiline = isMultiline(column.kind, value);

  function finish(next: CellValue, move: CommitMove) {
    finished.current = true;
    onCommit(next, move);
  }

  function cancel() {
    finished.current = true;
    onCancel();
  }

  function commit(move: CommitMove) {
    const parsed = parseInput(text, column.kind);
    if (parsed.ok) finish(parsed.value, move);
    else setError(parsed.error);
  }

  function onBlur() {
    if (finished.current) return;
    const parsed = parseInput(text, column.kind);
    if (parsed.ok) finish(parsed.value, "stay");
    else cancel();
  }

  function onKeyDown(event: KeyboardEvent) {
    event.stopPropagation();
    if (event.key === "Escape") {
      event.preventDefault();
      cancel();
    } else if (event.key === "Enter" && !(multiline && event.shiftKey)) {
      event.preventDefault();
      commit("down");
    } else if (event.key === "Tab") {
      event.preventDefault();
      commit("right");
    } else if (event.key === "Backspace" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      finish(null, "stay");
    }
  }

  const fieldClass = cn(
    "bg-popover text-popover-foreground outline-ring w-full px-2 font-mono text-xs outline outline-1",
    error && "outline-destructive",
  );

  function onChange(next: string) {
    setText(next);
    setError(null);
  }

  return (
    <div
      className="absolute inset-0 z-20"
      onMouseDown={(event) => {
        event.stopPropagation();
      }}
    >
      {multiline ? (
        <div
          className="bg-popover border-border absolute top-0 left-0 z-30 flex flex-col gap-1 rounded-md border p-1 shadow-lg"
          style={{ width: Math.max(width, 320) }}
        >
          <textarea
            autoFocus
            rows={5}
            value={text}
            aria-label={`Edit ${column.name}`}
            aria-invalid={error !== null}
            className={cn(fieldClass, "resize-y py-1")}
            onChange={(event) => {
              onChange(event.target.value);
            }}
            onKeyDown={onKeyDown}
            onBlur={onBlur}
            onFocus={(event) => {
              event.target.select();
            }}
          />
          <EditorHint
            error={error}
            onNull={() => {
              finish(null, "stay");
            }}
          />
        </div>
      ) : (
        <>
          <input
            autoFocus
            value={text}
            aria-label={`Edit ${column.name}`}
            aria-invalid={error !== null}
            className={cn(fieldClass, "h-full pr-12")}
            onChange={(event) => {
              onChange(event.target.value);
            }}
            onKeyDown={onKeyDown}
            onBlur={onBlur}
            onFocus={(event) => {
              event.target.select();
            }}
          />
          <button
            type="button"
            tabIndex={-1}
            className="text-muted-foreground hover:text-foreground absolute top-1/2 right-1 -translate-y-1/2 rounded px-1 text-[10px] font-semibold"
            title="Set to NULL (Ctrl/Cmd+Backspace)"
            onMouseDown={(event) => {
              event.preventDefault();
              finish(null, "stay");
            }}
          >
            NULL
          </button>
          {error && (
            <span className="bg-destructive text-destructive-foreground absolute top-full left-0 z-30 mt-0.5 rounded px-1.5 py-0.5 text-[11px]">
              {error}
            </span>
          )}
        </>
      )}
    </div>
  );
}

function EditorHint(props: { error: string | null; onNull: () => void }) {
  return (
    <div className="text-muted-foreground flex items-center justify-between px-1 text-[11px]">
      <span className={props.error ? "text-destructive" : undefined}>
        {props.error ?? "Enter saves · Shift+Enter newline · Esc cancels"}
      </span>
      <button
        type="button"
        tabIndex={-1}
        className="hover:text-foreground font-semibold"
        onMouseDown={(event) => {
          event.preventDefault();
          props.onNull();
        }}
      >
        NULL
      </button>
    </div>
  );
}
