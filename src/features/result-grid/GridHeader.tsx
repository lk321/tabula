import type { VirtualItem } from "@tanstack/react-virtual";

import { ArrowDown, ArrowUp } from "lucide-react";

import { cn } from "@/lib/utils";
import type { ResultColumn, SortKey } from "@/types/ipc";

import { GUTTER_WIDTH } from "./GridRow";

export const HEADER_HEIGHT = 30;

interface ResizableHeader {
  getResizeHandler: () => (event: unknown) => void;
}

export interface SortState {
  keys: SortKey[];
  onSort: (column: string, additive: boolean) => void;
}

interface GridHeaderProps {
  columns: ResultColumn[];
  virtualColumns: VirtualItem[];
  headers: ResizableHeader[];
  width: number;
  sort?: SortState;
}

function SortIndicator({ keys, column }: { keys: SortKey[]; column: string }) {
  const position = keys.findIndex((key) => key.column === column);
  if (position < 0) return null;
  const Icon = keys[position].descending ? ArrowDown : ArrowUp;
  return (
    <span className="text-foreground ml-auto flex shrink-0 items-center gap-0.5">
      <Icon className="size-3" />
      {keys.length > 1 && <span className="text-[10px] tabular-nums">{position + 1}</span>}
    </span>
  );
}

function ariaSort(keys: SortKey[], column: string): "ascending" | "descending" | "none" {
  const key = keys.find((candidate) => candidate.column === column);
  if (!key) return "none";
  return key.descending ? "descending" : "ascending";
}

export function GridHeader({ columns, virtualColumns, headers, width, sort }: GridHeaderProps) {
  return (
    <div
      className="bg-card border-border sticky top-0 z-20 border-b"
      style={{ height: HEADER_HEIGHT, width }}
    >
      <div
        className="bg-card border-border sticky left-0 z-10 border-r"
        style={{ width: GUTTER_WIDTH, height: HEADER_HEIGHT }}
      />
      {virtualColumns.map((vc) => {
        const column = columns[vc.index];
        const header = headers[vc.index];
        const handler = header.getResizeHandler();
        return (
          <div
            key={`${String(vc.index)}:${column.name}`}
            role="columnheader"
            aria-sort={sort ? ariaSort(sort.keys, column.name) : undefined}
            className={cn(
              "border-border absolute top-0 flex items-center gap-1.5 truncate border-r px-2",
              sort && "hover:bg-muted/50 cursor-pointer select-none",
            )}
            style={{ left: vc.start, width: vc.size, height: HEADER_HEIGHT }}
            onClick={(event) => {
              sort?.onSort(column.name, event.shiftKey);
            }}
          >
            <span className="truncate font-semibold">{column.name}</span>
            <span className="text-muted-foreground/70 truncate text-[10px]">{column.dataType}</span>
            {sort && <SortIndicator keys={sort.keys} column={column.name} />}
            <div
              role="separator"
              aria-orientation="vertical"
              className="hover:bg-ring absolute top-0 right-0 h-full w-1 cursor-col-resize"
              onClick={(event) => {
                event.stopPropagation();
              }}
              onMouseDown={handler}
              onTouchStart={handler}
            />
          </div>
        );
      })}
    </div>
  );
}
