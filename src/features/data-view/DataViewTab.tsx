import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Loader2, RefreshCw } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { ExportMenu } from "@/features/export/ExportMenu";
import { ResultViewer } from "@/features/result-grid/ResultViewer";
import { objectLabel, type DataViewTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import { useCapabilities } from "@/lib/queries";

import { FilterBar } from "./FilterBar";
import { buildSpec, EMPTY_FILTER, type FilterBarValues } from "./filterSpec";

const PAGE_SIZE = 500;

export function DataViewTab({ tab }: { tab: DataViewTabState }) {
  const [offset, setOffset] = useState(0);
  const [applied, setApplied] = useState<FilterBarValues>(EMPTY_FILTER);
  const capabilities = useCapabilities(tab.connectionId);
  const filterBar = capabilities.data?.filterBar ?? false;
  const page = { offset, limit: PAGE_SIZE };
  const spec = buildSpec(applied);
  const { data, error, isPending, isFetching, refetch } = useQuery({
    queryKey: filterBar
      ? queryKeys.documents(tab.connectionId, tab.object, spec, page)
      : queryKeys.rows(tab.connectionId, tab.object, page),
    queryFn: () =>
      filterBar
        ? ipc.fetchDocuments(tab.connectionId, tab.object, spec, page)
        : ipc.fetchRows(tab.connectionId, tab.object, page),
    placeholderData: keepPreviousData,
    enabled: !capabilities.isPending,
  });

  function applyFilter(values: FilterBarValues) {
    setOffset(0);
    setApplied(values);
  }

  const rowCount = data?.rows.length ?? 0;
  const pageNumber = Math.floor(offset / PAGE_SIZE) + 1;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex h-9 shrink-0 items-center gap-2 border-b px-2 text-xs">
        <span className="font-mono font-semibold">{objectLabel(tab.object)}</span>
        <Button
          variant="ghost"
          size="sm"
          className="h-7 gap-1.5"
          disabled={isFetching}
          onClick={() => void refetch()}
        >
          {isFetching ? (
            <Loader2 className="size-3.5 animate-spin" />
          ) : (
            <RefreshCw className="size-3.5" />
          )}
          Refresh
        </Button>
        <ExportMenu
          result={data ?? null}
          connectionId={tab.connectionId}
          defaultTable={objectLabel(tab.object)}
          fileBase={tab.object.name}
        />
        <div className="ml-auto flex items-center gap-2">
          {data && rowCount > 0 && (
            <span className="text-muted-foreground">
              {`Rows ${String(offset + 1)}–${String(offset + rowCount)}`}
            </span>
          )}
          <span className="text-muted-foreground">{`Page ${String(pageNumber)}`}</span>
          <Button
            variant="outline"
            size="sm"
            className="h-7 gap-1"
            disabled={offset === 0}
            onClick={() => {
              setOffset(Math.max(0, offset - PAGE_SIZE));
            }}
          >
            <ChevronLeft className="size-3.5" />
            Prev
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="h-7 gap-1"
            disabled={!data?.hasMore}
            onClick={() => {
              setOffset(offset + PAGE_SIZE);
            }}
          >
            Next
            <ChevronRight className="size-3.5" />
          </Button>
        </div>
      </div>
      {filterBar && (
        <FilterBar
          applied={applied}
          onApply={applyFilter}
          error={error ? errorMessage(error) : null}
        />
      )}
      <div className="min-h-0 flex-1">
        {isPending && (
          <div className="text-muted-foreground flex items-center gap-2 p-3 text-xs">
            <Loader2 className="size-3.5 animate-spin" />
            Loading rows...
          </div>
        )}
        {error && !data && !filterBar && (
          <div
            role="alert"
            className="border-destructive/40 bg-destructive/10 text-destructive m-2 rounded-md border p-3 font-mono text-xs whitespace-pre-wrap"
          >
            {errorMessage(error)}
          </div>
        )}
        {data && data.columns.length > 0 && <ResultViewer result={data} rowOffset={offset} />}
        {data?.columns.length === 0 && (
          <div className="text-muted-foreground p-3 text-xs">No columns to display.</div>
        )}
      </div>
    </div>
  );
}
