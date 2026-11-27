import { useSyncExternalStore } from "react";

export function createSelectionStore() {
  let selectedId: string | null = null;
  const listeners = new Set<() => void>();

  return {
    select(id: string) {
      if (id === selectedId) return;
      selectedId = id;
      for (const listener of listeners) listener();
    },
    clear() {
      if (selectedId === null) return;
      selectedId = null;
      for (const listener of listeners) listener();
    },
    isSelected(id: string) {
      return selectedId === id;
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

export const treeSelection = createSelectionStore();

export function useRowSelected(id: string): boolean {
  return useSyncExternalStore(
    (listener) => treeSelection.subscribe(listener),
    () => treeSelection.isSelected(id),
  );
}
