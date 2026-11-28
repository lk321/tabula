import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useReducer, useState, type Dispatch } from "react";

import {
  createTxCell,
  trackedExecute,
  type TxBridge,
} from "@/features/transactions/trackedExecute";
import { useTabs, type SqlEditorTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc, isAppError, queryKeys } from "@/lib/ipc";

import { createRunController } from "./runController";
import { initialRunState, runReducer, type RunAction } from "./runMachine";

const MAX_ROWS = 10_000;

function buildController(
  connectionId: string,
  database: string | null,
  dispatch: Dispatch<RunAction>,
  queryClient: QueryClient,
  bridge: TxBridge,
) {
  return createRunController({
    checkQuery: (sql) => ipc.checkQuery(connectionId, sql),
    executeQuery: async (sql, queryId, confirmed) => {
      try {
        return await trackedExecute(
          { connectionId, database, maxRows: MAX_ROWS, sql, queryId, confirmed },
          bridge,
        );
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
  const { dispatch: tabsDispatch } = useTabs();
  const { id: tabId, connectionId, database } = tab;
  const [txCell] = useState(() => createTxCell(tab.tx));
  useEffect(() => {
    txCell.set(tab.tx);
  });
  const controller = useMemo(
    () =>
      buildController(connectionId, database, dispatch, queryClient, {
        current: txCell.get,
        send: (action) => {
          tabsDispatch({ type: "tx", tabId, action });
        },
      }),
    [connectionId, database, queryClient, tabsDispatch, tabId, txCell],
  );
  return { state, ...controller };
}
