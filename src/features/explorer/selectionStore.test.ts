import { describe, expect, it, vi } from "vitest";

import { createSelectionStore } from "./selectionStore";

describe("selectionStore", () => {
  it("tracks a single selected id", () => {
    const store = createSelectionStore();
    store.select("a");
    store.select("b");
    expect(store.isSelected("a")).toBe(false);
    expect(store.isSelected("b")).toBe(true);
  });

  it("keeps selection independent of subscribers mounting", () => {
    const store = createSelectionStore();
    store.select("a");
    const listener = vi.fn();
    const unsubscribe = store.subscribe(listener);
    unsubscribe();
    expect(store.isSelected("a")).toBe(true);
    store.select("c");
    expect(listener).not.toHaveBeenCalled();
  });

  it("notifies only on change", () => {
    const store = createSelectionStore();
    const listener = vi.fn();
    store.subscribe(listener);
    store.select("a");
    store.select("a");
    store.clear();
    store.clear();
    expect(listener).toHaveBeenCalledTimes(2);
  });
});
