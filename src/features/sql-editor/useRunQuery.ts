import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useMemo, useReducer, type Dispatch } from "react";

import type { SqlEditorTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc, isAppError, queryKeys } from "@/lib/ipc";

import { createRunController } from "./runController";
import { initialRunState, runReducer, type RunAction } from "./runMachine";

const MAX_ROWS = 10_000;

function buildController(
  connectionId: string,
  database: string | null,
  dispatch: Dispatch<RunAction>,
  queryClient: QueryClient,
) {
  return createRunController({
    checkQuery: (sql) => ipc.checkQuery(connectionId, sql),
    executeQuery: async (sql, queryId, confirmed) => {
      try {
        return await ipc.executeQuery(connectionId, sql, {
          database,
          maxRows: MAX_ROWS,
          queryId,
          confirmed,
        });
      } finally {
        void queryClient.invalidateQueries({ queryKey: queryKeys.historyOf(connectionId) });
      }
    },
    cancelQuery: ipc.cancelQuery,
    dispatch,
    newId: () => crypto.randomUUID(),
    now: () => Date.now(),
    describeError: (error) => ({
      message: errorMessage(error),
      cancelled: isAppError(error) && error.kind === "cancelled",
    }),
  });
}

export function useRunQuery(tab: SqlEditorTabState) {
  const [state, dispatch] = useReducer(runReducer, initialRunState);
  const queryClient = useQueryClient();
  const { connectionId, database } = tab;
  const controller = useMemo(
    () => buildController(connectionId, database, dispatch, queryClient),
    [connectionId, database, queryClient],
  );
  return { state, ...controller };
}
