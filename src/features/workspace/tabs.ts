import { createContext, use, type Dispatch } from "react";

import type { ObjectRef } from "@/types/ipc";

export interface SqlEditorTabState {
  id: string;
  kind: "sql";
  title: string;
  connectionId: string;
  database: string | null;
}

export interface DataViewTabState {
  id: string;
  kind: "data";
  title: string;
  connectionId: string;
  object: ObjectRef;
}

export type WorkspaceTab = SqlEditorTabState | DataViewTabState;

export interface TabsState {
  tabs: WorkspaceTab[];
  activeId: string | null;
  querySeq: number;
}

export type TabsAction =
  | { type: "openSql"; id: string; connectionId: string; database: string | null }
  | { type: "openData"; id: string; connectionId: string; object: ObjectRef }
  | { type: "close"; id: string }
  | { type: "activate"; id: string }
  | { type: "closeConnection"; connectionId: string };

export const initialTabsState: TabsState = { tabs: [], activeId: null, querySeq: 0 };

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
  };
}

export function tabsReducer(state: TabsState, action: TabsAction): TabsState {
  switch (action.type) {
    case "openSql": {
      const querySeq = state.querySeq + 1;
      const tab: SqlEditorTabState = {
        id: action.id,
        kind: "sql",
        title: `Query ${String(querySeq)}`,
        connectionId: action.connectionId,
        database: action.database,
      };
      return { tabs: [...state.tabs, tab], activeId: tab.id, querySeq };
    }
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
    case "close":
      return withoutTabs(state, (tab) => tab.id !== action.id);
    case "closeConnection":
      return withoutTabs(state, (tab) => tab.connectionId !== action.connectionId);
    case "activate":
      return { ...state, activeId: action.id };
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

export function openSqlTab(connectionId: string, database: string | null): TabsAction {
  return { type: "openSql", id: crypto.randomUUID(), connectionId, database };
}

export function openDataTab(connectionId: string, object: ObjectRef): TabsAction {
  return { type: "openData", id: crypto.randomUUID(), connectionId, object };
}
