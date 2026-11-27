import { describe, expect, it } from "vitest";

import { resolveNewQuery } from "@/features/commands/newQuery";
import { initialTabsState, tabsReducer } from "@/features/workspace/tabs";
import type { ConnectionConfig } from "@/types/ipc";

function connection(id: string, database: string | null): ConnectionConfig {
  return {
    id,
    name: id,
    engine: "mysql",
    host: "localhost",
    port: 3306,
    username: "root",
    database,
    sslMode: "disabled",
    trustServerCertificate: false,
    production: false,
  };
}

describe("resolveNewQuery", () => {
  it("uses the active tab connection and database", () => {
    const tabs = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c2",
      database: "shop",
    });
    expect(resolveNewQuery(tabs, [connection("c1", null), connection("c2", null)])).toEqual({
      kind: "open",
      connectionId: "c2",
      database: "shop",
    });
  });

  it("uses the database of an active data tab", () => {
    const tabs = tabsReducer(initialTabsState, {
      type: "openData",
      id: "a",
      connectionId: "c1",
      object: { database: "shop", schema: null, name: "orders" },
    });
    expect(resolveNewQuery(tabs, [])).toEqual({
      kind: "open",
      connectionId: "c1",
      database: "shop",
    });
  });

  it("uses the only connection when there are no tabs", () => {
    expect(resolveNewQuery(initialTabsState, [connection("c1", "main")])).toEqual({
      kind: "open",
      connectionId: "c1",
      database: "main",
    });
  });

  it("asks to pick a connection when there is no context", () => {
    expect(resolveNewQuery(initialTabsState, [])).toEqual({ kind: "pick" });
    expect(
      resolveNewQuery(initialTabsState, [connection("c1", null), connection("c2", null)]),
    ).toEqual({ kind: "pick" });
  });
});
