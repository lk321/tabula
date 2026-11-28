import { ChevronsUpDown } from "lucide-react";
import { useRef, useState, type FocusEvent, type KeyboardEvent } from "react";

import { Button } from "@/components/ui/button";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import type { ColumnInfo } from "@/types/ipc";

interface ColumnComboboxProps {
  columns: readonly ColumnInfo[];
  value: string;
  onChange: (column: ColumnInfo) => void;
}

export function ColumnCombobox({ columns, value, onChange }: ColumnComboboxProps) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);

  function onBlur(event: FocusEvent<HTMLDivElement>) {
    if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key !== "Escape" || !open) return;
    event.stopPropagation();
    setOpen(false);
    trigger.current?.focus();
  }

  return (
    <div className="relative" onBlur={onBlur} onKeyDown={onKeyDown}>
      <Button
        ref={trigger}
        variant="outline"
        size="sm"
        role="combobox"
        aria-expanded={open}
        aria-label="Column"
        className="h-7 w-40 justify-between gap-1 px-2 font-mono text-xs font-normal"
        onClick={() => {
          setOpen((current) => !current);
        }}
      >
        <span className="truncate">{value === "" ? "Column" : value}</span>
        <ChevronsUpDown className="size-3 shrink-0 opacity-50" />
      </Button>
      {open && (
        <div className="bg-popover text-popover-foreground absolute top-8 left-0 z-50 w-64 rounded-md border shadow-md">
          <Command>
            <CommandInput autoFocus placeholder="Search columns..." className="h-8 text-xs" />
            <CommandList
              className="max-h-56"
              onMouseDown={(event) => {
                event.preventDefault();
              }}
            >
              <CommandEmpty className="text-muted-foreground py-3 text-center text-xs">
                No column found.
              </CommandEmpty>
              {columns.map((column) => (
                <CommandItem
                  key={column.name}
                  value={column.name}
                  className="gap-2 text-xs"
                  onSelect={() => {
                    onChange(column);
                    setOpen(false);
                    trigger.current?.focus();
                  }}
                >
                  <span className="truncate font-mono">{column.name}</span>
                  <span className="text-muted-foreground ml-auto shrink-0 text-[10px]">
                    {column.dataType}
                  </span>
                </CommandItem>
              ))}
            </CommandList>
          </Command>
        </div>
      )}
    </div>
  );
}
