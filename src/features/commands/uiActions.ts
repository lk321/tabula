export type UiActionName = "toggleSidebar" | "expandSidebar" | "focusFilter" | "collapseAll";

const actions = new Map<UiActionName, () => void>();

export function registerUiAction(name: UiActionName, action: () => void): () => void {
  actions.set(name, action);
  return () => {
    if (actions.get(name) === action) actions.delete(name);
  };
}

export function runUiAction(name: UiActionName): void {
  actions.get(name)?.();
}
