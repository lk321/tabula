import { describe, expect, it } from "vitest";

import type { TableStructure } from "@/types/ipc";

import { checkDocumentText } from "./documentJson";
import { parseInput, toggleBool } from "./parseInput";
import { judge, pickKey } from "./useEditability";

function structure(overrides: Partial<TableStructure>): TableStructure {
  return {
    object: { database: "db", schema: null, name: "t" },
    kind: "table",
    columns: [
      { name: "id", dataType: "int", kind: "integer", nullable: false, primaryKey: false },
      { name: "code", dataType: "text", kind: "text", nullable: false, primaryKey: false },
      { name: "note", dataType: "text", kind: "text", nullable: true, primaryKey: false },
    ],
    indexes: [],
    foreignKeys: [],
    ddl: null,
    ...overrides,
  };
}

describe("parseInput", () => {
  it("parses numbers by column kind and keeps big integers as text", () => {
    expect(parseInput(" 42 ", "integer")).toEqual({ ok: true, value: 42 });
    expect(parseInput("9007199254740993", "integer")).toEqual({
      ok: true,
      value: "9007199254740993",
    });
    expect(parseInput("1.50", "decimal")).toEqual({ ok: true, value: "1.50" });
    expect(parseInput("2.5e3", "float")).toEqual({ ok: true, value: 2500 });
    expect(parseInput("", "integer")).toEqual({ ok: true, value: null });
  });

  it("rejects invalid numbers and booleans", () => {
    expect(parseInput("1; DROP", "integer").ok).toBe(false);
    expect(parseInput("abc", "float").ok).toBe(false);
    expect(parseInput("maybe", "bool").ok).toBe(false);
  });

  it("keeps text verbatim, including empty strings", () => {
    expect(parseInput("", "text")).toEqual({ ok: true, value: "" });
    expect(parseInput(" a ", "text")).toEqual({ ok: true, value: " a " });
    expect(parseInput("yes", "bool")).toEqual({ ok: true, value: true });
  });

  it("toggles booleans from any representation", () => {
    expect(toggleBool(true)).toBe(false);
    expect(toggleBool(0)).toBe(true);
    expect(toggleBool(null)).toBe(true);
  });
});

describe("editability", () => {
  it("prefers the primary key columns", () => {
    const withPk = structure({});
    withPk.columns[0].primaryKey = true;
    expect(pickKey(withPk)).toEqual(["id"]);
    expect(judge(withPk)).toEqual({ status: "editable", keyColumns: ["id"] });
  });

  it("falls back to a unique not-null index and rejects nullable ones", () => {
    const unique = structure({
      indexes: [{ name: "u", columns: ["code"], unique: true, primary: false }],
    });
    expect(pickKey(unique)).toEqual(["code"]);
    const nullable = structure({
      indexes: [{ name: "u", columns: ["note"], unique: true, primary: false }],
    });
    expect(judge(nullable)).toEqual({ status: "readonly", reason: "No primary key" });
  });

  it("marks views read-only", () => {
    expect(judge(structure({ kind: "view" }))).toEqual({ status: "readonly", reason: "View" });
  });
});

describe("checkDocumentText", () => {
  it("accepts objects and rejects other JSON", () => {
    expect(checkDocumentText('{"a": {"$oid": "1"}}')).toBeNull();
    expect(checkDocumentText("[1]")).not.toBeNull();
    expect(checkDocumentText("{oops")).not.toBeNull();
  });
});
