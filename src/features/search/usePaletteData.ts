import { useQueries } from "@tanstack/react-query";

import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import { useConnectionsQuery } from "@/lib/queries";
import type { ConnectionConfig, DatabaseInfo, DbObject } from "@/types/ipc";

import type { DatabaseEntry } from "./rank";
import type { PaletteHistoryItem } from "./PaletteHistory";

export const MIN_REMOTE_CHARS = 2;
const HISTORY_PER_CONNECTION = 3;
const HISTORY_TOTAL = 8;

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

  const historyQueries = useQueries({
    queries: opened.map(({ connection }) => ({
      queryKey: queryKeys.history(connection.id, term),
      queryFn: () => ipc.listHistory(connection.id, term),
      enabled: remoteEnabled,
      staleTime: 30_000,
    })),
  });

  const historyItems: PaletteHistoryItem[] = [];
  if (remoteEnabled) {
    opened.forEach(({ connection }, index) => {
      const entries = historyQueries[index].data ?? [];
      for (const entry of entries.slice(0, HISTORY_PER_CONNECTION)) {
        historyItems.push({ entry, connectionName: connection.name });
      }
    });
    historyItems.sort((a, b) => b.entry.executedAt.localeCompare(a.entry.executedAt));
  }

  return {
    connections,
    databaseEntries,
    groups,
    historyItems: historyItems.slice(0, HISTORY_TOTAL),
    remoteEnabled,
  };
}
