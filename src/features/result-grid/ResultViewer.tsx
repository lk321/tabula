import { Braces, Table2 } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import type { ResultSet } from "@/types/ipc";

import { JsonView } from "./json/JsonView";
import type { SortState } from "./GridHeader";
import { ResultGrid } from "./ResultGrid";

type ViewMode = "grid" | "json";

interface ResultViewerProps {
  result: ResultSet;
  rowOffset?: number;
  sort?: SortState;
}

export function ResultViewer({ result, rowOffset = 0, sort }: ResultViewerProps) {
  const [mode, setMode] = useState<ViewMode>("grid");
  const documents = result.documents;
  if (documents === undefined) {
    return <ResultGrid result={result} rowOffset={rowOffset} sort={sort} />;
  }
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex h-7 shrink-0 items-center gap-1 border-b px-2">
        <Button
          variant={mode === "grid" ? "secondary" : "ghost"}
          size="sm"
          className="h-6 gap-1 px-2 text-xs"
          aria-pressed={mode === "grid"}
          onClick={() => {
            setMode("grid");
          }}
        >
          <Table2 className="size-3.5" />
          Grid
        </Button>
        <Button
          variant={mode === "json" ? "secondary" : "ghost"}
          size="sm"
          className="h-6 gap-1 px-2 text-xs"
          aria-pressed={mode === "json"}
          onClick={() => {
            setMode("json");
          }}
        >
          <Braces className="size-3.5" />
          JSON
        </Button>
      </div>
      <div className="min-h-0 flex-1">
        {mode === "grid" ? (
          <ResultGrid result={result} rowOffset={rowOffset} />
        ) : (
          <JsonView documents={documents} />
        )}
      </div>
    </div>
  );
}
