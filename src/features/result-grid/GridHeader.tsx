import type { VirtualItem } from "@tanstack/react-virtual";

import type { ResultColumn } from "@/types/ipc";

import { GUTTER_WIDTH } from "./GridRow";

export const HEADER_HEIGHT = 30;

interface ResizableHeader {
  getResizeHandler: () => (event: unknown) => void;
}

interface GridHeaderProps {
  columns: ResultColumn[];
  virtualColumns: VirtualItem[];
  headers: ResizableHeader[];
  width: number;
}

export function GridHeader({ columns, virtualColumns, headers, width }: GridHeaderProps) {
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
            className="border-border absolute top-0 flex items-center gap-1.5 truncate border-r px-2"
            style={{ left: vc.start, width: vc.size, height: HEADER_HEIGHT }}
          >
            <span className="truncate font-semibold">{column.name}</span>
            <span className="text-muted-foreground/70 truncate text-[10px]">{column.dataType}</span>
            <div
              role="separator"
              aria-orientation="vertical"
              className="hover:bg-ring absolute top-0 right-0 h-full w-1 cursor-col-resize"
              onMouseDown={handler}
              onTouchStart={handler}
            />
          </div>
        );
      })}
    </div>
  );
}
