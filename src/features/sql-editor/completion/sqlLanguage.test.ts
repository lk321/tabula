import { MSSQL, MySQL, type SQLDialect } from "@codemirror/lang-sql";
import {
  CompletionContext,
  type Completion,
  type CompletionResult,
  type CompletionSource,
} from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";

import type { ColumnInfo, DbObject, ObjectRef } from "../../../types/ipc";
import { sqlLanguage } from "./sqlLanguage";

function column(name: string, dataType: string): ColumnInfo {
  return { name, dataType, kind: "text", nullable: true, primaryKey: false };
}

function makeLoaders(schemaOf: (database: string) => string | null) {
  const objects = (database: string): DbObject[] => [
    { database, schema: schemaOf(database), name: "orders", kind: "table" },
    { database, schema: schemaOf(database), name: "customers", kind: "table" },
    { database, schema: schemaOf(database), name: "order_view", kind: "view" },
  ];
  const columns: Record<string, ColumnInfo[]> = {
    orders: [column("order_id", "int"), column("customer_id", "int")],
    customers: [column("customer_name", "varchar")],
  };
  return {
    loadTables: (database: string) => Promise.resolve(objects(database)),
    loadColumns: (object: ObjectRef) => Promise.resolve(columns[object.name] ?? []),
  };
}

const cases: [string, SQLDialect, string | null][] = [
  ["MySQL", MySQL, null],
  ["MSSQL", MSSQL, "dbo"],
];

function sources(state: EditorState, pos: number): CompletionSource[] {
  return state
    .languageDataAt<CompletionSource | undefined>("autocomplete", pos)
    .filter((source): source is CompletionSource => typeof source === "function");
}

async function complete(state: EditorState, pos: number, explicit = false): Promise<Completion[]> {
  const context = new CompletionContext(state, pos, explicit);
  const results = await Promise.all(
    sources(state, pos).map((source) => Promise.resolve(source(context))),
  );
  return results.flatMap((result: CompletionResult | null) => result?.options ?? []);
}

function stateFor(
  marked: string,
  dialect: SQLDialect,
  schema: string | null,
  overrides: {
    database?: string | null;
    loadTables?: (database: string) => Promise<DbObject[]>;
    loadColumns?: (object: ObjectRef) => Promise<ColumnInfo[]>;
  } = {},
) {
  const loaders = makeLoaders(() => schema);
  const pos = marked.indexOf("|");
  const state = EditorState.create({
    doc: marked.replace("|", ""),
    extensions: sqlLanguage({
      dialect,
      database: overrides.database === undefined ? "shop" : overrides.database,
      loadTables: overrides.loadTables ?? loaders.loadTables,
      loadColumns: overrides.loadColumns ?? loaders.loadColumns,
    }),
  });
  return { state, pos };
}

function labels(completions: Completion[]): string[] {
  return completions.map((c) => c.label);
}

describe.each(cases)("sqlLanguage (%s)", (_name, dialect, schema) => {
  it("suggests tables and views after FROM", async () => {
    const { state, pos } = stateFor("SELECT * FROM |", dialect, schema);
    const result = await complete(state, pos);
    const tables = result.filter((c) => c.type === "table" || c.type === "view");
    expect(labels(tables).sort()).toEqual(["customers", "order_view", "orders"]);
    expect(tables.find((c) => c.label === "order_view")?.type).toBe("view");
  });

  it("suggests columns of an alias", async () => {
    const { state, pos } = stateFor("SELECT o.| FROM orders o", dialect, schema);
    const result = await complete(state, pos);
    expect(labels(result)).toEqual(["order_id", "customer_id"]);
    expect(result[0]?.type).toBe("property");
    expect(result[0]?.detail).toContain("int");
  });

  it("suggests unqualified columns from two joined tables", async () => {
    const { state, pos } = stateFor(
      "SELECT cu| FROM orders o JOIN customers c ON o.customer_id = c.id",
      dialect,
      schema,
    );
    const result = await complete(state, pos);
    const columns = result.filter((c) => c.type === "property");
    expect(labels(columns).sort()).toEqual(["customer_id", "customer_name", "order_id"]);
    expect(columns.find((c) => c.label === "customer_name")?.detail).toContain("c");
    expect(result.some((c) => c.label === "SELECT")).toBe(true);
  });

  it("lists tables for a dbo. or db. qualifier", async () => {
    const { state, pos } = stateFor("SELECT * FROM dbo.|", dialect, schema);
    const result = await complete(state, pos);
    expect(labels(result).sort()).toEqual(["customers", "order_view", "orders"]);
  });

  it("filters tables by schema inside the current database", async () => {
    const mixed: DbObject[] = [
      { database: "shop", schema: "dbo", name: "orders", kind: "table" },
      { database: "shop", schema: "audit", name: "log", kind: "table" },
    ];
    const { state, pos } = stateFor("SELECT * FROM audit.|", dialect, schema, {
      loadTables: () => Promise.resolve(mixed),
    });
    expect(labels(await complete(state, pos))).toEqual(["log"]);
  });

  it("uses db. qualifier for another database", async () => {
    const loaders = makeLoaders(() => schema);
    const { state, pos } = stateFor("SELECT * FROM other.|", dialect, schema, {
      loadTables: (database) =>
        database === "other"
          ? Promise.resolve([{ database, schema, name: "remote", kind: "table" }])
          : loaders.loadTables(database),
    });
    expect(labels(await complete(state, pos))).toEqual(["remote"]);
  });

  it("resolves columns through a database-qualified reference", async () => {
    const { state, pos } = stateFor("SELECT o.| FROM other.orders o", dialect, schema);
    expect(labels(await complete(state, pos))).toEqual(["order_id", "customer_id"]);
  });

  it("falls back to keywords when loaders reject", async () => {
    const reject = () => Promise.reject(new Error("boom"));
    const { state, pos } = stateFor("SELECT * FROM or|", dialect, schema, {
      loadTables: reject,
      loadColumns: reject,
    });
    const result = await complete(state, pos);
    expect(result.length).toBeGreaterThan(0);
    expect(result.every((c) => c.type !== "table" && c.type !== "property")).toBe(true);
    expect(result.some((c) => c.label === "ORDER")).toBe(true);
  });

  it("offers no table names without a database", async () => {
    const { state, pos } = stateFor("SELECT * FROM or|", dialect, schema, { database: null });
    const result = await complete(state, pos);
    expect(result.some((c) => c.type === "table" || c.type === "view")).toBe(false);
    expect(result.some((c) => c.label === "ORDER")).toBe(true);
  });

  it("offers nothing inside strings", async () => {
    const { state, pos } = stateFor("SELECT 'abc FROM o|", dialect, schema);
    expect(await complete(state, pos)).toEqual([]);
  });

  it("has unique uppercase keywords across every source", async () => {
    const { state, pos } = stateFor("SELECT sel| FROM orders", dialect, schema);
    const all = await complete(state, pos, true);
    const keywords = all.filter((c) => c.type === "keyword" || c.type === "type");
    expect(keywords.length).toBeGreaterThan(50);
    expect(keywords.every((c) => c.label === c.label.toUpperCase())).toBe(true);
    expect(new Set(labels(keywords)).size).toBe(keywords.length);
  });
});
