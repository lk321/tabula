import { useQueries } from "@tanstack/react-query";

import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import { useConnectionsQuery } from "@/lib/queries";
import type { ConnectionConfig, DatabaseInfo, DbObject } from "@/types/ipc";

import type { DatabaseEntry } from "./rank";

export const MIN_REMOTE_CHARS = 2;

export interface ObjectGroup {
  connection: ConnectionConfig;
  loading: boolean;
  error: string | null;
  objects: DbObject[];
}

interface OpenedConnection {
  connection: ConnectionConfig;
  databases: DatabaseInfo[];
}

export function usePaletteData(open: boolean, remoteTerm: string) {
  const connectionsQuery = useConnectionsQuery();
  const connections = connectionsQuery.data ?? [];

  const databaseQueries = useQueries({
    queries: connections.map((connection) => ({
      queryKey: queryKeys.databases(connection.id),
      queryFn: () => ipc.getDatabases(connection.id),
      enabled: false,
    })),
  });

  const opened: OpenedConnection[] = [];
  connections.forEach((connection, index) => {
    const databases = databaseQueries[index].data;
    if (databases) opened.push({ connection, databases });
  });

  const databaseEntries: DatabaseEntry[] = opened.flatMap(({ connection, databases }) =>
    databases.map((database) => ({
      connectionId: connection.id,
      connectionName: connection.name,
      name: database.name,
    })),
  );

  const term = remoteTerm.trim();
  const remoteEnabled = open && term.length >= MIN_REMOTE_CHARS;
  const searchQueries = useQueries({
    queries: opened.map(({ connection }) => ({
      queryKey: queryKeys.search(connection.id, term),
      queryFn: () => ipc.searchObjects(connection.id, term, 50),
      enabled: remoteEnabled,
      staleTime: 30_000,
    })),
  });

  const groups: ObjectGroup[] = opened.map(({ connection }, index) => {
    const query = searchQueries[index];
    return {
      connection,
      loading: remoteEnabled && query.isPending,
      error: query.error ? errorMessage(query.error) : null,
      objects: remoteEnabled ? (query.data ?? []) : [],
    };
  });

  return { connections, databaseEntries, groups, remoteEnabled };
}
