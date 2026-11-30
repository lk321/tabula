import { describe, expect, it } from "vitest";

import type { ColumnInfo, ResultSet, SelectSource, TableStructure } from "@/types/ipc";

import { judgeQuery, sourceObject } from "./queryEditability";

function column(name: string, primaryKey = false): ColumnInfo {
  return { name, dataType: "text", kind: "text", nullable: !primaryKey, primaryKey };
}

const structure: TableStructure = {
  object: { database: "app", schema: "public", name: "users" },
  kind: "table",
  columns: [column("id", true), column("name"), column("email")],
  indexes: [],
  foreignKeys: [],
  ddl: null,
};

function result(...names: string[]): ResultSet {
  return {
    columns: names.map((name) => ({ name, dataType: "text", kind: "text" })),
    rows: [],
    rowsAffected: null,
    hasMore: false,
  };
}

function source(partial: Partial<SelectSource>): SelectSource {
  return { table: ["users"], wildcard: false, columns: [], aliases: [], ...partial };
}

describe("judgeQuery", () => {
  it("edits every table column of a wildcard select", () => {
    const view = judgeQuery(structure, source({ wildcard: true }), result("id", "name", "email"));
    expect(view.editability).toEqual({ status: "editable", keyColumns: ["id"] });
    expect(view.editableColumns).toEqual([true, true, true]);
  });

  it("keeps expressions, aliases and duplicates read-only", () => {
    const view = judgeQuery(
      structure,
      source({ wildcard: true, aliases: ["label"] }),
      result("id", "name", "label", "upper", "email", "email"),
    );
    expect(view.editableColumns).toEqual([true, true, false, false, false, false]);
  });

  it("refuses edits when the key column is not selected", () => {
    const view = judgeQuery(structure, source({ columns: ["name"] }), result("name"));
    expect(view.editability).toEqual({
      status: "readonly",
      reason: "Select the key column id to edit",
    });
  });

  it("refuses an alias that hides the key", () => {
    const view = judgeQuery(
      structure,
      source({ columns: ["name"], aliases: ["id"] }),
      result("id", "name"),
    );
    expect(view.editability.status).toBe("readonly");
  });
});

describe("sourceObject", () => {
  it("resolves qualified names per engine", () => {
    expect(sourceObject("postgres", "app", ["users"])).toEqual({
      database: "app",
      schema: null,
      name: "users",
    });
    expect(sourceObject("mysql", "app", ["shop", "items"])).toEqual({
      database: "shop",
      schema: null,
      name: "items",
    });
    expect(sourceObject("mssql", "app", ["db", "dbo", "t"])).toEqual({
      database: "db",
      schema: "dbo",
      name: "t",
    });
    expect(sourceObject("sqlite", null, ["t"])).toEqual({
      database: "main",
      schema: null,
      name: "t",
    });
    expect(sourceObject("mysql", null, ["t"])).toBeNull();
    expect(sourceObject("postgres", "app", ["a", "b", "c"])).toBeNull();
  });
});
