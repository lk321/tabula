import { useQuery } from "@tanstack/react-query";

import { ipc, queryKeys } from "@/lib/ipc";

export function useConnectionsQuery() {
  return useQuery({ queryKey: queryKeys.connections, queryFn: ipc.listConnections });
}

export function useSavedQueriesQuery() {
  return useQuery({ queryKey: queryKeys.savedQueries, queryFn: ipc.listSavedQueries });
}

export function useConnection(connectionId: string) {
  return useQuery({
    queryKey: queryKeys.connections,
    queryFn: ipc.listConnections,
    select: (connections) => connections.find((c) => c.id === connectionId) ?? null,
  });
}

export function useCapabilities(connectionId: string) {
  return useQuery({
    queryKey: queryKeys.capabilities(connectionId),
    queryFn: () => ipc.getCapabilities(connectionId),
    staleTime: Infinity,
  });
}
