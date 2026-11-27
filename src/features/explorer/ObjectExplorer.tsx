import { ScrollArea } from "@/components/ui/scroll-area";
import { useConnectionsQuery } from "@/lib/queries";
import type { ConnectionConfig } from "@/types/ipc";

import { ConnectionNode } from "./ConnectionNode";
import { TreeStatus } from "./TreeRow";

export function ObjectExplorer({
  onEditConnection,
}: {
  onEditConnection: (connection: ConnectionConfig) => void;
}) {
  const connections = useConnectionsQuery();

  return (
    <ScrollArea className="min-h-0 flex-1">
      <div className="py-1">
        <TreeStatus
          level={0}
          loading={connections.isPending}
          error={connections.error}
          onRetry={() => void connections.refetch()}
        />
        {connections.data?.length === 0 && (
          <p className="text-muted-foreground px-3 py-2 text-xs">
            No connections yet. Use the + button to add one.
          </p>
        )}
        {connections.data?.map((connection) => (
          <ConnectionNode key={connection.id} connection={connection} onEdit={onEditConnection} />
        ))}
      </div>
    </ScrollArea>
  );
}
