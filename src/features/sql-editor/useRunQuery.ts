import { useMutation } from "@tanstack/react-query";
import { useCallback, useRef } from "react";

import { ipc } from "@/lib/ipc";
import type { SqlEditorTabState } from "@/features/workspace/tabs";

const MAX_ROWS = 10_000;

export function useRunQuery(tab: SqlEditorTabState) {
  const runningRef = useRef(false);
  const mutation = useMutation({
    mutationFn: (sql: string) =>
      ipc.executeQuery(tab.connectionId, sql, { database: tab.database, maxRows: MAX_ROWS }),
    retry: 0,
    onSettled: () => {
      runningRef.current = false;
    },
  });
  const { mutate } = mutation;

  const run = useCallback(
    (sql: string) => {
      if (runningRef.current || sql.trim() === "") return;
      runningRef.current = true;
      mutate(sql);
    },
    [mutate],
  );

  return {
    run,
    outcome: mutation.data,
    error: mutation.error,
    isPending: mutation.isPending,
    submittedAt: mutation.submittedAt,
  };
}
