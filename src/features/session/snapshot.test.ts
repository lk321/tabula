import { describe, expect, it } from "vitest";

import { tabsReducer, type TabsState } from "@/features/workspace/tabs";

import { getEditorText, pruneSession, seedSession, setEditorText } from "./sessionStore";
import { restoreFrom, snapshotFrom } from "./snapshot";

const object = { database: "app", schema: "public", name: "users" };

function sample(): TabsState {
  return {
    tabs: [
      {
        id: "s1",
        kind: "sql",
        title: "Query 3",
        connectionId: "c1",
        database: "app",
        savedQueryId: null,
        initialSql: "",
        dirty: true,
      },
      { id: "d1", kind: "data", title: "public.users", connectionId: "c1", object },
      {
        id: "t1",
        kind: "structure",
        title: "public.users · Structure",
        connectionId: "c2",
        object,
      },
    ],
    activeId: "d1",
    querySeq: 3,
    pendingCloseId: null,
  };
}

const texts = new Map([["s1", "select * from users"]]);
const history = new Map([["s1", true]]);

describe("session snapshot", () => {
  it("round-trips tabs, text, dirty flag, active tab and history flag", () => {
    const snapshot = snapshotFrom(sample(), texts, history);
    const restored = restoreFrom(structuredClone(snapshot), new Set(["c1", "c2"]));
    expect(restored.state.tabs).toHaveLength(3);
    expect(restored.state.activeId).toBe("d1");
    expect(restored.state.querySeq).toBe(3);
    expect(restored.texts.get("s1")).toBe("select * from users");
    expect(restored.historyOpen.get("s1")).toBe(true);
    const sql = restored.state.tabs[0];
    expect(sql.kind === "sql" && sql.dirty).toBe(true);
    expect(restored.state.tabs[1]).toEqual(sample().tabs[1]);
    expect(restored.state.tabs[2]).toEqual(sample().tabs[2]);
  });

  it("falls back to initialSql when the store has no text", () => {
    const state = tabsReducer(sample(), {
      type: "openSql",
      id: "n",
      connectionId: "c1",
      database: null,
      initialSql: "select 1",
    });
    const snapshot = snapshotFrom(state, new Map(), new Map());
    const last = snapshot.tabs.at(-1);
    expect(last?.kind === "sql" && last.text).toBe("select 1");
  });

  it("drops tabs of deleted connections and fixes the active tab", () => {
    const snapshot = snapshotFrom(sample(), texts, history);
    const restored = restoreFrom(snapshot, new Set(["c2"]));
    expect(restored.state.tabs.map((tab) => tab.id)).toEqual(["t1"]);
    expect(restored.state.activeId).toBe("t1");
    expect(restored.texts.size).toBe(0);
    expect(restored.historyOpen.size).toBe(0);
  });

  it("returns an empty state when every connection is gone", () => {
    const restored = restoreFrom(snapshotFrom(sample(), texts, history), new Set());
    expect(restored.state.tabs).toEqual([]);
    expect(restored.state.activeId).toBeNull();
  });

  it("ignores unknown versions", () => {
    const snapshot = { ...snapshotFrom(sample(), texts, history), version: 2 };
    const restored = restoreFrom(snapshot, new Set(["c1", "c2"]));
    expect(restored.state.tabs).toEqual([]);
    expect(restored.state.querySeq).toBe(0);
  });

  it.each([null, undefined, 5, "x", [], {}, { version: 1 }, { version: 1, tabs: "no" }])(
    "treats malformed input %j as empty",
    (input) => {
      const restored = restoreFrom(input, new Set(["c1"]));
      expect(restored.state.tabs).toEqual([]);
      expect(restored.state.activeId).toBeNull();
    },
  );

  it("skips malformed and unknown-kind tabs but keeps valid ones", () => {
    const input = {
      version: 1,
      activeId: "ghost",
      tabs: [
        null,
        { id: "x", kind: "chart", connectionId: "c1" },
        { id: "y", kind: "sql", connectionId: "c1" },
        { id: "z", kind: "data", connectionId: "c1", object: { name: 1 } },
        { id: "d1", kind: "data", connectionId: "c1", object },
        { id: "d1", kind: "data", connectionId: "c1", object },
      ],
    };
    const restored = restoreFrom(input, new Set(["c1"]));
    expect(restored.state.tabs.map((tab) => tab.id)).toEqual(["d1"]);
    expect(restored.state.activeId).toBe("d1");
  });

  it("keeps new query titles from colliding after restore", () => {
    const restored = restoreFrom(snapshotFrom(sample(), texts, history), new Set(["c1", "c2"]));
    const next = tabsReducer(restored.state, {
      type: "openSql",
      id: "n",
      connectionId: "c1",
      database: null,
    });
    expect(next.tabs.at(-1)?.title).toBe("Query 4");
  });

  it("keeps the saved-query binding and uses the saved sql as baseline", () => {
    const state: TabsState = {
      tabs: [
        {
          id: "s1",
          kind: "sql",
          title: "Report",
          connectionId: "c1",
          database: null,
          savedQueryId: "q1",
          initialSql: "select 1",
          dirty: true,
        },
      ],
      activeId: "s1",
      querySeq: 0,
      pendingCloseId: null,
    };
    const snapshot = snapshotFrom(state, new Map([["s1", "select 2"]]), new Map());
    const bound = restoreFrom(snapshot, new Set(["c1"]), new Map([["q1", "select 1"]]));
    const tab = bound.state.tabs[0];
    expect(tab.kind === "sql" && tab.savedQueryId).toBe("q1");
    expect(tab.kind === "sql" && tab.initialSql).toBe("select 1");
    expect(bound.texts.get("s1")).toBe("select 2");
    const unbound = restoreFrom(snapshot, new Set(["c1"]), new Map());
    const detached = unbound.state.tabs[0];
    expect(detached.kind === "sql" && detached.savedQueryId).toBeNull();
  });
});

describe("session store", () => {
  it("removes entries of closed tabs", () => {
    seedSession(new Map(), new Map());
    setEditorText("a", "one");
    setEditorText("b", "two");
    pruneSession(new Set(["a"]));
    expect(getEditorText("a")).toBe("one");
    expect(getEditorText("b")).toBeUndefined();
  });
});
