import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { ChevronLeft, ChevronRight, Loader2, RefreshCw } from "lucide-react";
import { useRef, useState, type KeyboardEvent } from "react";

import { Button } from "@/components/ui/button";
import { ExportMenu } from "@/features/export/ExportMenu";
import { ResultViewer } from "@/features/result-grid/ResultViewer";
import { objectLabel, type DataViewTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import { useCapabilities, useConnection } from "@/lib/queries";
import type { ResultSet, RowQuery } from "@/types/ipc";

import { FilterBar } from "./FilterBar";
import { FilterButton } from "./FilterButton";
import { FilterChips } from "./FilterChips";
import { buildSpec, EMPTY_FILTER, type FilterBarValues } from "./filterSpec";
import { RowCount } from "./RowCount";
import { activeFilterCount, cycleSort, EMPTY_ROW_QUERY } from "./rowFilter";
import { SqlFilterPanel } from "./SqlFilterPanel";

const PAGE_SIZE = 500;

function isFindShortcut(event: KeyboardEvent): boolean {
  return (
    event.key.toLowerCase() === "f" &&
    (event.metaKey || event.ctrlKey) &&
    !event.shiftKey &&
    !event.altKey
  );
}

export function DataViewTab({ tab }: { tab: DataViewTabState }) {
  const [offset, setOffset] = useState(0);
  const [applied, setApplied] = useState<FilterBarValues>(EMPTY_FILTER);
  const [rowQuery, setRowQuery] = useState<RowQuery>(EMPTY_ROW_QUERY);
  const [panelOpen, setPanelOpen] = useState(false);
  const panelRef = useRef<HTMLDivElement>(null);
  const capabilities = useCapabilities(tab.connectionId);
  const connection = useConnection(tab.connectionId);
  const filterBar = capabilities.data?.filterBar ?? false;
  const sqlFilters = capabilities.data?.queryLanguage === "sql" && !filterBar;
  const columns = useQuery({
    queryKey: queryKeys.columns(tab.connectionId, tab.object),
    queryFn: () => ipc.getColumns(tab.connectionId, tab.object),
    enabled: sqlFilters,
  });
  const page = { offset, limit: PAGE_SIZE };
  const spec = buildSpec(applied);
  const { data, error, isPending, isFetching, isPlaceholderData, refetch } = useQuery({
    queryKey: filterBar
      ? queryKeys.documents(tab.connectionId, tab.object, spec, page)
      : queryKeys.rows(tab.connectionId, tab.object, page, sqlFilters ? rowQuery : undefined),
    queryFn: () =>
      filterBar
        ? ipc.fetchDocuments(tab.connectionId, tab.object, spec, page)
        : ipc.fetchRows(tab.connectionId, tab.object, page, sqlFilters ? rowQuery : undefined),
    placeholderData: keepPreviousData,
    enabled: !capabilities.isPending,
    retry: sqlFilters ? false : undefined,
  });
  const [shown, setShown] = useState<ResultSet | undefined>(data);
  if (data && !isPlaceholderData && data !== shown) setShown(data);
  const result = shown ?? data;

  function applyFilter(values: FilterBarValues) {
    setOffset(0);
    setApplied(values);
  }

  function applyRowQuery(next: RowQuery) {
    setOffset(0);
    setRowQuery(next);
  }

  function onSort(column: string, additive: boolean) {
    applyRowQuery({ ...rowQuery, sort: cycleSort(rowQuery.sort, column, additive) });
  }

  function onKeyDown(event: KeyboardEvent) {
    if (!sqlFilters || !isFindShortcut(event)) return;
    event.preventDefault();
    if (panelOpen) {
      panelRef.current?.querySelector<HTMLElement>("button[role=combobox], .cm-content")?.focus();
    } else {
      setPanelOpen(true);
    }
  }

  const rowCount = result?.rows.length ?? 0;
  const pageNumber = Math.floor(offset / PAGE_SIZE) + 1;
  const filterCount = activeFilterCount(rowQuery);
  const countQuery: RowQuery = { ...rowQuery, sort: [] };
  const message = error ? errorMessage(error) : null;

  return (
    <div className="flex h-full min-h-0 flex-col outline-none" tabIndex={-1} onKeyDown={onKeyDown}>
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
          result={result ?? null}
          connectionId={tab.connectionId}
          defaultTable={objectLabel(tab.object)}
          fileBase={tab.object.name}
        />
        {sqlFilters && (
          <>
            <FilterButton
              count={filterCount}
              open={panelOpen}
              onToggle={() => {
                setPanelOpen((open) => !open);
              }}
            />
            <RowCount connectionId={tab.connectionId} object={tab.object} query={countQuery} />
            <FilterChips
              query={rowQuery}
              onOpen={() => {
                setPanelOpen(true);
              }}
              onRemoveFilter={(index) => {
                applyRowQuery({
                  ...rowQuery,
                  filters: rowQuery.filters.filter((_, position) => position !== index),
                });
              }}
              onRemoveWhere={() => {
                applyRowQuery({ ...rowQuery, rawWhere: null });
              }}
            />
          </>
        )}
        <div className="ml-auto flex shrink-0 items-center gap-2">
          {result && rowCount > 0 && (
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
            disabled={!result?.hasMore}
            onClick={() => {
              setOffset(offset + PAGE_SIZE);
            }}
          >
            Next
            <ChevronRight className="size-3.5" />
          </Button>
        </div>
      </div>
      {sqlFilters && panelOpen && columns.data && (
        <SqlFilterPanel
          panelRef={panelRef}
          columns={columns.data}
          engine={connection.data?.engine}
          query={rowQuery}
          error={message}
          onApply={(filters, rawWhere) => {
            applyRowQuery({ ...rowQuery, filters, rawWhere });
          }}
          onClose={() => {
            setPanelOpen(false);
          }}
        />
      )}
      {filterBar && (
        <FilterBar
          connectionId={tab.connectionId}
          object={tab.object}
          applied={applied}
          onApply={applyFilter}
          error={message}
        />
      )}
      {sqlFilters && !panelOpen && message && result && (
        <div
          role="alert"
          className="border-destructive/40 bg-destructive/10 text-destructive shrink-0 border-b px-3 py-1.5 font-mono text-xs whitespace-pre-wrap"
        >
          {message}
        </div>
      )}
      <div className="min-h-0 flex-1">
        {isPending && (
          <div className="text-muted-foreground flex items-center gap-2 p-3 text-xs">
            <Loader2 className="size-3.5 animate-spin" />
            Loading rows...
          </div>
        )}
        {error && !result && !filterBar && (
          <div
            role="alert"
            className="border-destructive/40 bg-destructive/10 text-destructive m-2 rounded-md border p-3 font-mono text-xs whitespace-pre-wrap"
          >
            {message}
          </div>
        )}
        {result && result.columns.length > 0 && (
          <ResultViewer
            result={result}
            rowOffset={offset}
            sort={sqlFilters ? { keys: rowQuery.sort, onSort } : undefined}
          />
        )}
        {result?.columns.length === 0 && (
          <div className="text-muted-foreground p-3 text-xs">No columns to display.</div>
        )}
      </div>
    </div>
  );
}
