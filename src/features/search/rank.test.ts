import { describe, expect, it } from "vitest";

import type { ConnectionConfig, DbObject } from "@/types/ipc";

import {
  connectionItemId,
  databaseItemId,
  objectItemId,
  objectSecondary,
  rankConnections,
  rankDatabases,
} from "./rank";

function connection(id: string, name: string, host = "localhost"): ConnectionConfig {
  return {
    id,
    name,
    engine: "mysql",
    host,
    port: 3306,
    username: "u",
    database: null,
    sslMode: "disabled",
    trustServerCertificate: false,
    production: false,
  };
}

function db(name: string, connectionId = "c1") {
  return { connectionId, connectionName: "Main", name };
}

describe("rankConnections", () => {
  const all = [
    connection("1", "staging-orders"),
    connection("2", "orders"),
    connection("3", "orders-prod"),
    connection("4", "billing", "orders.example.com"),
    connection("5", "other"),
  ];

  it("ranks exact, prefix, substring and excludes non matches", () => {
    const ids = rankConnections(all, "orders").map((c) => c.id);
    expect(ids).toEqual(["2", "4", "3", "1"]);
  });

  it("returns every connection sorted by name for an empty term", () => {
    expect(rankConnections(all, "  ").map((c) => c.name)).toEqual([
      "billing",
      "orders",
      "orders-prod",
      "other",
      "staging-orders",
    ]);
  });

  it("breaks ties by name", () => {
    const ids = rankConnections([connection("a", "zeta-db"), connection("b", "alpha-db")], "db");
    expect(ids.map((c) => c.id)).toEqual(["b", "a"]);
  });
});

describe("rankDatabases", () => {
  it("ranks exact over prefix over substring and drops the rest", () => {
    const names = rankDatabases([db("my_shop"), db("shop_x"), db("shop"), db("other")], "shop").map(
      (e) => e.name,
    );
    expect(names).toEqual(["shop", "shop_x", "my_shop"]);
  });

  it("returns nothing for an empty term", () => {
    expect(rankDatabases([db("a")], "")).toEqual([]);
  });
});

describe("item ids", () => {
  const table: DbObject = { kind: "table", database: "shop", schema: "dbo", name: "orders" };

  it("derives stable unique ids", () => {
    const view: DbObject = { ...table, kind: "view" };
    const noSchema: DbObject = { ...table, schema: null };
    const ids = [
      objectItemId("c1", table),
      objectItemId("c1", view),
      objectItemId("c1", noSchema),
      objectItemId("c2", table),
      connectionItemId("c1"),
      databaseItemId(db("shop")),
    ];
    expect(new Set(ids).size).toBe(ids.length);
    expect(objectItemId("c1", table)).toBe(objectItemId("c1", { ...table }));
  });

  it("builds the secondary line", () => {
    expect(objectSecondary(table, "Main")).toBe("shop.dbo · Main");
    expect(objectSecondary({ ...table, schema: null }, "Main")).toBe("shop · Main");
  });
});
