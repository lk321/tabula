import type { Dispatch } from "react";

import type { PaletteMode } from "@/features/search/paletteState";
import {
  openSqlTab,
  openStructureTab,
  type TabsAction,
  type TabsState,
  type WorkspaceTab,
} from "@/features/workspace/tabs";
import { checkForUpdates } from "@/features/updates/checkForUpdates";
import type { ConnectionConfig } from "@/types/ipc";

import { getTxHandle } from "@/features/transactions/txHandles";

import { getEditorHandle, type EditorHandle } from "./editorHandles";
import { resolveNewQuery } from "./newQuery";
import { isMac } from "./platform";
import { formatShortcut, shortcutKeys, type Shortcut } from "./shortcut";
import { runUiAction } from "./uiActions";

export type MenuId = "app" | "file" | "view" | "query" | "window";

export interface MenuPlacement {
  submenu: MenuId;
  order: number;
  separatorBefore?: boolean;
}

export interface CommandContext {
  tabs: TabsState;
  connections: readonly ConnectionConfig[];
  dispatchTab: Dispatch<TabsAction>;
  openPalette: (mode: PaletteMode) => void;
  openConnectionDialog: (connection: ConnectionConfig | null) => void;
  refreshConnection: (connectionId: string) => void;
  disconnect: (connectionId: string) => void;
}

export interface Command {
  id: string;
  title: string;
  group: string;
  shortcut?: Shortcut;
  extraShortcuts?: Shortcut[];
  editorScoped?: boolean;
  menu?: MenuPlacement;
  enabled: (ctx: CommandContext) => boolean;
  run: (ctx: CommandContext) => void;
}

function activeTab(ctx: CommandContext): WorkspaceTab | undefined {
  return ctx.tabs.tabs.find((tab) => tab.id === ctx.tabs.activeId);
}

function activeHandle(ctx: CommandContext): EditorHandle | undefined {
  const tab = activeTab(ctx);
  return tab?.kind === "sql" ? getEditorHandle(tab.id) : undefined;
}

function canEndTransaction(ctx: CommandContext): boolean {
  const tab = activeTab(ctx);
  return tab?.kind === "sql" && getTxHandle(tab.id)?.canEnd() === true;
}

function always(): boolean {
  return true;
}

function hasTabs(ctx: CommandContext): boolean {
  return ctx.tabs.tabs.length > 0;
}

function hasSavedQuery(ctx: CommandContext): boolean {
  const tab = activeTab(ctx);
  return tab?.kind === "sql" && tab.savedQueryId !== null && getEditorHandle(tab.id) !== undefined;
}

function hasObjectTab(ctx: CommandContext): boolean {
  const tab = activeTab(ctx);
  return tab?.kind === "data" || tab?.kind === "structure";
}

function viewStructure(ctx: CommandContext): void {
  const tab = activeTab(ctx);
  if (tab?.kind === "data" || tab?.kind === "structure") {
    ctx.dispatchTab(openStructureTab(tab.connectionId, tab.object));
  }
}

function newQuery(ctx: CommandContext): void {
  const target = resolveNewQuery(ctx.tabs, ctx.connections);
  if (target.kind === "open") ctx.dispatchTab(openSqlTab(target.connectionId, target.database));
  else ctx.openPalette("pickConnection");
}

const goToTabCommands: Command[] = Array.from({ length: 9 }, (_, index) => ({
  id: `window.goToTab${String(index + 1)}`,
  title: `Go to Tab ${String(index + 1)}`,
  group: "Window",
  shortcut: { key: String(index + 1), mod: true },
  enabled: hasTabs,
  run: (ctx) => {
    ctx.dispatchTab({ type: "activateIndex", index });
  },
}));

export const staticCommands: Command[] = [
  {
    id: "app.checkForUpdates",
    title: "Check for Updates…",
    group: "App",
    menu: { submenu: "app", order: 10 },
    enabled: always,
    run: () => {
      void checkForUpdates({ silent: false });
    },
  },
  {
    id: "file.newQuery",
    title: "New Query",
    group: "File",
    shortcut: { key: "t", mod: true },
    menu: { submenu: "file", order: 10 },
    enabled: always,
    run: newQuery,
  },
  {
    id: "file.newConnection",
    title: "New Connection",
    group: "File",
    shortcut: { key: "n", mod: true },
    menu: { submenu: "file", order: 20 },
    enabled: always,
    run: (ctx) => {
      ctx.openConnectionDialog(null);
    },
  },
  {
    id: "file.closeTab",
    title: "Close Tab",
    group: "File",
    shortcut: { key: "w", mod: true },
    menu: { submenu: "file", order: 50, separatorBefore: true },
    enabled: hasTabs,
    run: (ctx) => {
      if (ctx.tabs.activeId !== null) {
        ctx.dispatchTab({ type: "requestClose", id: ctx.tabs.activeId });
      }
    },
  },
  {
    id: "file.saveQuery",
    title: "Save Query",
    group: "File",
    shortcut: { key: "s", mod: true },
    menu: { submenu: "file", order: 30, separatorBefore: true },
    enabled: (ctx) => activeHandle(ctx) !== undefined,
    run: (ctx) => {
      activeHandle(ctx)?.save();
    },
  },
  {
    id: "file.saveQueryAs",
    title: "Save Query As…",
    group: "File",
    shortcut: { key: "s", mod: true, shift: true },
    menu: { submenu: "file", order: 40 },
    enabled: (ctx) => activeHandle(ctx) !== undefined,
    run: (ctx) => {
      activeHandle(ctx)?.saveAs();
    },
  },
  {
    id: "savedQuery.rename",
    title: "Rename Saved Query…",
    group: "File",
    enabled: hasSavedQuery,
    run: (ctx) => {
      activeHandle(ctx)?.rename();
    },
  },
  {
    id: "savedQuery.delete",
    title: "Delete Saved Query…",
    group: "File",
    enabled: hasSavedQuery,
    run: (ctx) => {
      activeHandle(ctx)?.requestDelete();
    },
  },
  {
    id: "view.palette",
    title: "Command Palette",
    group: "View",
    shortcut: { key: "p", mod: true, shift: true },
    menu: { submenu: "view", order: 10 },
    enabled: always,
    run: (ctx) => {
      ctx.openPalette("commands");
    },
  },
  {
    id: "view.search",
    title: "Search Objects",
    group: "View",
    shortcut: { key: "p", mod: true },
    extraShortcuts: [{ key: "k", mod: true }],
    menu: { submenu: "view", order: 20 },
    enabled: always,
    run: (ctx) => {
      ctx.openPalette("search");
    },
  },
  {
    id: "view.toggleSidebar",
    title: "Toggle Sidebar",
    group: "View",
    shortcut: { key: "b", mod: true },
    menu: { submenu: "view", order: 30, separatorBefore: true },
    enabled: always,
    run: () => {
      runUiAction("toggleSidebar");
    },
  },
  {
    id: "view.focusFilter",
    title: "Focus Sidebar Filter",
    group: "View",
    menu: { submenu: "view", order: 40 },
    enabled: always,
    run: () => {
      runUiAction("expandSidebar");
      runUiAction("focusFilter");
    },
  },
  {
    id: "view.collapseAll",
    title: "Collapse All",
    group: "View",
    menu: { submenu: "view", order: 50 },
    enabled: always,
    run: () => {
      runUiAction("collapseAll");
    },
  },
  {
    id: "query.run",
    title: "Run Statement",
    group: "Query",
    shortcut: { key: "Enter", mod: true },
    editorScoped: true,
    menu: { submenu: "query", order: 10 },
    enabled: (ctx) => activeHandle(ctx) !== undefined,
    run: (ctx) => {
      activeHandle(ctx)?.run();
    },
  },
  {
    id: "query.runAll",
    title: "Run All",
    group: "Query",
    shortcut: { key: "Enter", mod: true, shift: true },
    editorScoped: true,
    menu: { submenu: "query", order: 20 },
    enabled: (ctx) => activeHandle(ctx) !== undefined,
    run: (ctx) => {
      activeHandle(ctx)?.runAll();
    },
  },
  {
    id: "query.stop",
    title: "Stop",
    group: "Query",
    shortcut: { key: ".", mod: true },
    editorScoped: true,
    menu: { submenu: "query", order: 30 },
    enabled: (ctx) => activeHandle(ctx)?.isRunning() === true,
    run: (ctx) => {
      activeHandle(ctx)?.stop();
    },
  },
  {
    id: "tx.commit",
    title: "Commit Transaction",
    group: "Query",
    shortcut: { key: "c", mod: true, shift: true },
    enabled: (ctx) => canEndTransaction(ctx),
    run: (ctx) => {
      const tab = activeTab(ctx);
      if (tab) getTxHandle(tab.id)?.commit();
    },
  },
  {
    id: "tx.rollback",
    title: "Rollback Transaction",
    group: "Query",
    shortcut: { key: "r", mod: true, shift: true },
    enabled: (ctx) => canEndTransaction(ctx),
    run: (ctx) => {
      const tab = activeTab(ctx);
      if (tab) getTxHandle(tab.id)?.rollback();
    },
  },
  {
    id: "view.structure",
    title: "View Structure",
    group: "View",
    menu: { submenu: "view", order: 36 },
    enabled: hasObjectTab,
    run: viewStructure,
  },
  {
    id: "view.history",
    title: "Show Query History",
    group: "View",
    shortcut: { key: "y", mod: true },
    menu: { submenu: "view", order: 35 },
    enabled: (ctx) => activeHandle(ctx) !== undefined,
    run: (ctx) => {
      activeHandle(ctx)?.toggleHistory();
    },
  },
  {
    id: "query.refreshConnection",
    title: "Refresh Connection",
    group: "Query",
    menu: { submenu: "query", order: 40, separatorBefore: true },
    enabled: (ctx) => activeTab(ctx) !== undefined,
    run: (ctx) => {
      const tab = activeTab(ctx);
      if (tab) ctx.refreshConnection(tab.connectionId);
    },
  },
  {
    id: "window.nextTab",
    title: "Next Tab",
    group: "Window",
    shortcut: { key: "Tab", ctrl: true },
    menu: { submenu: "window", order: 10 },
    enabled: hasTabs,
    run: (ctx) => {
      ctx.dispatchTab({ type: "next" });
    },
  },
  {
    id: "window.prevTab",
    title: "Previous Tab",
    group: "Window",
    shortcut: { key: "Tab", ctrl: true, shift: true },
    menu: { submenu: "window", order: 20 },
    enabled: hasTabs,
    run: (ctx) => {
      ctx.dispatchTab({ type: "prev" });
    },
  },
  ...goToTabCommands,
];

export function connectionCommands(connections: readonly ConnectionConfig[]): Command[] {
  return connections.flatMap((connection) => [
    {
      id: `connection.newQuery:${connection.id}`,
      title: `New Query on ${connection.name}`,
      group: "Connections",
      enabled: always,
      run: (ctx: CommandContext) => {
        ctx.dispatchTab(openSqlTab(connection.id, connection.database));
      },
    },
    {
      id: `connection.disconnect:${connection.id}`,
      title: `Disconnect ${connection.name}`,
      group: "Connections",
      enabled: always,
      run: (ctx: CommandContext) => {
        ctx.disconnect(connection.id);
      },
    },
    {
      id: `connection.edit:${connection.id}`,
      title: `Edit Connection ${connection.name}`,
      group: "Connections",
      enabled: always,
      run: (ctx: CommandContext) => {
        ctx.openConnectionDialog(connection);
      },
    },
  ]);
}

export function commandsFor(ctx: CommandContext): Command[] {
  return [...staticCommands, ...connectionCommands(ctx.connections)];
}

export function findStaticCommand(id: string): Command | undefined {
  return staticCommands.find((command) => command.id === id);
}

export function shortcutLabel(id: string): string {
  const shortcut = findStaticCommand(id)?.shortcut;
  return shortcut ? formatShortcut(shortcut, isMac) : "";
}

export function commandKeys(id: string): string[] {
  const shortcut = findStaticCommand(id)?.shortcut;
  return shortcut ? shortcutKeys(shortcut, isMac) : [];
}
