import { describe, expect, it } from "vitest";

import { rowPadding } from "./treeLayout";

describe("treeLayout", () => {
  it("pads rows by level", () => {
    expect(rowPadding(0)).toBe(2);
    expect(rowPadding(2)).toBe(34);
  });
});
