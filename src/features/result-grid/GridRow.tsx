import type { VirtualItem } from "@tanstack/react-virtual";

import { CellEditor, type CommitMove } from "@/features/editing/CellEditor";
import type { RowMeta } from "@/features/editing/display";
import { cn } from "@/lib/utils";
import type { CellValue, ColumnKind, ResultColumn } from "@/types/ipc";

import { formatCell, isNumericKind } from "./format";

export const GUTTER_WIDTH = 56;
export const ROW_HEIGHT = 26;

const TITLE_LIMIT = 1000;

function CellContent({
  value,
  kind,
  unset,
}: {
  value: CellValue;
  kind: ColumnKind;
  unset: boolean;
}) {
  if (unset) return <span className="text-muted-foreground/60 italic">DEFAULT</span>;
  const text = formatCell(value, kind);
  if (value === null) return <span className="text-muted-foreground/60 italic">{text}</span>;
  return <span title={text.length > TITLE_LIMIT ? text.slice(0, TITLE_LIMIT) : text}>{text}</span>;
}

export interface CellEditSession {
  col: number;
  onCommit: (value: CellValue, move: CommitMove) => void;
  onCancel: () => void;
}

const STATUS_CLASS = {
  clean: "",
  edited: "",
  new: "bg-emerald-500/10",
  deleted: "bg-red-500/10 text-muted-foreground line-through",
} as const;

interface GridRowProps {
  rowNumber: number;
  rowIndex: number;
  values: CellValue[];
  columns: ResultColumn[];
  virtualColumns: VirtualItem[];
  selectedCol: number | null;
  top: number;
  width: number;
  meta?: RowMeta;
  edit?: CellEditSession;
}

export function GridRow({
  rowNumber,
  rowIndex,
  values,
  columns,
  virtualColumns,
  selectedCol,
  top,
  width,
  meta,
  edit,
}: GridRowProps) {
  return (
    <div
      className={cn(
        "hover:bg-muted/40 absolute left-0",
        meta && STATUS_CLASS[meta.status],
        meta?.selected && "bg-ring/10",
      )}
      style={{ top, height: ROW_HEIGHT, width }}
    >
      <div
        data-gutter=""
        data-row={rowIndex}
        className={cn(
          "bg-card text-muted-foreground border-border sticky left-0 z-10 border-r border-b px-2 text-right",
          meta?.status === "new" && "text-emerald-500",
          meta?.status === "deleted" && "text-destructive",
        )}
        style={{ width: GUTTER_WIDTH, height: ROW_HEIGHT, lineHeight: `${String(ROW_HEIGHT)}px` }}
      >
        {rowNumber}
      </div>
      {virtualColumns.map((vc) => {
        const column = columns[vc.index];
        const value = values[vc.index];
        const isSelected = selectedCol === vc.index;
        return (
          <div
            key={`${String(vc.index)}:${column.name}`}
            data-cell=""
            data-row={rowIndex}
            data-col={vc.index}
            className={cn(
              "border-border/60 absolute top-0 truncate border-r border-b px-2",
              isNumericKind(column.kind) && "text-right",
              column.kind === "binary" && "text-muted-foreground",
              meta?.changed.has(vc.index) && "bg-amber-500/25",
              isSelected && "bg-ring/25 outline-ring outline outline-1 -outline-offset-1",
              edit?.col === vc.index && "overflow-visible",
            )}
            style={{
              left: vc.start,
              width: vc.size,
              height: ROW_HEIGHT,
              lineHeight: `${String(ROW_HEIGHT)}px`,
            }}
          >
            <CellContent
              value={value}
              kind={column.kind}
              unset={meta?.unset.has(vc.index) ?? false}
            />
            {edit?.col === vc.index && (
              <CellEditor
                column={column}
                value={value}
                width={vc.size}
                onCommit={edit.onCommit}
                onCancel={edit.onCancel}
              />
            )}
          </div>
        );
      })}
    </div>
  );
}
