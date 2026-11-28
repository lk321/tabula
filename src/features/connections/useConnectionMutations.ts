import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { confirmRollback } from "@/features/transactions/rollbackPrompt";
import { openTransactionCount, useTabs } from "@/features/workspace/tabs";
import { errorMessage, hostKeyIssue, ipc, queryKeys } from "@/lib/ipc";
import type { ConnectionInput } from "@/types/ipc";

export function useSaveConnection(onSaved: () => void) {
  const queryClient = useQueryClient();
  const guard = useRollbackGuard();
  const { state, dispatch } = useTabs();
  return useMutation({
    mutationFn: async (input: ConnectionInput) => {
      if (!(await guard(input.id))) return null;
      return ipc.saveConnection(input);
    },
    onSuccess: async (saved) => {
      if (saved === null) return;
      for (const tab of state.tabs) {
        if (tab.kind === "sql" && tab.connectionId === saved.id && tab.tx?.info != null) {
          dispatch({ type: "tx", tabId: tab.id, action: { type: "ended" } });
        }
      }
      await queryClient.invalidateQueries({ queryKey: queryKeys.connections });
      onSaved();
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}

export function useTestConnection() {
  return useMutation({
    mutationFn: (input: ConnectionInput) => ipc.testConnection(input),
    onSuccess: (info) => {
      toast.success(`Connected · ${info.product} ${info.version}`);
    },
    onError: (error) => {
      if (hostKeyIssue(error) === null) toast.error(errorMessage(error));
    },
  });
}

function useCloseConnection() {
  const queryClient = useQueryClient();
  const { dispatch } = useTabs();
  return (connectionId: string) => {
    queryClient.removeQueries({ queryKey: queryKeys.connection(connectionId) });
    dispatch({ type: "closeConnection", connectionId });
  };
}

function useRollbackGuard() {
  const { state } = useTabs();
  return async (connectionId: string): Promise<boolean> => {
    const count = openTransactionCount(state, connectionId);
    return count === 0 || (await confirmRollback(count));
  };
}

export function useDeleteConnection() {
  const queryClient = useQueryClient();
  const closeConnection = useCloseConnection();
  const guard = useRollbackGuard();
  return useMutation({
    mutationFn: async (id: string) => {
      if (!(await guard(id))) return false;
      await ipc.deleteConnection(id);
      return true;
    },
    onSuccess: async (done, id) => {
      if (!done) return;
      closeConnection(id);
      await queryClient.invalidateQueries({ queryKey: queryKeys.savedQueries });
      await queryClient.invalidateQueries({ queryKey: queryKeys.connections });
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}

export function useDisconnectConnection() {
  const closeConnection = useCloseConnection();
  const guard = useRollbackGuard();
  return useMutation({
    mutationFn: async (id: string) => {
      if (!(await guard(id))) return false;
      await ipc.disconnect(id);
      return true;
    },
    onSuccess: (done, id) => {
      if (done) closeConnection(id);
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}
