import { initialTabsState, type TabsState, type WorkspaceTab } from "@/features/workspace/tabs";
import type { ObjectRef, SessionSnapshot, SessionTab } from "@/types/ipc";

export interface RestoredSession {
  state: TabsState;
  texts: Map<string, string>;
  historyOpen: Map<string, boolean>;
}

const QUERY_TITLE = /^Query (\d+)$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function emptyRestore(): RestoredSession {
  return { state: initialTabsState, texts: new Map(), historyOpen: new Map() };
}

export function snapshotFrom(
  state: TabsState,
  texts: ReadonlyMap<string, string>,
  historyOpen: ReadonlyMap<string, boolean>,
): SessionSnapshot {
  const open: Record<string, boolean> = {};
  const tabs: SessionTab[] = state.tabs.map((tab) => {
    if (tab.kind === "sql") {
      if (historyOpen.get(tab.id) === true) open[tab.id] = true;
      return {
        kind: "sql",
        id: tab.id,
        connectionId: tab.connectionId,
        database: tab.database,
        title: tab.title,
        savedQueryId: tab.savedQueryId,
        text: texts.get(tab.id) ?? tab.initialSql,
        dirty: tab.dirty,
      };
    }
    return { kind: tab.kind, id: tab.id, connectionId: tab.connectionId, object: tab.object };
  });
  return { version: 1, activeId: state.activeId, tabs, historyOpen: open };
}

function parseObject(value: unknown): ObjectRef | null {
  if (!isRecord(value)) return null;
  const { database, schema, name } = value;
  if (typeof database !== "string" || typeof name !== "string") return null;
  if (schema !== null && typeof schema !== "string") return null;
  return { database, schema, name };
}

function parseTab(value: unknown): SessionTab | null {
  if (!isRecord(value)) return null;
  const { id, connectionId, kind } = value;
  if (typeof id !== "string" || typeof connectionId !== "string") return null;
  if (kind === "data" || kind === "structure") {
    const object = parseObject(value.object);
    return object ? { kind, id, connectionId, object } : null;
  }
  if (kind !== "sql") return null;
  const { database, title, savedQueryId, text, dirty } = value;
  if (typeof title !== "string" || typeof text !== "string") return null;
  if (database !== null && typeof database !== "string") return null;
  if (savedQueryId !== null && typeof savedQueryId !== "string") return null;
  if (typeof dirty !== "boolean") return null;
  return { kind, id, connectionId, database, title, savedQueryId, text, dirty };
}

function objectLabel(object: ObjectRef): string {
  return object.schema ? `${object.schema}.${object.name}` : object.name;
}

function toWorkspaceTab(
  tab: SessionTab,
  savedSql: ReadonlyMap<string, string> | undefined,
): WorkspaceTab {
  if (tab.kind === "data") {
    return {
      id: tab.id,
      kind: "data",
      title: objectLabel(tab.object),
      connectionId: tab.connectionId,
      object: tab.object,
    };
  }
  if (tab.kind === "structure") {
    return {
      id: tab.id,
      kind: "structure",
      title: `${objectLabel(tab.object)} · Structure`,
      connectionId: tab.connectionId,
      object: tab.object,
    };
  }
  const baseline = tab.savedQueryId === null ? undefined : savedSql?.get(tab.savedQueryId);
  const bound = tab.savedQueryId !== null && (savedSql === undefined || baseline !== undefined);
  return {
    id: tab.id,
    kind: "sql",
    title: tab.title,
    connectionId: tab.connectionId,
    database: tab.database,
    savedQueryId: bound ? tab.savedQueryId : null,
    initialSql: baseline ?? tab.text,
    dirty: bound ? tab.dirty : tab.text.trim() !== "",
  };
}

function querySeqOf(tabs: readonly WorkspaceTab[]): number {
  let seq = 0;
  for (const tab of tabs) {
    const match = QUERY_TITLE.exec(tab.title);
    if (match) seq = Math.max(seq, Number(match[1]));
  }
  return seq;
}

export function restoreFrom(
  input: unknown,
  existingConnectionIds: ReadonlySet<string>,
  savedSql?: ReadonlyMap<string, string>,
): RestoredSession {
  const rawTabs: unknown[] = isRecord(input) && Array.isArray(input.tabs) ? input.tabs : [];
  if (!isRecord(input) || input.version !== 1 || !Array.isArray(input.tabs)) {
    return emptyRestore();
  }
  const seen = new Set<string>();
  const kept: SessionTab[] = [];
  for (const raw of rawTabs) {
    const tab = parseTab(raw);
    if (!tab || seen.has(tab.id) || !existingConnectionIds.has(tab.connectionId)) continue;
    seen.add(tab.id);
    kept.push(tab);
  }
  const tabs = kept.map((tab) => toWorkspaceTab(tab, savedSql));
  const texts = new Map<string, string>();
  for (const tab of kept) if (tab.kind === "sql") texts.set(tab.id, tab.text);
  const historyOpen = new Map<string, boolean>();
  if (isRecord(input.historyOpen)) {
    for (const tab of kept) {
      if (tab.kind === "sql" && input.historyOpen[tab.id] === true) historyOpen.set(tab.id, true);
    }
  }
  const activeId =
    typeof input.activeId === "string" && seen.has(input.activeId)
      ? input.activeId
      : (tabs.at(-1)?.id ?? null);
  return {
    state: { tabs, activeId, querySeq: querySeqOf(tabs), pendingCloseId: null },
    texts,
    historyOpen,
  };
}
