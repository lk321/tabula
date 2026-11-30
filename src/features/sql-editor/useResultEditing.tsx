import { skipToken, useQuery } from "@tanstack/react-query";
import type { KeyboardEvent, ReactNode } from "react";

import { EditToolbar, ReadOnlyBadge } from "@/features/editing/EditToolbar";
import type { GridEditing } from "@/features/editing/gridEditing";
import {
  judgeQuery,
  sourceObject,
  type QueryEditability,
} from "@/features/editing/queryEditability";
import { useDiscardGuard } from "@/features/editing/useDiscardGuard";
import { useEditing } from "@/features/editing/useEditing";
import type { TabTx } from "@/features/transactions/txState";
import { ipc, queryKeys } from "@/lib/ipc";
import type {
  Engine,
  ObjectRef,
  QueryLanguage,
  ResultSet,
  SelectSource,
  TableStructure,
} from "@/types/ipc";

import { visibleState, type RunState } from "./runMachine";

export interface ResultEdit {
  result: ResultSet;
  grid: GridEditing | undefined;
  toolbar: ReactNode;
  onKeyDown: (event: KeyboardEvent) => void;
}

interface Target {
  result: ResultSet;
  source: SelectSource | null;
  sql: string;
}

interface ResultEditingInput {
  connectionId: string;
  state: RunState;
  tx: TabTx | undefined;
  language: QueryLanguage | undefined;
  engine: Engine | undefined;
  database: string | null;
  production: boolean;
  request: (sql: string) => Promise<void>;
}

const NO_OBJECT: ObjectRef = { database: "", schema: null, name: "" };
const PENDING: QueryEditability = { editability: { status: "pending" }, editableColumns: [] };

function readonly(reason: string): QueryEditability {
  return { editability: { status: "readonly", reason }, editableColumns: [] };
}

function targetOf(state: RunState, language: QueryLanguage | undefined): Target | null {
  const shown = visibleState(state);
  if (language !== "sql" || shown.status !== "done") return null;
  const { results } = shown.outcome;
  if (results.length !== 1 || results[0].columns.length === 0) return null;
  const result = results[0];
  return { result, source: shown.outcome.source ?? null, sql: shown.sql };
}

function judgeTarget(
  target: Target | null,
  object: ObjectRef | null,
  structure: { data: TableStructure | undefined; isPending: boolean },
): QueryEditability {
  if (target === null) return PENDING;
  if (target.source === null) return readonly("Only single-table SELECT results can be edited");
  if (object === null) return readonly("The source table could not be resolved");
  if (structure.data) return judgeQuery(structure.data, target.source, target.result);
  return structure.isPending ? PENDING : readonly("Structure unavailable");
}

export function useResultEditing({
  connectionId,
  state,
  tx,
  language,
  engine,
  database,
  production,
  request,
}: ResultEditingInput) {
  const target = targetOf(state, language);
  const object =
    target?.source && engine ? sourceObject(engine, database, target.source.table) : null;
  const structure = useQuery({
    queryKey: queryKeys.structure(connectionId, object ?? NO_OBJECT),
    queryFn: object ? () => ipc.getStructure(connectionId, object) : skipToken,
  });
  const { editability, editableColumns } = judgeTarget(target, object, structure);
  const editing = useEditing({
    object: object ?? NO_OBJECT,
    language,
    result: target?.result,
    editability,
    editableColumns,
  });
  const { guard, dialog } = useDiscardGuard(editing.count, editing.discard);

  function run(sql: string) {
    guard(() => {
      void request(sql);
    });
  }

  const manualLock = tx?.manual === true && editing.count === 0;
  const edit: ResultEdit | null = target && {
    result: editing.display?.result ?? target.result,
    grid: manualLock ? undefined : (editing.gridEditing ?? undefined),
    toolbar:
      manualLock && editability.status === "editable" ? (
        <ReadOnlyBadge reason="Switch to Auto mode to edit rows" />
      ) : (
        <EditToolbar
          editing={editing}
          connectionId={connectionId}
          production={production}
          onApplied={() => {
            void request(target.sql);
          }}
        />
      ),
    onKeyDown: (event) => {
      if (manualLock || !event.altKey || event.code !== "KeyN" || !editing.canAdd) return;
      event.preventDefault();
      editing.addRow();
    },
  };

  return { run, edit, dialog };
}
