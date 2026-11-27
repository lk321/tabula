import { describe, expect, it } from "vitest";

import { guideOffsets, rowPadding } from "./treeLayout";

describe("treeLayout", () => {
  it("pads rows by level", () => {
    expect(rowPadding(0)).toBe(6);
    expect(rowPadding(2)).toBe(38);
  });

  it("draws one guide per ancestor level", () => {
    expect(guideOffsets(0)).toEqual([]);
    expect(guideOffsets(3)).toEqual([20, 36, 52]);
  });
});
