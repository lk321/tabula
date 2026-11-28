import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { useTabs } from "@/features/workspace/tabs";
import { errorMessage, hostKeyIssue, ipc, queryKeys } from "@/lib/ipc";
import type { ConnectionInput } from "@/types/ipc";

export function useSaveConnection(onSaved: () => void) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ConnectionInput) => ipc.saveConnection(input),
    onSuccess: async () => {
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

export function useDeleteConnection() {
  const queryClient = useQueryClient();
  const closeConnection = useCloseConnection();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteConnection(id),
    onSuccess: async (_, id) => {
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
  return useMutation({
    mutationFn: (id: string) => ipc.disconnect(id),
    onSuccess: (_, id) => {
      closeConnection(id);
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}
