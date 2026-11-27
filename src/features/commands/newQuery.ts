import type { TabsState, WorkspaceTab } from "@/features/workspace/tabs";
import type { ConnectionConfig } from "@/types/ipc";

export type NewQueryTarget =
  { kind: "open"; connectionId: string; database: string | null } | { kind: "pick" };

function tabDatabase(tab: WorkspaceTab): string | null {
  return tab.kind === "sql" ? tab.database : tab.object.database;
}

export function resolveNewQuery(
  tabs: TabsState,
  connections: readonly ConnectionConfig[],
): NewQueryTarget {
  const active = tabs.tabs.find((tab) => tab.id === tabs.activeId);
  if (active) {
    return { kind: "open", connectionId: active.connectionId, database: tabDatabase(active) };
  }
  if (connections.length === 1 && tabs.tabs.length === 0) {
    const only = connections[0];
    return { kind: "open", connectionId: only.id, database: only.database };
  }
  return { kind: "pick" };
}
