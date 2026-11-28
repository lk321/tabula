import { ChevronLeft, ChevronRight } from "lucide-react";

import { Button } from "@/components/ui/button";

interface PagingControlsProps {
  offset: number;
  rowCount: number;
  pageSize: number;
  hasMore: boolean;
  onPage: (offset: number) => void;
}

export function PagingControls({
  offset,
  rowCount,
  pageSize,
  hasMore,
  onPage,
}: PagingControlsProps) {
  return (
    <div className="ml-auto flex shrink-0 items-center gap-2">
      {rowCount > 0 && (
        <span className="text-muted-foreground">
          {`Rows ${String(offset + 1)}–${String(offset + rowCount)}`}
        </span>
      )}
      <span className="text-muted-foreground">{`Page ${String(Math.floor(offset / pageSize) + 1)}`}</span>
      <Button
        variant="outline"
        size="sm"
        className="h-7 gap-1"
        disabled={offset === 0}
        onClick={() => {
          onPage(Math.max(0, offset - pageSize));
        }}
      >
        <ChevronLeft className="size-3.5" />
        Prev
      </Button>
      <Button
        variant="outline"
        size="sm"
        className="h-7 gap-1"
        disabled={!hasMore}
        onClick={() => {
          onPage(offset + pageSize);
        }}
      >
        Next
        <ChevronRight className="size-3.5" />
      </Button>
    </div>
  );
}
