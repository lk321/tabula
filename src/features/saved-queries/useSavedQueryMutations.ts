import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { getEditorHandle } from "@/features/commands/editorHandles";
import { useTabs } from "@/features/workspace/tabs";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import type { SavedQuery, SavedQueryInput } from "@/types/ipc";

import { detachDirtyFlags } from "./detach";

export function useSaveSavedQuery() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SavedQueryInput) => ipc.saveSavedQuery(input),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: queryKeys.savedQueries }),
  });
}

export function useRenameSavedQuery() {
  const queryClient = useQueryClient();
  const { dispatch } = useTabs();
  return useMutation({
    mutationFn: ({ query, name }: { query: SavedQuery; name: string }) =>
      ipc.saveSavedQuery({ ...query, name }),
    onSuccess: async (renamed) => {
      dispatch({ type: "renameSaved", savedQueryId: renamed.id, name: renamed.name });
      await queryClient.invalidateQueries({ queryKey: queryKeys.savedQueries });
    },
  });
}

export function useDeleteSavedQuery() {
  const queryClient = useQueryClient();
  const { state, dispatch } = useTabs();
  return useMutation({
    mutationFn: (query: SavedQuery) => ipc.deleteSavedQuery(query.id),
    onSuccess: async (_, query) => {
      const dirtyByTab = detachDirtyFlags(state, query.id, (tabId) =>
        getEditorHandle(tabId)?.getText(),
      );
      dispatch({ type: "detachSaved", savedQueryId: query.id, dirtyByTab });
      await queryClient.invalidateQueries({ queryKey: queryKeys.savedQueries });
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}
