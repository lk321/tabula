import { describe, expect, it } from "vitest";

import type { DbObject } from "@/types/ipc";

import {
  columnRowId,
  connectionRowId,
  databaseRowId,
  groupRowId,
  objectRowId,
  savedGroupRowId,
  savedQueryRowId,
} from "./rowIds";

function object(database: string, schema: string | null): DbObject {
  return { database, schema, name: "users", kind: "table" };
}

describe("rowIds", () => {
  it("separates same-named objects by connection, database and schema", () => {
    const ids = [
      objectRowId("c1", object("db1", "dbo")),
      objectRowId("c2", object("db1", "dbo")),
      objectRowId("c1", object("db2", "dbo")),
      objectRowId("c1", object("db1", "sales")),
      objectRowId("c1", object("db1", null)),
    ];
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("is deterministic", () => {
    expect(objectRowId("c1", object("db1", "dbo"))).toBe(objectRowId("c1", object("db1", "dbo")));
  });

  it("does not collide across row kinds or ambiguous joins", () => {
    const ids = [
      connectionRowId("a"),
      databaseRowId("a", "b"),
      databaseRowId("a,b", ""),
      groupRowId("a", "b", "Tables"),
      savedGroupRowId("a"),
      savedQueryRowId("a"),
      columnRowId("a", object("db", null), "id"),
      columnRowId("a", object("db", null), "name"),
    ];
    expect(new Set(ids).size).toBe(ids.length);
  });
});
