import { javascript, javascriptLanguage } from "@codemirror/lang-javascript";
import type { Extension } from "@codemirror/state";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo } from "react";

import { barCompletionSource } from "@/features/sql-editor/mongo-completion/barSource";
import type { BarKind } from "@/features/sql-editor/mongo-completion/barContext";
import { ipc, queryKeys } from "@/lib/ipc";
import type { ObjectRef } from "@/types/ipc";

export function useBarExtensions(
  kind: BarKind,
  connectionId: string,
  object: ObjectRef,
): Extension[] {
  const queryClient = useQueryClient();
  const { database, schema, name } = object;
  return useMemo(() => {
    const target: ObjectRef = { database, schema, name };
    const source = barCompletionSource({
      kind,
      loadFields: () =>
        queryClient.query({
          queryKey: queryKeys.columns(connectionId, target),
          queryFn: () => ipc.getColumns(connectionId, target),
        }),
    });
    return [javascript(), javascriptLanguage.data.of({ autocomplete: source })];
  }, [kind, connectionId, database, schema, name, queryClient]);
}
