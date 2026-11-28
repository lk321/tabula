import { describe, expect, it } from "vitest";

import {
  childPath,
  defaultExpanded,
  documentKey,
  entriesOf,
  EXPANDED_DOCUMENT_LIMIT,
  isExpanded,
  kindOf,
  nodeId,
  scalarText,
  summarize,
  toggleNode,
} from "./jsonTree";

describe("json tree helpers", () => {
  it("classifies values and summarises containers", () => {
    expect(kindOf(null)).toBe("null");
    expect(kindOf([1])).toBe("array");
    expect(kindOf({ a: 1 })).toBe("object");
    expect(kindOf("x")).toBe("string");
    expect(summarize({ a: 1, b: 2 })).toBe("{ 2 }");
    expect(summarize([1, 2, 3])).toBe("[ 3 ]");
    expect(summarize("x")).toBe("");
    expect(scalarText("x")).toBe('"x"');
    expect(scalarText(5)).toBe("5");
    expect(scalarText(null)).toBe("null");
  });

  it("builds escaped path keys", () => {
    expect(childPath("", "a")).toBe("/a");
    expect(childPath("/a", "b/c~d")).toBe("/a/b~1c~0d");
    const entries = entriesOf({ a: [1, 2], "b/c": 3 });
    expect(entries.map((e) => e.path)).toEqual(["/a", "/b~1c"]);
    expect(entriesOf([5, 6], "/x").map((e) => e.path)).toEqual(["/x/0", "/x/1"]);
    expect(entriesOf("scalar")).toEqual([]);
  });

  it("collapses nested nodes and documents past the limit by default", () => {
    expect(defaultExpanded(0, 0)).toBe(true);
    expect(defaultExpanded(0, EXPANDED_DOCUMENT_LIMIT - 1)).toBe(true);
    expect(defaultExpanded(0, EXPANDED_DOCUMENT_LIMIT)).toBe(false);
    expect(defaultExpanded(1, 0)).toBe(false);
  });

  it("toggles relative to the default without mutating", () => {
    const none = new Set<string>();
    const id = nodeId(0, "");
    const flipped = toggleNode(none, id);
    expect(none.size).toBe(0);
    expect(isExpanded(none, 0, 0, "")).toBe(true);
    expect(isExpanded(flipped, 0, 0, "")).toBe(false);
    expect(isExpanded(toggleNode(none, nodeId(0, "/a")), 0, 1, "/a")).toBe(true);
    expect(toggleNode(flipped, id).size).toBe(0);
  });

  it("derives a stable document key", () => {
    expect(documentKey({ _id: "a" }, 3)).toBe('"a"#3');
    expect(documentKey({ x: 1 }, 1)).toBe("doc#1");
    expect(documentKey([1], 0)).toBe("doc#0");
  });
});
