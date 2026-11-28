import { createContext, use, type Dispatch } from "react";

import {
  closeDecisionFor,
  txReducer,
  type TabCloseDecision,
  type TabTx,
  type TxAction,
} from "@/features/transactions/txState";
import type { ObjectRef, SavedQuery } from "@/types/ipc";

export interface SqlEditorTabState {
  id: string;
  kind: "sql";
  title: string;
  connectionId: string;
  database: string | null;
  savedQueryId: string | null;
  initialSql: string;
  dirty: boolean;
  tx?: TabTx;
}

export interface DataViewTabState {
  id: string;
  kind: "data";
  title: string;
  connectionId: string;
  object: ObjectRef;
  dirty?: boolean;
}

export interface StructureTabState {
  id: string;
  kind: "structure";
  title: string;
  connectionId: string;
  object: ObjectRef;
}

export type WorkspaceTab = SqlEditorTabState | DataViewTabState | StructureTabState;

export interface TabsState {
  tabs: WorkspaceTab[];
  activeId: string | null;
  querySeq: number;
  pendingCloseId: string | null;
}

export type TabsAction =
  | {
      type: "openSql";
      id: string;
      connectionId: string;
      database: string | null;
      initialSql?: string;
    }
  | { type: "openData"; id: string; connectionId: string; object: ObjectRef }
  | { type: "openStructure"; id: string; connectionId: string; object: ObjectRef }
  | { type: "openSaved"; id: string; saved: SavedQuery }
  | { type: "bindSaved"; tabId: string; saved: SavedQuery; dirty: boolean }
  | { type: "renameSaved"; savedQueryId: string; name: string }
  | { type: "detachSaved"; savedQueryId: string; dirtyByTab: Record<string, boolean> }
  | { type: "setDirty"; tabId: string; dirty: boolean }
  | { type: "tx"; tabId: string; action: TxAction }
  | { type: "requestClose"; id: string }
  | { type: "cancelClose" }
  | { type: "close"; id: string }
  | { type: "activate"; id: string }
  | { type: "closeConnection"; connectionId: string }
  | { type: "next" }
  | { type: "prev" }
  | { type: "activateIndex"; index: number };

export const LAST_TAB_INDEX = 8;

export const initialTabsState: TabsState = {
  tabs: [],
  activeId: null,
  querySeq: 0,
  pendingCloseId: null,
};

export function isDirty(text: string, savedSql: string | null): boolean {
  return savedSql === null ? text.trim() !== "" : text !== savedSql;
}

export function closeDecision(tab: WorkspaceTab | undefined): TabCloseDecision {
  if (tab?.kind === "data") return tab.dirty === true ? "confirm" : "close";
  return closeDecisionFor(tab?.kind === "sql" ? tab : null);
}

function mapSqlTabs(
  state: TabsState,
  update: (tab: SqlEditorTabState) => SqlEditorTabState,
): TabsState {
  return {
    ...state,
    tabs: state.tabs.map((tab) => (tab.kind === "sql" ? update(tab) : tab)),
  };
}

export function objectLabel(object: ObjectRef): string {
  return object.schema ? `${object.schema}.${object.name}` : object.name;
}

function sameObject(a: ObjectRef, b: ObjectRef): boolean {
  return a.database === b.database && a.schema === b.schema && a.name === b.name;
}

function withoutTabs(state: TabsState, keep: (tab: WorkspaceTab) => boolean): TabsState {
  const tabs = state.tabs.filter(keep);
  const activeStillOpen = tabs.some((tab) => tab.id === state.activeId);
  return {
    ...state,
    tabs,
    activeId: activeStillOpen ? state.activeId : (tabs.at(-1)?.id ?? null),
    pendingCloseId: tabs.some((tab) => tab.id === state.pendingCloseId)
      ? state.pendingCloseId
      : null,
  };
}

function stepActive(state: TabsState, step: 1 | -1): TabsState {
  const count = state.tabs.length;
  if (count === 0) return state;
  const current = state.tabs.findIndex((tab) => tab.id === state.activeId);
  const target = current === -1 ? (step === 1 ? 0 : count - 1) : (current + step + count) % count;
  return { ...state, activeId: state.tabs[target].id };
}

export function tabsReducer(state: TabsState, action: TabsAction): TabsState {
  switch (action.type) {
    case "openSql": {
      const querySeq = state.querySeq + 1;
      const initialSql = action.initialSql ?? "";
      const tab: SqlEditorTabState = {
        id: action.id,
        kind: "sql",
        title: `Query ${String(querySeq)}`,
        connectionId: action.connectionId,
        database: action.database,
        savedQueryId: null,
        initialSql,
        dirty: initialSql.trim() !== "",
      };
      return { ...state, tabs: [...state.tabs, tab], activeId: tab.id, querySeq };
    }
    case "openSaved": {
      const existing = state.tabs.find(
        (tab) => tab.kind === "sql" && tab.savedQueryId === action.saved.id,
      );
      if (existing) return { ...state, activeId: existing.id };
      const tab: SqlEditorTabState = {
        id: action.id,
        kind: "sql",
        title: action.saved.name,
        connectionId: action.saved.connectionId,
        database: action.saved.database,
        savedQueryId: action.saved.id,
        initialSql: action.saved.sql,
        dirty: false,
      };
      return { ...state, tabs: [...state.tabs, tab], activeId: tab.id };
    }
    case "bindSaved":
      return mapSqlTabs(state, (tab) =>
        tab.id === action.tabId
          ? {
              ...tab,
              savedQueryId: action.saved.id,
              title: action.saved.name,
              initialSql: action.saved.sql,
              dirty: action.dirty,
            }
          : tab,
      );
    case "renameSaved":
      return mapSqlTabs(state, (tab) =>
        tab.savedQueryId === action.savedQueryId ? { ...tab, title: action.name } : tab,
      );
    case "detachSaved": {
      let querySeq = state.querySeq;
      const next = mapSqlTabs(state, (tab) => {
        if (tab.savedQueryId !== action.savedQueryId) return tab;
        querySeq += 1;
        return {
          ...tab,
          savedQueryId: null,
          title: `Query ${String(querySeq)}`,
          dirty: action.dirtyByTab[tab.id] ?? tab.initialSql.trim() !== "",
        };
      });
      return { ...next, querySeq };
    }
    case "setDirty": {
      const target = state.tabs.find((tab) => tab.id === action.tabId);
      if (!target || target.kind === "structure" || (target.dirty ?? false) === action.dirty) {
        return state;
      }
      return {
        ...state,
        tabs: state.tabs.map((tab) =>
          tab.id === action.tabId && tab.kind !== "structure"
            ? { ...tab, dirty: action.dirty }
            : tab,
        ),
      };
    }
    case "tx": {
      const target = state.tabs.find((tab) => tab.id === action.tabId);
      if (target?.kind !== "sql") return state;
      const tx = txReducer(target.tx ?? { manual: false, info: null }, action.action);
      return mapSqlTabs(state, (tab) => (tab.id === action.tabId ? { ...tab, tx } : tab));
    }
    case "requestClose": {
      const target = state.tabs.find((tab) => tab.id === action.id);
      if (!target) return state;
      if (closeDecision(target) === "close")
        return withoutTabs(state, (tab) => tab.id !== action.id);
      return { ...state, activeId: target.id, pendingCloseId: target.id };
    }
    case "cancelClose":
      return state.pendingCloseId === null ? state : { ...state, pendingCloseId: null };
    case "openData": {
      const existing = state.tabs.find(
        (tab) =>
          tab.kind === "data" &&
          tab.connectionId === action.connectionId &&
          sameObject(tab.object, action.object),
      );
      if (existing) return { ...state, activeId: existing.id };
      const tab: DataViewTabState = {
        id: action.id,
        kind: "data",
        title: objectLabel(action.object),
        connectionId: action.connectionId,
        object: action.object,
      };
      return { ...state, tabs: [...state.tabs, tab], activeId: tab.id };
    }
    case "openStructure": {
      const existing = state.tabs.find(
        (tab) =>
          tab.kind === "structure" &&
          tab.connectionId === action.connectionId &&
          sameObject(tab.object, action.object),
      );
      if (existing) return { ...state, activeId: existing.id };
      const tab: StructureTabState = {
        id: action.id,
        kind: "structure",
        title: `${objectLabel(action.object)} · Structure`,
        connectionId: action.connectionId,
        object: action.object,
      };
      return { ...state, tabs: [...state.tabs, tab], activeId: tab.id };
    }
    case "close":
      return withoutTabs(state, (tab) => tab.id !== action.id);
    case "closeConnection":
      return withoutTabs(state, (tab) => tab.connectionId !== action.connectionId);
    case "activate":
      return { ...state, activeId: action.id };
    case "next":
      return stepActive(state, 1);
    case "prev":
      return stepActive(state, -1);
    case "activateIndex": {
      if (state.tabs.length === 0 || action.index < 0) return state;
      const last = state.tabs.length - 1;
      const index = action.index === LAST_TAB_INDEX ? last : Math.min(action.index, last);
      return { ...state, activeId: state.tabs[index].id };
    }
  }
}

export interface TabsContextValue {
  state: TabsState;
  dispatch: Dispatch<TabsAction>;
}

export const TabsContext = createContext<TabsContextValue | null>(null);

export function useTabs(): TabsContextValue {
  const value = use(TabsContext);
  if (!value) throw new Error("useTabs must be used inside TabsContext");
  return value;
}

export function openTransactionCount(state: TabsState, connectionId: string): number {
  let count = 0;
  for (const tab of state.tabs) {
    if (tab.kind === "sql" && tab.connectionId === connectionId && tab.tx?.info != null) count += 1;
  }
  return count;
}

export function openSqlTab(
  connectionId: string,
  database: string | null,
  initialSql = "",
): TabsAction {
  return { type: "openSql", id: crypto.randomUUID(), connectionId, database, initialSql };
}

export function openSavedTab(saved: SavedQuery): TabsAction {
  return { type: "openSaved", id: crypto.randomUUID(), saved };
}

export function openDataTab(connectionId: string, object: ObjectRef): TabsAction {
  return { type: "openData", id: crypto.randomUUID(), connectionId, object };
}

export function openStructureTab(connectionId: string, object: ObjectRef): TabsAction {
  return { type: "openStructure", id: crypto.randomUUID(), connectionId, object };
}
