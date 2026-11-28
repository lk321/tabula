import { describe, expect, it } from "vitest";

import type { ObjectRef, ResultColumn, ResultSet } from "@/types/ipc";

import { buildDisplay, buildDocumentDisplay } from "./display";
import {
  hasSafeDocumentId,
  buildChangeSet,
  buildDocumentChangeSet,
  changesLabel,
  EMPTY_PENDING,
  pendingCount,
  pendingReducer,
  rowKeyOf,
  summarize,
  summaryText,
  type PendingAction,
  type PendingState,
} from "./pending";

const object: ObjectRef = { database: "db", schema: null, name: "t" };
const columns: ResultColumn[] = [
  { name: "id", dataType: "int", kind: "integer" },
  { name: "name", dataType: "text", kind: "text" },
  { name: "ok", dataType: "bool", kind: "bool" },
];
const result: ResultSet = {
  columns,
  rows: [
    [1, "a", true],
    [2, "b", false],
    [3, "c", null],
  ],
  rowsAffected: null,
  hasMore: false,
};

function run(...actions: PendingAction[]): PendingState {
  return actions.reduce(pendingReducer, EMPTY_PENDING);
}

const key1 = rowKeyOf(columns, result.rows[0], ["id"]);
const key2 = rowKeyOf(columns, result.rows[1], ["id"]);
const key3 = rowKeyOf(columns, result.rows[2], ["id"]);

describe("pending reducer", () => {
  it("records an edit and removes it when set back to the original", () => {
    const edited = run({ type: "edit", rowKey: key1, column: "name", value: "z", original: "a" });
    expect(edited.edits[key1]).toEqual({ name: "z" });
    const back = pendingReducer(edited, {
      type: "edit",
      rowKey: key1,
      column: "name",
      value: "a",
      original: "a",
    });
    expect(back.edits).toEqual({});
    expect(pendingCount(back)).toBe(0);
  });

  it("keeps other columns when one edit is reverted", () => {
    const state = run(
      { type: "edit", rowKey: key1, column: "name", value: "z", original: "a" },
      { type: "edit", rowKey: key1, column: "ok", value: false, original: true },
      { type: "edit", rowKey: key1, column: "name", value: "a", original: "a" },
    );
    expect(state.edits[key1]).toEqual({ ok: false });
  });

  it("treats numbers and numeric strings, booleans and bits as equal", () => {
    const state = run(
      { type: "edit", rowKey: key1, column: "id", value: "1", original: 1 },
      { type: "edit", rowKey: key2, column: "ok", value: false, original: 0 },
    );
    expect(state.edits).toEqual({});
  });

  it("adds, edits and removes new rows; deleting a new row drops it", () => {
    const state = run(
      { type: "addRow", id: "n1", values: { name: "x" } },
      { type: "addRow", id: "n2" },
      { type: "editNew", id: "n2", column: "name", value: "y" },
    );
    expect(state.inserts.map((row) => row.id)).toEqual(["n2", "n1"]);
    expect(state.inserts[0].values).toEqual({ name: "y" });
    const dropped = pendingReducer(state, { type: "removeNew", ids: ["n1"] });
    expect(dropped.inserts.map((row) => row.id)).toEqual(["n2"]);
  });

  it("delete clears the row edits and restore brings the row back", () => {
    const edited = run({ type: "edit", rowKey: key1, column: "name", value: "z", original: "a" });
    const deleted = pendingReducer(edited, { type: "deleteRows", rowKeys: [key1, key2] });
    expect(deleted.edits).toEqual({});
    expect(Object.keys(deleted.deletes)).toEqual([key1, key2]);
    const restored = pendingReducer(deleted, { type: "restoreRows", rowKeys: [key1] });
    expect(Object.keys(restored.deletes)).toEqual([key2]);
  });

  it("discard resets everything", () => {
    const state = run(
      { type: "addRow", id: "n1" },
      { type: "deleteRows", rowKeys: [key3] },
      { type: "addDoc", id: "d1", text: "{}" },
    );
    expect(pendingReducer(state, { type: "discard" })).toBe(EMPTY_PENDING);
  });

  it("summarizes counts", () => {
    const state = run(
      { type: "edit", rowKey: key1, column: "name", value: "z", original: "a" },
      { type: "edit", rowKey: key2, column: "name", value: "y", original: "b" },
      { type: "addRow", id: "n1" },
      { type: "deleteRows", rowKeys: [key3] },
    );
    expect(summarize(state)).toEqual({ updates: 2, inserts: 1, deletes: 1 });
    expect(summaryText(summarize(state))).toBe("2 updates · 1 insert · 1 delete");
    expect(changesLabel(pendingCount(state))).toBe("4 changes");
    expect(changesLabel(1)).toBe("1 change");
  });
});

describe("change set building", () => {
  const state = run(
    { type: "edit", rowKey: key1, column: "name", value: "O'Brien", original: "a" },
    { type: "addRow", id: "n1", values: { id: 9, name: "new" } },
    { type: "deleteRows", rowKeys: [key3] },
  );

  it("builds updates, inserts and deletes keyed by the key columns", () => {
    const changeSet = buildChangeSet({
      object,
      keyColumns: ["id"],
      columns,
      rows: result.rows,
      state,
    });
    expect(changeSet.keyColumns).toEqual(["id"]);
    expect(changeSet.changes).toEqual([
      {
        kind: "update",
        key: [{ column: "id", value: 1 }],
        set: [{ column: "name", value: "O'Brien" }],
      },
      {
        kind: "insert",
        values: [
          { column: "id", value: 9 },
          { column: "name", value: "new" },
        ],
      },
      { kind: "delete", key: [{ column: "id", value: 3 }] },
    ]);
  });

  it("supports composite keys", () => {
    const composite = run({
      type: "edit",
      rowKey: rowKeyOf(columns, result.rows[1], ["id", "name"]),
      column: "ok",
      value: true,
      original: false,
    });
    const changeSet = buildChangeSet({
      object,
      keyColumns: ["id", "name"],
      columns,
      rows: result.rows,
      state: composite,
    });
    expect(changeSet.changes[0]).toEqual({
      kind: "update",
      key: [
        { column: "id", value: 2 },
        { column: "name", value: "b" },
      ],
      set: [{ column: "ok", value: true }],
    });
  });

  it("shows pending values in the display with row statuses", () => {
    const display = buildDisplay(result, ["id"], state, new Set([key2]));
    expect(display.result.rows[0]).toEqual([9, "new", null]);
    expect(display.meta.map((meta) => meta.status)).toEqual(["new", "edited", "clean", "deleted"]);
    expect(display.meta[0].unset.has(2)).toBe(true);
    expect(display.meta[2].selected).toBe(true);
    expect(display.result.rows[1][1]).toBe("O'Brien");
    expect(display.result.columns).toBe(result.columns);
  });
});

describe("document changes", () => {
  const documents = [
    { _id: { $oid: "aaa" }, name: "a" },
    { _id: 7, name: "b" },
  ];
  const first = JSON.stringify(documents[0]._id);

  it("replaces, inserts and deletes by _id", () => {
    const state = run(
      { type: "replaceDoc", rowKey: first, text: '{"name": "A"}', original: '{"name": "a"}' },
      { type: "addDoc", id: "d1", text: '{"fresh": true}' },
      { type: "deleteRows", rowKeys: [JSON.stringify(7)] },
    );
    const changeSet = buildDocumentChangeSet(object, documents, state);
    expect(changeSet.keyColumns).toEqual(["_id"]);
    expect(changeSet.changes).toEqual([
      {
        kind: "replace",
        key: [{ column: "_id", value: { $oid: "aaa" } }],
        original: '{"name": "a"}',
        document: '{"name": "A"}',
      },
      { kind: "insertDocument", document: '{"fresh": true}' },
      { kind: "delete", key: [{ column: "_id", value: 7 }] },
    ]);
    expect(buildDocumentDisplay(documents, state).map((doc) => doc.status)).toEqual([
      "new",
      "edited",
      "deleted",
    ]);
  });

  it("drops a replacement identical to the original", () => {
    const state = run({
      type: "replaceDoc",
      rowKey: first,
      text: '{"name": "a"}',
      original: '{"name": "a"}',
    });
    expect(state.docEdits).toEqual({});
  });
});

describe("hasSafeDocumentId", () => {
  it("locks documents whose numeric _id lost precision in JavaScript", () => {
    expect(hasSafeDocumentId({ _id: 9007199254740992 })).toBe(false);
    expect(hasSafeDocumentId({ _id: 42 })).toBe(true);
    expect(hasSafeDocumentId({ _id: "abc" })).toBe(true);
    expect(hasSafeDocumentId({ _id: { $oid: "65f0c0ffee0000000000abcd" } })).toBe(true);
  });
});
