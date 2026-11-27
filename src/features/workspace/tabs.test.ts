import { describe, expect, it } from "vitest";

import { initialTabsState, tabsReducer, type TabsState } from "@/features/workspace/tabs";

const orders = { database: "shop", schema: null, name: "orders" };

function open(state: TabsState, id: string): TabsState {
  return tabsReducer(state, { type: "openData", id, connectionId: "c1", object: orders });
}

describe("tabsReducer", () => {
  it("numbers query tabs and activates the new one", () => {
    const one = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const two = tabsReducer(one, { type: "openSql", id: "b", connectionId: "c1", database: "x" });
    expect(two.tabs.map((tab) => tab.title)).toEqual(["Query 1", "Query 2"]);
    expect(two.activeId).toBe("b");
  });

  it("reuses an open data tab for the same object", () => {
    const first = open(initialTabsState, "a");
    const second = open(first, "b");
    expect(second.tabs).toHaveLength(1);
    expect(second.activeId).toBe("a");
  });

  it("activates the last remaining tab when the active one closes", () => {
    const state = tabsReducer(open(initialTabsState, "a"), {
      type: "openSql",
      id: "b",
      connectionId: "c2",
      database: null,
    });
    const closed = tabsReducer(state, { type: "close", id: "b" });
    expect(closed.activeId).toBe("a");
    const none = tabsReducer(closed, { type: "closeConnection", connectionId: "c1" });
    expect(none).toEqual({ ...none, tabs: [], activeId: null });
  });
});
