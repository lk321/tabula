import { describe, expect, it } from "vitest";

import { groupCommands, rankCommands } from "@/features/search/rank";

const items = [
  { title: "New Query", group: "File" },
  { title: "Close Tab", group: "File" },
  { title: "Toggle Sidebar", group: "View" },
  { title: "Disconnect Closet", group: "Connections" },
];

describe("rankCommands", () => {
  it("keeps the registry order for an empty term", () => {
    expect(rankCommands(items, "  ")).toEqual(items);
  });

  it("filters by title and ranks prefix matches first", () => {
    expect(rankCommands(items, "clo").map((item) => item.title)).toEqual([
      "Close Tab",
      "Disconnect Closet",
    ]);
  });

  it("returns nothing when no title matches", () => {
    expect(rankCommands(items, "zzz")).toEqual([]);
  });
});

describe("groupCommands", () => {
  it("groups by first appearance", () => {
    const groups = groupCommands(items);
    expect(groups.map((group) => group.group)).toEqual(["File", "View", "Connections"]);
    expect(groups[0].commands).toHaveLength(2);
  });
});
