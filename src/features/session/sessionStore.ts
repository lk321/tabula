const texts = new Map<string, string>();
const historyOpen = new Map<string, boolean>();
const listeners = new Set<() => void>();

function notify() {
  for (const listener of listeners) listener();
}

export function getEditorText(tabId: string): string | undefined {
  return texts.get(tabId);
}

export function setEditorText(tabId: string, text: string) {
  texts.set(tabId, text);
  notify();
}

export function isHistoryOpen(tabId: string): boolean {
  return historyOpen.get(tabId) === true;
}

export function setHistoryOpen(tabId: string, open: boolean) {
  if (open) historyOpen.set(tabId, true);
  else historyOpen.delete(tabId);
  notify();
}

export function seedSession(
  restoredTexts: ReadonlyMap<string, string>,
  restoredHistory: ReadonlyMap<string, boolean>,
) {
  texts.clear();
  historyOpen.clear();
  for (const [id, text] of restoredTexts) texts.set(id, text);
  for (const [id, open] of restoredHistory) historyOpen.set(id, open);
}

export function pruneSession(openTabIds: ReadonlySet<string>) {
  for (const id of texts.keys()) if (!openTabIds.has(id)) texts.delete(id);
  for (const id of historyOpen.keys()) if (!openTabIds.has(id)) historyOpen.delete(id);
}

export function sessionMaps(): {
  texts: ReadonlyMap<string, string>;
  historyOpen: ReadonlyMap<string, boolean>;
} {
  return { texts, historyOpen };
}

export function subscribeSession(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
