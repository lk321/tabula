import type { CellValue, JsonValue, ResultSet } from "@/types/ipc";

import { documentKeyOf, rowKeyOf, type PendingState } from "./pending";

export type RowStatus = "clean" | "edited" | "deleted" | "new";

export interface RowMeta {
  id: string;
  status: RowStatus;
  changed: ReadonlySet<number>;
  unset: ReadonlySet<number>;
  originals: readonly CellValue[] | null;
  selected: boolean;
}

export interface Display {
  result: ResultSet;
  meta: RowMeta[];
}

const NONE: ReadonlySet<number> = new Set<number>();

export function buildDisplay(
  result: ResultSet,
  keyColumns: readonly string[],
  state: PendingState,
  selected: ReadonlySet<string>,
): Display {
  const { columns } = result;
  const indexByName = new Map(columns.map((column, index) => [column.name, index]));
  const rows: CellValue[][] = [];
  const meta: RowMeta[] = [];
  for (const row of state.inserts) {
    const unset = new Set<number>();
    rows.push(
      columns.map((column, index) => {
        const present = Object.hasOwn(row.values, column.name);
        if (!present) unset.add(index);
        return present ? row.values[column.name] : null;
      }),
    );
    meta.push({
      id: row.id,
      status: "new",
      changed: NONE,
      unset,
      originals: null,
      selected: selected.has(row.id),
    });
  }
  for (const original of result.rows) {
    const id = rowKeyOf(columns, original, keyColumns);
    const edit = state.edits[id];
    const changed = new Set<number>();
    const values = original.slice();
    if (edit) {
      for (const [name, value] of Object.entries(edit)) {
        const index = indexByName.get(name);
        if (index !== undefined) {
          values[index] = value;
          changed.add(index);
        }
      }
    }
    rows.push(values);
    const deleted = state.deletes[id] !== undefined;
    meta.push({
      id,
      status: deleted ? "deleted" : changed.size > 0 ? "edited" : "clean",
      changed,
      unset: NONE,
      originals: original,
      selected: selected.has(id),
    });
  }
  return { result: { ...result, rows }, meta };
}

export interface DisplayDocument {
  id: string;
  status: RowStatus;
  document: JsonValue;
  text: string | null;
  original: string | null;
}

export function buildDocumentDisplay(
  documents: readonly JsonValue[],
  state: PendingState,
): DisplayDocument[] {
  const fresh = state.docInserts.map((doc): DisplayDocument => ({
    id: doc.id,
    status: "new",
    document: {},
    text: doc.text,
    original: null,
  }));
  const existing = documents.map((document): DisplayDocument => {
    const id = documentKeyOf(document);
    const edit = state.docEdits[id];
    const deleted = state.deletes[id] !== undefined;
    return {
      id,
      status: deleted ? "deleted" : edit ? "edited" : "clean",
      document,
      text: edit?.text ?? null,
      original: edit?.original ?? null,
    };
  });
  return [...fresh, ...existing];
}
