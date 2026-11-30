import { useRef, useState } from "react";

import type { CellValue, ChangeSet, ObjectRef, QueryLanguage, ResultSet } from "@/types/ipc";

import {
  buildDisplay,
  buildDocumentDisplay,
  type Display,
  type DisplayDocument,
  type RowMeta,
} from "./display";
import type { GridEditing, RowClickMode } from "./gridEditing";
import {
  buildChangeSet,
  buildDocumentChangeSet,
  EMPTY_PENDING,
  pendingCount,
  pendingReducer,
  type PendingAction,
  type PendingState,
} from "./pending";
import type { Editability } from "./useEditability";

interface Selection {
  ids: string[];
  anchor: string | null;
}

const NO_SELECTION: Selection = { ids: [], anchor: null };
const BINARY: ReadonlySet<string> = new Set(["binary"]);

function newId(): string {
  return crypto.randomUUID();
}

function rangeIds(meta: readonly RowMeta[], anchor: string | null, row: number): string[] {
  const from = meta.findIndex((entry) => entry.id === anchor);
  const start = from < 0 ? row : Math.min(from, row);
  const end = from < 0 ? row : Math.max(from, row);
  return meta.slice(start, end + 1).map((entry) => entry.id);
}

export interface Editing {
  editability: Editability;
  isMongo: boolean;
  state: PendingState;
  count: number;
  display: Display | null;
  documents: DisplayDocument[] | null;
  gridEditing: GridEditing | null;
  canAdd: boolean;
  hasSelection: boolean;
  addRow: () => void;
  addDocument: () => void;
  duplicateSelected: () => void;
  deleteSelected: () => void;
  editNewDocument: (id: string, text: string) => void;
  replaceDocument: (doc: DisplayDocument, text: string, original: string) => void;
  toggleDocumentDelete: (doc: DisplayDocument) => void;
  removeNew: (id: string) => void;
  discard: () => void;
  buildChangeSet: () => ChangeSet | null;
}

interface EditingInput {
  object: ObjectRef;
  language: QueryLanguage | undefined;
  result: ResultSet | undefined;
  editability: Editability;
  editableColumns?: readonly boolean[];
  onDirtyChange?: (dirty: boolean) => void;
}

export function useEditing({
  object,
  language,
  result,
  editability,
  editableColumns,
  onDirtyChange,
}: EditingInput): Editing {
  const [state, setState] = useState<PendingState>(EMPTY_PENDING);

  const latest = useRef(EMPTY_PENDING);

  function dispatch(action: PendingAction) {
    const before = latest.current;
    const next = pendingReducer(before, action);
    if (next === before) return;
    latest.current = next;
    setState(next);
    const dirty = pendingCount(next) > 0;
    if (dirty !== pendingCount(before) > 0) onDirtyChange?.(dirty);
  }

  const [selection, setSelection] = useState<Selection>(NO_SELECTION);
  const isMongo = language === "mongo";
  const keyColumns = editability.status === "editable" ? editability.keyColumns : [];
  const editable = editability.status === "editable" && result !== undefined;
  const selected = new Set(selection.ids);
  const display = editable && !isMongo ? buildDisplay(result, keyColumns, state, selected) : null;
  const documents =
    editable && isMongo && result.documents ? buildDocumentDisplay(result.documents, state) : null;
  const meta = display?.meta ?? [];
  const columnEditable = (result?.columns ?? []).map(
    (column, index) => !BINARY.has(column.kind) && (editableColumns?.[index] ?? true),
  );

  function onRowClick(row: number, mode: RowClickMode) {
    if (row < 0 || row >= meta.length) return;
    const { id } = meta[row];
    setSelection((current) => {
      if (mode === "range")
        return { ids: rangeIds(meta, current.anchor, row), anchor: current.anchor };
      if (mode === "toggle") {
        const ids = current.ids.includes(id)
          ? current.ids.filter((entry) => entry !== id)
          : [...current.ids, id];
        return { ids, anchor: id };
      }
      return { ids: [id], anchor: id };
    });
  }

  function addRow() {
    const id = newId();
    dispatch({ type: "addRow", id });
    setSelection({ ids: [id], anchor: id });
  }

  function duplicateSelected() {
    if (!display) return;
    const created: string[] = [];
    display.meta.forEach((entry, index) => {
      if (!selected.has(entry.id) || entry.status === "deleted") return;
      const values: Record<string, CellValue> = {};
      display.result.columns.forEach((column, position) => {
        const skip = keyColumns.includes(column.name) || !columnEditable[position];
        if (!skip && !entry.unset.has(position))
          values[column.name] = display.result.rows[index][position];
      });
      const id = newId();
      created.push(id);
      dispatch({ type: "addRow", id, values });
    });
    if (created.length > 0) setSelection({ ids: created, anchor: created[0] });
  }

  function deleteSelected() {
    const byId = new Map(meta.map((entry) => [entry.id, entry]));
    const picked = selection.ids.flatMap((id) => {
      const entry = byId.get(id);
      return entry ? [entry] : [];
    });
    const fresh = picked.filter((entry) => entry.status === "new").map((entry) => entry.id);
    const existing = picked.filter((entry) => entry.status !== "new");
    if (fresh.length > 0) dispatch({ type: "removeNew", ids: fresh });
    if (existing.length === 0) return;
    const allDeleted = existing.every((entry) => entry.status === "deleted");
    dispatch({
      type: allDeleted ? "restoreRows" : "deleteRows",
      rowKeys: existing.map((entry) => entry.id),
    });
  }

  function onEdit(row: number, col: number, value: CellValue) {
    if (!display || row >= meta.length || col >= display.result.columns.length) return;
    const entry = meta[row];
    const column = display.result.columns[col];
    if (entry.status === "new")
      dispatch({ type: "editNew", id: entry.id, column: column.name, value });
    else
      dispatch({
        type: "edit",
        rowKey: entry.id,
        column: column.name,
        value,
        original: entry.originals?.[col] ?? null,
      });
  }

  function currentChangeSet(): ChangeSet | null {
    if (!result || editability.status !== "editable") return null;
    if (isMongo) return buildDocumentChangeSet(object, result.documents ?? [], state);
    return buildChangeSet({
      object,
      keyColumns,
      columns: result.columns,
      rows: result.rows,
      state,
    });
  }

  const gridEditing: GridEditing | null = display
    ? {
        meta: display.meta,
        editable: columnEditable,
        onEdit,
        onRowClick,
        onDeleteRows: deleteSelected,
      }
    : null;

  return {
    editability,
    isMongo,
    state,
    count: pendingCount(state),
    display,
    documents,
    gridEditing,
    canAdd: editable,
    hasSelection: selection.ids.length > 0,
    addRow,
    addDocument: () => {
      dispatch({ type: "addDoc", id: newId(), text: "{}" });
    },
    duplicateSelected,
    deleteSelected,
    editNewDocument: (id, text) => {
      dispatch({ type: "editNewDoc", id, text });
    },
    replaceDocument: (doc, text, original) => {
      dispatch({ type: "replaceDoc", rowKey: doc.id, text, original });
    },
    toggleDocumentDelete: (doc) => {
      dispatch({
        type: doc.status === "deleted" ? "restoreRows" : "deleteRows",
        rowKeys: [doc.id],
      });
    },
    removeNew: (id) => {
      dispatch({ type: "removeNew", ids: [id] });
    },
    discard: () => {
      dispatch({ type: "discard" });
      setSelection(NO_SELECTION);
    },
    buildChangeSet: currentChangeSet,
  };
}
