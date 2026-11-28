import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { ipc, queryKeys } from "@/lib/ipc";

export function useHistoryQuery(connectionId: string, term: string) {
  return useQuery({
    queryKey: queryKeys.history(connectionId, term),
    queryFn: () => ipc.listHistory(connectionId, term),
  });
}

export function useClearHistory(connectionId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: () => ipc.clearHistory(connectionId),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.historyOf(connectionId) }),
  });
}
