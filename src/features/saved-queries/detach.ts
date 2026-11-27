import type { TabsState } from "@/features/workspace/tabs";

export function detachDirtyFlags(
  tabs: TabsState,
  savedQueryId: string,
  textOf: (tabId: string) => string | undefined,
): Record<string, boolean> {
  const flags: Record<string, boolean> = {};
  for (const tab of tabs.tabs) {
    if (tab.kind !== "sql" || tab.savedQueryId !== savedQueryId) continue;
    const text = textOf(tab.id);
    if (text !== undefined) flags[tab.id] = text.trim() !== "";
  }
  return flags;
}
