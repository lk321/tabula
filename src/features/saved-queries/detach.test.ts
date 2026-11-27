import { describe, expect, it } from "vitest";

import { initialTabsState, tabsReducer } from "@/features/workspace/tabs";
import type { SavedQuery } from "@/types/ipc";

import { detachDirtyFlags } from "./detach";

const saved: SavedQuery = {
  id: "s1",
  connectionId: "c1",
  database: null,
  name: "Orders",
  sql: "select 1",
  updatedAt: "2026-01-01T00:00:00Z",
};

describe("detachDirtyFlags", () => {
  const state = tabsReducer(initialTabsState, { type: "openSaved", id: "t1", saved });

  it("marks a tab dirty when its text is not blank", () => {
    expect(detachDirtyFlags(state, "s1", () => "select 2")).toEqual({ t1: true });
  });

  it("marks a tab clean when its text is blank", () => {
    expect(detachDirtyFlags(state, "s1", () => "  ")).toEqual({ t1: false });
  });

  it("skips tabs with no live editor and other saved queries", () => {
    expect(detachDirtyFlags(state, "s1", () => undefined)).toEqual({});
    expect(detachDirtyFlags(state, "other", () => "x")).toEqual({});
  });
});
