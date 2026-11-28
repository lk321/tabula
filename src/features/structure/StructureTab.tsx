import { useQuery } from "@tanstack/react-query";
import { Loader2, RefreshCw, Table2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import { OBJECT_ICONS } from "@/features/explorer/objectIcons";
import {
  objectLabel,
  openDataTab,
  openStructureTab,
  useTabs,
  type StructureTabState,
} from "@/features/workspace/tabs";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";

import { DdlSection } from "./DdlSection";
import { hasColumns, hasKeys } from "./format";
import { ColumnsSection, ForeignKeysSection, IndexesSection } from "./TableSections";

export function StructureTab({ tab }: { tab: StructureTabState }) {
  const { dispatch } = useTabs();
  const { data, error, isPending, isFetching, refetch } = useQuery({
    queryKey: queryKeys.structure(tab.connectionId, tab.object),
    queryFn: () => ipc.getStructure(tab.connectionId, tab.object),
  });
  const KindIcon = data ? OBJECT_ICONS[data.kind] : Table2;
  const canOpenData = data ? hasColumns(data.kind) : false;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-border flex h-9 shrink-0 items-center gap-2 border-b px-2 text-xs">
        <KindIcon className="text-muted-foreground size-3.5" />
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
        <Button
          variant="outline"
          size="sm"
          className="ml-auto h-7 gap-1.5"
          disabled={!canOpenData}
          onClick={() => {
            dispatch(openDataTab(tab.connectionId, tab.object));
          }}
        >
          <Table2 className="size-3.5" />
          Open Data
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-auto">
        {isPending && (
          <div className="text-muted-foreground flex items-center gap-2 p-3 text-xs">
            <Loader2 className="size-3.5 animate-spin" />
            Loading structure...
          </div>
        )}
        {error && !data && (
          <div
            role="alert"
            className="border-destructive/40 bg-destructive/10 text-destructive m-2 rounded-md border p-3 font-mono text-xs whitespace-pre-wrap"
          >
            {errorMessage(error)}
          </div>
        )}
        {data && (
          <div className="flex flex-col gap-6 p-4">
            {hasColumns(data.kind) && <ColumnsSection columns={data.columns} />}
            {hasKeys(data.kind) && <IndexesSection indexes={data.indexes} />}
            {hasKeys(data.kind) && (
              <ForeignKeysSection
                foreignKeys={data.foreignKeys}
                onOpenTarget={(object) => {
                  dispatch(openStructureTab(tab.connectionId, object));
                }}
              />
            )}
            {data.ddl !== null && <DdlSection connectionId={tab.connectionId} ddl={data.ddl} />}
          </div>
        )}
      </div>
    </div>
  );
}
