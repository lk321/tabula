import { HostKeyPrompt } from "@/features/connections/HostKeyPrompt";
import { useConnectionsQuery } from "@/lib/queries";
import type { ConnectionConfig } from "@/types/ipc";

import { ConnectionNode } from "./ConnectionNode";
import { TreeContainer } from "./TreeContainer";
import { TreeStatus } from "./TreeRow";

export function ObjectExplorer({
  onEditConnection,
}: {
  onEditConnection: (connection: ConnectionConfig) => void;
}) {
  const connections = useConnectionsQuery();

  return (
    <TreeContainer>
      <HostKeyPrompt connections={connections.data ?? []} onEditConnection={onEditConnection} />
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
    </TreeContainer>
  );
}
