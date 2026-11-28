import { afterEach, describe, expect, it } from "vitest";

import { registerEditorHandle, editorHandleCount } from "@/features/commands/editorHandles";
import type { CommandContext } from "@/features/commands/registry";
import { runCommand, setCommandContext } from "@/features/commands/runtime";
import { initialTabsState, tabsReducer, type TabsAction } from "@/features/workspace/tabs";

function makeContext(overrides: Partial<CommandContext> = {}) {
  const dispatched: TabsAction[] = [];
  const palettes: string[] = [];
  const ctx: CommandContext = {
    tabs: initialTabsState,
    connections: [],
    dispatchTab: (action) => dispatched.push(action),
    openPalette: (mode) => palettes.push(mode),
    openConnectionDialog: () => undefined,
    refreshConnection: () => undefined,
    disconnect: () => undefined,
    ...overrides,
  };
  return { ctx, dispatched, palettes };
}

afterEach(() => {
  setCommandContext(null);
});

describe("runCommand", () => {
  it("does nothing for Close Tab when there are no tabs", () => {
    const { ctx, dispatched } = makeContext();
    setCommandContext(ctx);
    runCommand("file.closeTab");
    expect(dispatched).toEqual([]);
  });

  it("closes the active tab", () => {
    const tabs = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const { ctx, dispatched } = makeContext({ tabs });
    setCommandContext(ctx);
    runCommand("file.closeTab");
    expect(dispatched).toEqual([{ type: "requestClose", id: "a" }]);
  });

  it("opens the palette in pickConnection mode without context", () => {
    const { ctx, palettes } = makeContext();
    setCommandContext(ctx);
    runCommand("file.newQuery");
    expect(palettes).toEqual(["pickConnection"]);
  });

  it("routes palette commands and tab navigation", () => {
    const tabs = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const { ctx, dispatched, palettes } = makeContext({ tabs });
    setCommandContext(ctx);
    runCommand("view.palette");
    runCommand("view.search");
    runCommand("window.goToTab9");
    expect(palettes).toEqual(["commands", "search"]);
    expect(dispatched).toEqual([{ type: "activateIndex", index: 8 }]);
  });

  it("runs query commands through the active editor handle", () => {
    const tabs = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const calls: string[] = [];
    const unregister = registerEditorHandle("a", {
      run: () => calls.push("run"),
      runAll: () => calls.push("runAll"),
      stop: () => calls.push("stop"),
      toggleHistory: () => calls.push("history"),
      isRunning: () => false,
      getText: () => "",
      save: () => calls.push("save"),
      saveAs: () => calls.push("saveAs"),
      rename: () => calls.push("rename"),
      requestDelete: () => calls.push("delete"),
    });
    const { ctx } = makeContext({ tabs });
    setCommandContext(ctx);
    runCommand("file.saveQuery");
    runCommand("file.saveQueryAs");
    runCommand("savedQuery.rename");
    runCommand("query.run");
    runCommand("query.runAll");
    runCommand("query.stop");
    runCommand("view.history");
    expect(calls).toEqual(["save", "saveAs", "run", "runAll", "history"]);
    unregister();
    expect(editorHandleCount()).toBe(0);
  });

  it("opens the structure of the active data tab and ignores sql tabs", () => {
    const orders = { database: "shop", schema: null, name: "orders" };
    const dataTabs = tabsReducer(initialTabsState, {
      type: "openData",
      id: "d",
      connectionId: "c1",
      object: orders,
    });
    const withData = makeContext({ tabs: dataTabs });
    setCommandContext(withData.ctx);
    runCommand("view.structure");
    expect(withData.dispatched).toHaveLength(1);
    expect(withData.dispatched[0]).toMatchObject({
      type: "openStructure",
      connectionId: "c1",
      object: orders,
    });
    const sqlTabs = tabsReducer(initialTabsState, {
      type: "openSql",
      id: "a",
      connectionId: "c1",
      database: null,
    });
    const withSql = makeContext({ tabs: sqlTabs });
    setCommandContext(withSql.ctx);
    runCommand("view.structure");
    expect(withSql.dispatched).toEqual([]);
  });

  it("runs per-connection commands", () => {
    const { ctx, dispatched } = makeContext({
      connections: [
        {
          id: "c1",
          name: "Local",
          engine: "mysql",
          host: "h",
          port: 1,
          username: "u",
          database: "d",
          sslMode: "disabled",
          trustServerCertificate: false,
          production: false,
        },
      ],
    });
    setCommandContext(ctx);
    runCommand("connection.newQuery:c1");
    expect(dispatched).toHaveLength(1);
    expect(dispatched[0]).toMatchObject({ type: "openSql", connectionId: "c1", database: "d" });
  });
});
