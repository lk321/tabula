import { describe, expect, it } from "vitest";

import {
  closeDecision,
  initialTabsState,
  isDirty,
  openTransactionCount,
  tabsReducer,
  type TabsState,
} from "@/features/workspace/tabs";
import type { SavedQuery } from "@/types/ipc";

const orders = { database: "shop", schema: null, name: "orders" };

function open(state: TabsState, id: string): TabsState {
  return tabsReducer(state, { type: "openData", id, connectionId: "c1", object: orders });
}

describe("tabsReducer", () => {
  it("opens a structure tab and activates it again instead of duplicating", () => {
    const withData = open(initialTabsState, "d");
    const first = tabsReducer(withData, {
      type: "openStructure",
      id: "s1",
      connectionId: "c1",
      object: orders,
    });
    expect(first.tabs).toHaveLength(2);
    expect(first.tabs[1]).toMatchObject({
      kind: "structure",
      title: "orders · Structure",
      connectionId: "c1",
    });
    const other = tabsReducer(first, { type: "activate", id: "d" });
    const again = tabsReducer(other, {
      type: "openStructure",
      id: "s2",
      connectionId: "c1",
      object: orders,
    });
    expect(again.tabs).toHaveLength(2);
    expect(again.activeId).toBe("s1");
    const otherConnection = tabsReducer(again, {
      type: "openStructure",
      id: "s3",
      connectionId: "c2",
      object: orders,
    });
    expect(otherConnection.tabs).toHaveLength(3);
  });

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

  it("opens a query tab with initial SQL that is not bound to a saved query", () => {
    const state = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: "shop",
      initialSql: "SELECT 1",
    });
    expect(state.tabs[0]).toMatchObject({
      initialSql: "SELECT 1",
      savedQueryId: null,
      database: "shop",
      dirty: true,
    });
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

function withTabs(count: number, activeId: string | null): TabsState {
  let state = initialTabsState;
  for (let i = 1; i <= count; i++) {
    state = tabsReducer(state, {
      type: "openSql",
      id: `t${String(i)}`,
      connectionId: "c1",
      database: null,
    });
  }
  return { ...state, activeId };
}

describe("tabsReducer navigation", () => {
  it("moves to the next tab and wraps around", () => {
    expect(tabsReducer(withTabs(3, "t1"), { type: "next" }).activeId).toBe("t2");
    expect(tabsReducer(withTabs(3, "t3"), { type: "next" }).activeId).toBe("t1");
  });

  it("moves to the previous tab and wraps around", () => {
    expect(tabsReducer(withTabs(3, "t2"), { type: "prev" }).activeId).toBe("t1");
    expect(tabsReducer(withTabs(3, "t1"), { type: "prev" }).activeId).toBe("t3");
  });

  it("leaves empty tabs unchanged", () => {
    expect(tabsReducer(initialTabsState, { type: "next" })).toBe(initialTabsState);
    expect(tabsReducer(initialTabsState, { type: "prev" })).toBe(initialTabsState);
    expect(tabsReducer(initialTabsState, { type: "activateIndex", index: 0 })).toBe(
      initialTabsState,
    );
  });

  it("activates by index and clamps beyond the length", () => {
    const state = withTabs(3, "t1");
    expect(tabsReducer(state, { type: "activateIndex", index: 1 }).activeId).toBe("t2");
    expect(tabsReducer(state, { type: "activateIndex", index: 5 }).activeId).toBe("t3");
  });

  it("treats index 8 as the last tab", () => {
    const state = withTabs(12, "t1");
    expect(tabsReducer(state, { type: "activateIndex", index: 8 }).activeId).toBe("t12");
    expect(tabsReducer(withTabs(3, "t1"), { type: "activateIndex", index: 8 }).activeId).toBe("t3");
  });

  it("ignores negative indexes", () => {
    const state = withTabs(2, "t1");
    expect(tabsReducer(state, { type: "activateIndex", index: -1 })).toBe(state);
  });
});

const saved: SavedQuery = {
  id: "s1",
  connectionId: "c1",
  database: "shop",
  name: "Orders",
  sql: "select 1",
  updatedAt: "2026-01-01T00:00:00Z",
};

function openSaved(state: TabsState, id: string, query: SavedQuery = saved): TabsState {
  return tabsReducer(state, { type: "openSaved", id, saved: query });
}

function sqlTab(state: TabsState, id: string) {
  const tab = state.tabs.find((candidate) => candidate.id === id);
  if (tab?.kind !== "sql") throw new Error("missing sql tab");
  return tab;
}

describe("isDirty", () => {
  it("compares saved tabs with the saved sql", () => {
    expect(isDirty("select 1", "select 1")).toBe(false);
    expect(isDirty("select 1 ", "select 1")).toBe(true);
    expect(isDirty("", "select 1")).toBe(true);
    expect(isDirty("", "")).toBe(false);
  });

  it("treats unsaved tabs as dirty only when they hold text", () => {
    expect(isDirty("", null)).toBe(false);
    expect(isDirty("  \n ", null)).toBe(false);
    expect(isDirty("select 1", null)).toBe(true);
  });
});

describe("closeDecision", () => {
  it("asks for confirmation only for dirty sql tabs", () => {
    const clean = openSaved(initialTabsState, "a");
    expect(closeDecision(sqlTab(clean, "a"))).toBe("close");
    const dirty = tabsReducer(clean, { type: "setDirty", tabId: "a", dirty: true });
    expect(closeDecision(sqlTab(dirty, "a"))).toBe("confirm");
    expect(closeDecision(open(initialTabsState, "d").tabs[0])).toBe("close");
    expect(closeDecision(undefined)).toBe("close");
  });
});

describe("tabsReducer saved queries", () => {
  it("opens a saved query with its sql and activates an existing tab", () => {
    const first = openSaved(initialTabsState, "a");
    expect(sqlTab(first, "a")).toMatchObject({
      title: "Orders",
      savedQueryId: "s1",
      initialSql: "select 1",
      dirty: false,
      database: "shop",
    });
    const other = tabsReducer(first, {
      type: "openSql",
      id: "b",
      connectionId: "c1",
      database: null,
    });
    const again = openSaved(other, "c");
    expect(again.tabs).toHaveLength(2);
    expect(again.activeId).toBe("a");
  });

  it("binds a tab on save and save as", () => {
    const start = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const bound = tabsReducer(start, { type: "bindSaved", tabId: "a", saved, dirty: false });
    expect(sqlTab(bound, "a")).toMatchObject({
      savedQueryId: "s1",
      title: "Orders",
      initialSql: "select 1",
      dirty: false,
    });
    const copy = { ...saved, id: "s2", name: "Orders copy", sql: "select 2" };
    const rebound = tabsReducer(bound, { type: "bindSaved", tabId: "a", saved: copy, dirty: true });
    expect(sqlTab(rebound, "a")).toMatchObject({
      savedQueryId: "s2",
      title: "Orders copy",
      initialSql: "select 2",
      dirty: true,
    });
  });

  it("renames every tab bound to the saved query", () => {
    const state = openSaved(initialTabsState, "a");
    const renamed = tabsReducer(state, {
      type: "renameSaved",
      savedQueryId: "s1",
      name: "Big orders",
    });
    expect(sqlTab(renamed, "a").title).toBe("Big orders");
  });

  it("detaches a deleted saved query keeping the tab and numbering it", () => {
    const state = openSaved(initialTabsState, "a");
    const detached = tabsReducer(state, {
      type: "detachSaved",
      savedQueryId: "s1",
      dirtyByTab: { a: true },
    });
    expect(sqlTab(detached, "a")).toMatchObject({
      savedQueryId: null,
      title: "Query 1",
      dirty: true,
    });
    expect(detached.querySeq).toBe(1);
    const fallback = tabsReducer(state, {
      type: "detachSaved",
      savedQueryId: "s1",
      dirtyByTab: {},
    });
    expect(sqlTab(fallback, "a").dirty).toBe(true);
  });

  it("only changes state when the dirty flag flips", () => {
    const state = openSaved(initialTabsState, "a");
    expect(tabsReducer(state, { type: "setDirty", tabId: "a", dirty: false })).toBe(state);
    const dirty = tabsReducer(state, { type: "setDirty", tabId: "a", dirty: true });
    expect(dirty).not.toBe(state);
    expect(tabsReducer(dirty, { type: "setDirty", tabId: "a", dirty: true })).toBe(dirty);
  });

  it("closes clean tabs at once and holds dirty ones for confirmation", () => {
    const clean = openSaved(initialTabsState, "a");
    expect(tabsReducer(clean, { type: "requestClose", id: "a" }).tabs).toHaveLength(0);
    const dirty = tabsReducer(clean, { type: "setDirty", tabId: "a", dirty: true });
    const pending = tabsReducer(dirty, { type: "requestClose", id: "a" });
    expect(pending.tabs).toHaveLength(1);
    expect(pending.pendingCloseId).toBe("a");
    expect(tabsReducer(pending, { type: "cancelClose" }).pendingCloseId).toBeNull();
    const closed = tabsReducer(pending, { type: "close", id: "a" });
    expect(closed.tabs).toHaveLength(0);
    expect(closed.pendingCloseId).toBeNull();
  });

  it("holds data tabs with pending edits for confirmation", () => {
    const opened = tabsReducer(initialTabsState, {
      type: "openData",
      id: "d",
      connectionId: "c1",
      object: orders,
    });
    expect(tabsReducer(opened, { type: "requestClose", id: "d" }).tabs).toHaveLength(0);
    const dirty = tabsReducer(opened, { type: "setDirty", tabId: "d", dirty: true });
    expect(tabsReducer(dirty, { type: "setDirty", tabId: "d", dirty: true })).toBe(dirty);
    const pending = tabsReducer(dirty, { type: "requestClose", id: "d" });
    expect(pending.tabs).toHaveLength(1);
    expect(pending.pendingCloseId).toBe("d");
    const clean = tabsReducer(dirty, { type: "setDirty", tabId: "d", dirty: false });
    expect(tabsReducer(clean, { type: "requestClose", id: "d" }).tabs).toHaveLength(0);
  });
});

describe("transactions in tabs", () => {
  const info = { id: "t1", state: "open" as const, statements: 2 };

  function withTransaction() {
    const base = openSaved(initialTabsState, "a");
    return tabsReducer(base, { type: "tx", tabId: "a", action: { type: "began", info } });
  }

  it("tracks the transaction of a sql tab and counts it per connection", () => {
    const state = withTransaction();
    expect(sqlTab(state, "a").tx).toEqual({ manual: true, info });
    expect(openTransactionCount(state, sqlTab(state, "a").connectionId)).toBe(1);
    expect(openTransactionCount(state, "other")).toBe(0);
  });

  it("asks about the open transaction before closing the tab", () => {
    const state = withTransaction();
    expect(closeDecision(sqlTab(state, "a"))).toBe("transaction");
    const requested = tabsReducer(state, { type: "requestClose", id: "a" });
    expect(requested.pendingCloseId).toBe("a");
    expect(requested.tabs).toHaveLength(1);
  });

  it("closes once the transaction has ended", () => {
    const ended = tabsReducer(withTransaction(), {
      type: "tx",
      tabId: "a",
      action: { type: "ended" },
    });
    expect(tabsReducer(ended, { type: "requestClose", id: "a" }).tabs).toHaveLength(0);
  });

  it("ignores transaction actions for data tabs", () => {
    const state = open(initialTabsState, "d");
    expect(tabsReducer(state, { type: "tx", tabId: "d", action: { type: "setManual" } })).toBe(
      state,
    );
  });
});
