import type {
  CellValue,
  ChangeSet,
  ColumnValue,
  JsonValue,
  ObjectRef,
  ResultColumn,
  RowChange,
} from "@/types/ipc";

export interface NewRow {
  id: string;
  values: Record<string, CellValue>;
}

export interface NewDocument {
  id: string;
  text: string;
}

export interface DocumentEdit {
  original: string;
  text: string;
}

export interface PendingState {
  edits: Partial<Record<string, Record<string, CellValue>>>;
  deletes: Partial<Record<string, true>>;
  inserts: NewRow[];
  docEdits: Partial<Record<string, DocumentEdit>>;
  docInserts: NewDocument[];
}

export const EMPTY_PENDING: PendingState = {
  edits: {},
  deletes: {},
  inserts: [],
  docEdits: {},
  docInserts: [],
};

export type PendingAction =
  | { type: "edit"; rowKey: string; column: string; value: CellValue; original: CellValue }
  | { type: "editNew"; id: string; column: string; value: CellValue }
  | { type: "addRow"; id: string; values?: Record<string, CellValue> }
  | { type: "removeNew"; ids: string[] }
  | { type: "deleteRows"; rowKeys: string[] }
  | { type: "restoreRows"; rowKeys: string[] }
  | { type: "replaceDoc"; rowKey: string; text: string; original: string }
  | { type: "addDoc"; id: string; text: string }
  | { type: "editNewDoc"; id: string; text: string }
  | { type: "discard" };

function omit<T>(
  record: Partial<Record<string, T>>,
  keys: readonly string[],
): Partial<Record<string, T>> {
  return Object.fromEntries(Object.entries(record).filter(([name]) => !keys.includes(name)));
}

function normalize(value: CellValue): string | null {
  if (value === null) return null;
  if (typeof value === "boolean") return value ? "1" : "0";
  return String(value);
}

export function sameValue(left: CellValue, right: CellValue): boolean {
  return normalize(left) === normalize(right);
}

function editCell(
  state: PendingState,
  rowKey: string,
  column: string,
  value: CellValue,
  original: CellValue,
): PendingState {
  const current: Record<string, CellValue> = state.edits[rowKey] ?? {};
  const next: Record<string, CellValue> = sameValue(value, original)
    ? Object.fromEntries(Object.entries(current).filter(([name]) => name !== column))
    : { ...current, [column]: value };
  const edits =
    Object.keys(next).length === 0
      ? omit(state.edits, [rowKey])
      : { ...state.edits, [rowKey]: next };
  return { ...state, edits };
}

export function pendingReducer(state: PendingState, action: PendingAction): PendingState {
  switch (action.type) {
    case "edit":
      return editCell(state, action.rowKey, action.column, action.value, action.original);
    case "editNew":
      return {
        ...state,
        inserts: state.inserts.map((row) =>
          row.id === action.id
            ? { ...row, values: { ...row.values, [action.column]: action.value } }
            : row,
        ),
      };
    case "addRow":
      return {
        ...state,
        inserts: [{ id: action.id, values: action.values ?? {} }, ...state.inserts],
      };
    case "removeNew":
      return {
        ...state,
        inserts: state.inserts.filter((row) => !action.ids.includes(row.id)),
        docInserts: state.docInserts.filter((doc) => !action.ids.includes(doc.id)),
      };
    case "deleteRows":
      return {
        ...state,
        edits: omit(state.edits, action.rowKeys),
        docEdits: omit(state.docEdits, action.rowKeys),
        deletes: {
          ...state.deletes,
          ...Object.fromEntries(action.rowKeys.map((key) => [key, true as const])),
        },
      };
    case "restoreRows":
      return { ...state, deletes: omit(state.deletes, action.rowKeys) };
    case "replaceDoc": {
      const docEdits =
        action.text === action.original
          ? omit(state.docEdits, [action.rowKey])
          : {
              ...state.docEdits,
              [action.rowKey]: { original: action.original, text: action.text },
            };
      return { ...state, docEdits };
    }
    case "addDoc":
      return {
        ...state,
        docInserts: [{ id: action.id, text: action.text }, ...state.docInserts],
      };
    case "editNewDoc":
      return {
        ...state,
        docInserts: state.docInserts.map((doc) =>
          doc.id === action.id ? { ...doc, text: action.text } : doc,
        ),
      };
    case "discard":
      return EMPTY_PENDING;
  }
}

export interface PendingSummary {
  updates: number;
  inserts: number;
  deletes: number;
}

export function summarize(state: PendingState): PendingSummary {
  return {
    updates: Object.keys(state.edits).length + Object.keys(state.docEdits).length,
    inserts: state.inserts.length + state.docInserts.length,
    deletes: Object.keys(state.deletes).length,
  };
}

export function pendingCount(state: PendingState): number {
  const { updates, inserts, deletes } = summarize(state);
  return updates + inserts + deletes;
}

function plural(count: number, noun: string): string {
  return `${String(count)} ${noun}${count === 1 ? "" : "s"}`;
}

export function summaryText(summary: PendingSummary): string {
  const parts: string[] = [];
  if (summary.updates > 0) parts.push(plural(summary.updates, "update"));
  if (summary.inserts > 0) parts.push(plural(summary.inserts, "insert"));
  if (summary.deletes > 0) parts.push(plural(summary.deletes, "delete"));
  return parts.join(" · ");
}

export function changesLabel(count: number): string {
  return plural(count, "change");
}

export function rowKeyOf(
  columns: readonly ResultColumn[],
  row: readonly CellValue[],
  keyColumns: readonly string[],
): string {
  return JSON.stringify(
    keyColumns.map((name) => row[columns.findIndex((column) => column.name === name)] ?? null),
  );
}

function keyValues(
  columns: readonly ResultColumn[],
  row: readonly CellValue[],
  keyColumns: readonly string[],
): ColumnValue[] {
  return keyColumns.map((name) => ({
    column: name,
    value: row[columns.findIndex((column) => column.name === name)] ?? null,
  }));
}

interface RowSource {
  object: ObjectRef;
  keyColumns: string[];
  columns: ResultColumn[];
  rows: CellValue[][];
  state: PendingState;
}

export function buildChangeSet(source: RowSource): ChangeSet {
  const { object, keyColumns, columns, rows, state } = source;
  const updates: RowChange[] = [];
  const deletes: RowChange[] = [];
  for (const row of rows) {
    const rowKey = rowKeyOf(columns, row, keyColumns);
    const edit = state.edits[rowKey];
    if (edit) {
      updates.push({
        kind: "update",
        key: keyValues(columns, row, keyColumns),
        set: Object.entries(edit).map(([column, value]) => ({ column, value })),
      });
    }
    if (state.deletes[rowKey]) {
      deletes.push({ kind: "delete", key: keyValues(columns, row, keyColumns) });
    }
  }
  const inserts: RowChange[] = [...state.inserts].reverse().map((row) => ({
    kind: "insert",
    values: Object.entries(row.values).map(([column, value]) => ({ column, value })),
  }));
  return { object, keyColumns, changes: [...updates, ...inserts, ...deletes] };
}

export function hasSafeDocumentId(document: JsonValue): boolean {
  if (document === null || typeof document !== "object" || Array.isArray(document)) return true;
  const id = document._id;
  return typeof id !== "number" || Number.isSafeInteger(id) || !Number.isInteger(id);
}

export function documentKeyOf(document: JsonValue): string {
  const id =
    document !== null && typeof document === "object" && !Array.isArray(document)
      ? document._id
      : undefined;
  return JSON.stringify(id ?? null);
}

export function buildDocumentChangeSet(
  object: ObjectRef,
  documents: readonly JsonValue[],
  state: PendingState,
): ChangeSet {
  const replaces: RowChange[] = [];
  const deletes: RowChange[] = [];
  for (const document of documents) {
    const rowKey = documentKeyOf(document);
    const id =
      document !== null && typeof document === "object" && !Array.isArray(document)
        ? (document._id ?? null)
        : null;
    const key = [{ column: "_id", value: id }];
    const edited = state.docEdits[rowKey];
    if (edited !== undefined) {
      replaces.push({ kind: "replace", key, original: edited.original, document: edited.text });
    }
    if (state.deletes[rowKey]) deletes.push({ kind: "delete", key });
  }
  const inserts: RowChange[] = [...state.docInserts].reverse().map((doc) => ({
    kind: "insertDocument",
    document: doc.text,
  }));
  return { object, keyColumns: ["_id"], changes: [...replaces, ...inserts, ...deletes] };
}
