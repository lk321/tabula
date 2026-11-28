import { Braces, Table2 } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import type { GridEditing } from "@/features/editing/gridEditing";
import { documentKeyOf } from "@/features/editing/pending";
import type { ResultSet } from "@/types/ipc";

import { JsonView, type DocumentEditing } from "./json/JsonView";
import type { SortState } from "./GridHeader";
import { ResultGrid } from "./ResultGrid";

type ViewMode = "grid" | "json";

interface ResultViewerProps {
  result: ResultSet;
  rowOffset?: number;
  sort?: SortState;
  editing?: GridEditing;
  documentEditing?: DocumentEditing;
}

export function ResultViewer({
  result,
  rowOffset = 0,
  sort,
  editing,
  documentEditing,
}: ResultViewerProps) {
  const [mode, setMode] = useState<ViewMode>("grid");
  const [startEditingId, setStartEditingId] = useState<string | null>(null);
  const shownMode = documentEditing?.documents.some((doc) => doc.status !== "clean")
    ? "json"
    : mode;
  const documents = result.documents;
  if (documents === undefined) {
    return <ResultGrid result={result} rowOffset={rowOffset} sort={sort} editing={editing} />;
  }
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex h-7 shrink-0 items-center gap-1 border-b px-2">
        <Button
          variant={shownMode === "grid" ? "secondary" : "ghost"}
          size="sm"
          className="h-6 gap-1 px-2 text-xs"
          aria-pressed={shownMode === "grid"}
          onClick={() => {
            setMode("grid");
          }}
        >
          <Table2 className="size-3.5" />
          Grid
        </Button>
        <Button
          variant={shownMode === "json" ? "secondary" : "ghost"}
          size="sm"
          className="h-6 gap-1 px-2 text-xs"
          aria-pressed={shownMode === "json"}
          onClick={() => {
            setMode("json");
          }}
        >
          <Braces className="size-3.5" />
          JSON
        </Button>
      </div>
      <div className="min-h-0 flex-1">
        {shownMode === "grid" ? (
          <ResultGrid
            result={result}
            rowOffset={rowOffset}
            onEditRow={
              documentEditing
                ? (row) => {
                    setStartEditingId(documentKeyOf(documents[row]));
                    setMode("json");
                  }
                : undefined
            }
          />
        ) : (
          <JsonView
            documents={documents}
            editing={documentEditing}
            startEditingId={startEditingId}
          />
        )}
      </div>
    </div>
  );
}
