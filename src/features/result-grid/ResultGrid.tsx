import { useTable } from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, type KeyboardEvent, type MouseEvent } from "react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import type { ResultSet } from "@/types/ipc";

import { buildColumns, gridFeatures } from "./columns";
import { GridHeader, type SortState } from "./GridHeader";
import { GridRow, GUTTER_WIDTH, ROW_HEIGHT } from "./GridRow";
import { useCellSelection, type CellPosition } from "./useCellSelection";
import { useCopy } from "./useCopy";

function cellAt(target: EventTarget): CellPosition | null {
  if (!(target instanceof Element)) return null;
  const element = target.closest<HTMLElement>("[data-cell]");
  if (!element) return null;
  return { row: Number(element.dataset.row), col: Number(element.dataset.col) };
}

interface ResultGridProps {
  result: ResultSet;
  rowOffset?: number;
  sort?: SortState;
}

export function ResultGrid({ result, rowOffset = 0, sort }: ResultGridProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const columnDefs = useMemo(() => buildColumns(result.columns), [result.columns]);
  const table = useTable({
    features: gridFeatures,
    columns: columnDefs,
    data: result.rows,
    columnResizeMode: "onChange",
  });
  const { selected, select, move } = useCellSelection(result);
  const { copyCell, copyRow, copyColumnName } = useCopy(result);

  const headers = table.getHeaderGroups()[0]?.headers ?? [];

  // eslint-disable-next-line react-hooks/incompatible-library
  const rowVirtualizer = useVirtualizer({
    count: result.rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 12,
  });
  const columnVirtualizer = useVirtualizer({
    horizontal: true,
    count: result.columns.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (index) => headers[index]?.getSize() ?? 0,
    getItemKey: (index) => `${String(index)}:${String(headers[index]?.getSize() ?? 0)}`,
    paddingStart: GUTTER_WIDTH,
    overscan: 3,
  });

  const totalWidth = columnVirtualizer.getTotalSize();
  const virtualColumns = columnVirtualizer.getVirtualItems();

  function onMouseDown(event: MouseEvent) {
    const position = cellAt(event.target);
    if (position) select(position);
  }

  function onKeyDown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "c") {
      if (selected) {
        event.preventDefault();
        copyCell(selected.row, selected.col);
      }
      return;
    }
    const delta: Partial<Record<string, [number, number]>> = {
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
    };
    const step = delta[event.key];
    if (!step) return;
    event.preventDefault();
    const next = move(step[0], step[1]);
    if (!next) return;
    rowVirtualizer.scrollToIndex(next.row);
    columnVirtualizer.scrollToIndex(next.col);
  }

  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={scrollRef}
          tabIndex={0}
          role="grid"
          className="bg-background h-full w-full overflow-auto font-mono text-xs outline-none"
          onMouseDown={onMouseDown}
          onKeyDown={onKeyDown}
        >
          <GridHeader
            columns={result.columns}
            virtualColumns={virtualColumns}
            headers={headers}
            width={totalWidth}
            sort={sort}
          />
          <div
            className="relative"
            style={{ height: rowVirtualizer.getTotalSize(), width: totalWidth }}
          >
            {rowVirtualizer.getVirtualItems().map((vr) => {
              const values = result.rows[vr.index];
              return (
                <GridRow
                  key={rowOffset + vr.index}
                  rowIndex={vr.index}
                  rowNumber={rowOffset + vr.index + 1}
                  values={values}
                  columns={result.columns}
                  virtualColumns={virtualColumns}
                  selectedCol={selected?.row === vr.index ? selected.col : null}
                  top={vr.start}
                  width={totalWidth}
                />
              );
            })}
          </div>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent>
        <ContextMenuItem
          disabled={!selected}
          onSelect={() => {
            if (selected) copyCell(selected.row, selected.col);
          }}
        >
          Copy value
        </ContextMenuItem>
        <ContextMenuItem
          disabled={!selected}
          onSelect={() => {
            if (selected) copyRow(selected.row);
          }}
        >
          Copy row
        </ContextMenuItem>
        <ContextMenuItem
          disabled={!selected}
          onSelect={() => {
            if (selected) copyColumnName(selected.col);
          }}
        >
          Copy column name
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}
