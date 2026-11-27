import type { VirtualItem } from "@tanstack/react-virtual";

import { cn } from "@/lib/utils";
import type { CellValue, ColumnKind, ResultColumn } from "@/types/ipc";

import { formatCell, isNumericKind } from "./format";

export const GUTTER_WIDTH = 56;
export const ROW_HEIGHT = 26;

const TITLE_LIMIT = 1000;

function CellContent({ value, kind }: { value: CellValue; kind: ColumnKind }) {
  const text = formatCell(value, kind);
  if (value === null) return <span className="text-muted-foreground/60 italic">{text}</span>;
  return <span title={text.length > TITLE_LIMIT ? text.slice(0, TITLE_LIMIT) : text}>{text}</span>;
}

interface GridRowProps {
  rowNumber: number;
  rowIndex: number;
  values: CellValue[];
  columns: ResultColumn[];
  virtualColumns: VirtualItem[];
  selectedCol: number | null;
  top: number;
  width: number;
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
}: GridRowProps) {
  return (
    <div className="hover:bg-muted/40 absolute left-0" style={{ top, height: ROW_HEIGHT, width }}>
      <div
        className="bg-card text-muted-foreground border-border sticky left-0 z-10 border-r border-b px-2 text-right"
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
              isSelected && "bg-ring/25 outline-ring outline outline-1 -outline-offset-1",
            )}
            style={{
              left: vc.start,
              width: vc.size,
              height: ROW_HEIGHT,
              lineHeight: `${String(ROW_HEIGHT)}px`,
            }}
          >
            <CellContent value={value} kind={column.kind} />
          </div>
        );
      })}
    </div>
  );
}
