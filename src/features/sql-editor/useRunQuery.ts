import { useMemo, useReducer, type Dispatch } from "react";

import type { SqlEditorTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc, isAppError } from "@/lib/ipc";

import { createRunController } from "./runController";
import { initialRunState, runReducer, type RunAction } from "./runMachine";

const MAX_ROWS = 10_000;

function buildController(
  connectionId: string,
  database: string | null,
  dispatch: Dispatch<RunAction>,
) {
  return createRunController({
    checkQuery: (sql) => ipc.checkQuery(connectionId, sql),
    executeQuery: (sql, queryId, confirmed) =>
      ipc.executeQuery(connectionId, sql, { database, maxRows: MAX_ROWS, queryId, confirmed }),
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
  const { connectionId, database } = tab;
  const controller = useMemo(
    () => buildController(connectionId, database, dispatch),
    [connectionId, database],
  );
  return { state, ...controller };
}
