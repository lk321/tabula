import { useTable } from "@tanstack/react-table";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useMemo, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import type { CommitMove } from "@/features/editing/CellEditor";
import type { GridEditing, RowClickMode } from "@/features/editing/gridEditing";
import { toggleBool } from "@/features/editing/parseInput";
import type { CellValue, ResultSet } from "@/types/ipc";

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
  editing?: GridEditing;
  onEditRow?: (row: number) => void;
}

function clickMode(event: MouseEvent): RowClickMode {
  if (event.shiftKey) return "range";
  return event.metaKey || event.ctrlKey ? "toggle" : "single";
}

export function ResultGrid({ result, rowOffset = 0, sort, editing, onEditRow }: ResultGridProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const columnDefs = useMemo(() => buildColumns(result.columns), [result.columns]);
  const table = useTable({
    features: gridFeatures,
    columns: columnDefs,
    data: result.rows,
    columnResizeMode: "onChange",
  });
  const rowIds = editing?.meta.map((meta) => meta.id);
  const { selected, select, move } = useCellSelection(result, rowIds);
  const [editingCell, setEditingCell] = useState<CellPosition | null>(null);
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

  function startEdit(position: CellPosition) {
    const meta = editing?.meta[position.row];
    if (!editing?.editable[position.col] || !meta || meta.status === "deleted") return;
    const column = result.columns[position.col];
    const value = result.rows[position.row][position.col];
    if (column.kind === "bool") editing.onEdit(position.row, position.col, toggleBool(value));
    else setEditingCell(position);
  }

  function finishEdit(position: CellPosition, value: CellValue, direction: CommitMove) {
    editing?.onEdit(position.row, position.col, value);
    setEditingCell(null);
    scrollRef.current?.focus();
    if (direction === "stay") return;
    const next = move(direction === "down" ? 1 : 0, direction === "right" ? 1 : 0);
    if (next) editing?.onRowClick(next.row, "single");
  }

  function onMouseDown(event: MouseEvent) {
    const position = cellAt(event.target);
    if (position) {
      select(position);
      editing?.onRowClick(position.row, "single");
      return;
    }
    if (!(event.target instanceof Element)) return;
    const gutter = event.target.closest<HTMLElement>("[data-gutter]");
    if (gutter && editing) editing.onRowClick(Number(gutter.dataset.row), clickMode(event));
  }

  function onDoubleClick(event: MouseEvent) {
    const position = cellAt(event.target);
    if (position) startEdit(position);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (editing && !event.metaKey && !event.ctrlKey) {
      if ((event.key === "Enter" || event.key === "F2") && selected) {
        event.preventDefault();
        startEdit(selected);
        return;
      }
      if (event.key === "Delete") {
        event.preventDefault();
        editing.onDeleteRows();
        return;
      }
    }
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
    editing?.onRowClick(next.row, "single");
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
          onDoubleClick={onDoubleClick}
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
                  key={editing?.meta[vr.index]?.id ?? rowOffset + vr.index}
                  rowIndex={vr.index}
                  rowNumber={rowOffset + vr.index + 1}
                  values={values}
                  columns={result.columns}
                  virtualColumns={virtualColumns}
                  selectedCol={selected?.row === vr.index ? selected.col : null}
                  top={vr.start}
                  width={totalWidth}
                  meta={editing?.meta[vr.index]}
                  edit={
                    editingCell?.row === vr.index
                      ? {
                          col: editingCell.col,
                          onCommit: (value, direction) => {
                            finishEdit(editingCell, value, direction);
                          },
                          onCancel: () => {
                            setEditingCell(null);
                            scrollRef.current?.focus();
                          },
                        }
                      : undefined
                  }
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
        {onEditRow && (
          <ContextMenuItem
            disabled={!selected}
            onSelect={() => {
              if (selected) onEditRow(selected.row);
            }}
          >
            Edit document
          </ContextMenuItem>
        )}
      </ContextMenuContent>
    </ContextMenu>
  );
}
