import { useQueryClient, type QueryCache, type QueryClient } from "@tanstack/react-query";
import { useState, useSyncExternalStore } from "react";

import { queryKeys } from "@/lib/ipc";
import type { ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject } from "@/types/ipc";

import type { CachedConnection, CachedDatabase, CachedObject, TreeSnapshot } from "./filterTree";

function createVersionStore(cache: QueryCache) {
  let version = 0;
  return {
    subscribe: (notify: () => void) =>
      cache.subscribe(() => {
        version += 1;
        notify();
      }),
    getSnapshot: () => version,
  };
}

export function useCacheVersion(): number {
  const client = useQueryClient();
  const [store] = useState(() => createVersionStore(client.getQueryCache()));
  return useSyncExternalStore(store.subscribe, store.getSnapshot);
}

export function readSnapshot(client: QueryClient): TreeSnapshot {
  const connections = client.getQueryData<ConnectionConfig[]>(queryKeys.connections) ?? [];
  return connections.map((connection): CachedConnection => {
    const databases = client.getQueryData<DatabaseInfo[]>(queryKeys.databases(connection.id));
    return {
      connection,
      databases:
        databases?.map((database): CachedDatabase => {
          const objects = client.getQueryData<DbObject[]>(
            queryKeys.tables(connection.id, database.name),
          );
          return {
            database,
            objects:
              objects?.map((object): CachedObject => ({
                object,
                columns:
                  client.getQueryData<ColumnInfo[]>(queryKeys.columns(connection.id, object)) ??
                  null,
              })) ?? null,
          };
        }) ?? null,
    };
  });
}
