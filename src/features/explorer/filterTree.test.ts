import { describe, expect, it } from "vitest";

import type { ColumnInfo, ConnectionConfig } from "@/types/ipc";

import { filterTree, type TreeSnapshot } from "./filterTree";

function connection(id: string, name: string): ConnectionConfig {
  return {
    id,
    name,
    engine: "mysql",
    host: "h",
    port: 1,
    username: "u",
    database: null,
    sslMode: "disabled",
    trustServerCertificate: false,
    production: false,
  };
}

function table(database: string, name: string) {
  return { database, schema: null, name, kind: "table" as const };
}

function column(name: string): ColumnInfo {
  return { name, dataType: "int", kind: "integer", nullable: false, primaryKey: false };
}

const snapshot: TreeSnapshot = [
  {
    connection: connection("1", "Local"),
    databases: [
      {
        database: { name: "shop", isSystem: false },
        objects: [
          { object: table("shop", "orders"), columns: [column("total"), column("Customer_id")] },
          { object: table("shop", "customers"), columns: null },
          { object: table("shop", "invoices"), columns: [column("amount")] },
        ],
      },
      { database: { name: "blog", isSystem: false }, objects: [] },
    ],
  },
  { connection: connection("2", "Remote"), databases: null },
];

describe("filterTree", () => {
  it("keeps ancestors of a matching object and drops other branches", () => {
    const result = filterTree(snapshot, "orders");
    expect(result).toHaveLength(1);
    expect(result[0]?.connection.id).toBe("1");
    expect(result[0]?.databases.map((d) => d.database.name)).toEqual(["shop"]);
    expect(result[0]?.databases[0]?.objects.map((o) => o.object.name)).toEqual(["orders"]);
  });

  it("matches case-insensitively at connection level", () => {
    const result = filterTree(snapshot, "remote");
    expect(result.map((c) => c.connection.id)).toEqual(["2"]);
    expect(result[0]?.databases).toEqual([]);
  });

  it("matches a database by name", () => {
    const result = filterTree(snapshot, "blog");
    expect(result[0]?.databases.map((d) => d.database.name)).toEqual(["blog"]);
  });

  it("surfaces tables through matching cached columns", () => {
    const result = filterTree(snapshot, "customer");
    const objects = result[0]?.databases[0]?.objects ?? [];
    expect(objects.map((o) => o.object.name)).toEqual(["customers", "orders"]);
    expect(objects[1]?.columns.map((c) => c.name)).toEqual(["Customer_id"]);
    expect(objects[0]?.columns).toEqual([]);
  });

  it("does not look into columns that are not cached", () => {
    expect(filterTree(snapshot, "nothing")).toEqual([]);
  });

  it("orders ties by name", () => {
    const result = filterTree(snapshot, "s");
    const names = result[0]?.databases[0]?.objects.map((o) => o.object.name);
    expect(names).toEqual(["customers", "invoices", "orders"]);
  });

  it("ranks exact before prefix before substring", () => {
    const ranked: TreeSnapshot = [
      {
        connection: connection("1", "c"),
        databases: [
          {
            database: { name: "d", isSystem: false },
            objects: [
              { object: table("d", "my_user"), columns: null },
              { object: table("d", "users"), columns: null },
              { object: table("d", "user"), columns: null },
            ],
          },
        ],
      },
    ];
    const names = filterTree(ranked, "user")[0]?.databases[0]?.objects.map((o) => o.object.name);
    expect(names).toEqual(["user", "users", "my_user"]);
  });
});
