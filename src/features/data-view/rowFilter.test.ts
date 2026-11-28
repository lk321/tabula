import { describe, expect, it } from "vitest";

import type { ColumnInfo, RowFilter } from "@/types/ipc";

import {
  activeFilterCount,
  arityOf,
  chipLabel,
  cycleSort,
  draftToFilter,
  draftsToFilters,
  operatorsFor,
  parseValue,
  sortIndex,
  splitList,
  type FilterDraft,
} from "./rowFilter";

const columns: ColumnInfo[] = [
  { name: "id", dataType: "int", kind: "integer", nullable: false, primaryKey: true },
  { name: "name", dataType: "text", kind: "text", nullable: true, primaryKey: false },
  { name: "active", dataType: "bool", kind: "bool", nullable: false, primaryKey: false },
];

function draft(overrides: Partial<FilterDraft>): FilterDraft {
  return { id: "1", column: "id", op: "eq", text: "", text2: "", ...overrides };
}

describe("operatorsFor", () => {
  it("offers range operators for numbers", () => {
    const ops = operatorsFor("integer");
    expect(ops).toContain("between");
    expect(ops).not.toContain("like");
  });

  it("offers pattern operators for text", () => {
    expect(operatorsFor("text")).toEqual(expect.arrayContaining(["like", "notLike", "in"]));
  });

  it("keeps booleans minimal", () => {
    expect(operatorsFor("bool")).toEqual(["eq", "ne", "isNull", "isNotNull"]);
  });

  it("limits binary and json columns", () => {
    expect(operatorsFor("binary")).not.toContain("eq");
  });
});

describe("splitList", () => {
  it("splits on commas and trims", () => {
    expect(splitList("1, 2 ,3")).toEqual(["1", "2", "3"]);
  });

  it("keeps commas inside quotes", () => {
    expect(splitList(`'a,b', "c d", e`)).toEqual(["a,b", "c d", "e"]);
  });

  it("drops empty items", () => {
    expect(splitList(",, ,")).toEqual([]);
  });
});

describe("parseValue", () => {
  it("parses numbers and booleans by kind", () => {
    expect(parseValue("integer", " 42 ")).toBe(42);
    expect(parseValue("float", "1.5")).toBe(1.5);
    expect(parseValue("bool", "TRUE")).toBe(true);
    expect(parseValue("bool", "no")).toBe(false);
  });

  it("keeps unparsable numbers and big ids as strings", () => {
    expect(parseValue("integer", "abc")).toBe("abc");
    expect(parseValue("integer", "9007199254740993")).toBe("9007199254740993");
  });

  it("keeps text untouched", () => {
    expect(parseValue("text", " a ")).toBe(" a ");
  });
});

describe("draftToFilter", () => {
  it("builds IN from a comma list", () => {
    expect(draftToFilter(draft({ op: "in", text: "1, 2, 3" }), columns)).toEqual({
      column: "id",
      op: "in",
      values: [1, 2, 3],
    });
  });

  it("builds BETWEEN from two values and rejects a half-filled one", () => {
    const filter = draftToFilter(draft({ op: "between", text: "1", text2: "9" }), columns);
    expect(filter?.values).toEqual([1, 9]);
    expect(draftToFilter(draft({ op: "between", text: "1" }), columns)).toBeNull();
  });

  it("needs no value for null checks", () => {
    expect(draftToFilter(draft({ op: "isNull" }), columns)?.values).toEqual([]);
  });

  it("skips incomplete and unknown-column drafts", () => {
    expect(draftToFilter(draft({ op: "eq" }), columns)).toBeNull();
    expect(draftToFilter(draft({ column: "ghost", op: "isNull" }), columns)).toBeNull();
    expect(draftsToFilters([draft({}), draft({ op: "isNull" })], columns)).toHaveLength(1);
  });

  it("allows an empty LIKE pattern", () => {
    expect(draftToFilter(draft({ column: "name", op: "like" }), columns)?.values).toEqual([""]);
  });
});

describe("chips", () => {
  it("summarises every arity", () => {
    const filters: RowFilter[] = [
      { column: "id", op: "eq", values: [5] },
      { column: "id", op: "isNull", values: [] },
      { column: "id", op: "between", values: [1, 9] },
      { column: "name", op: "in", values: ["a", "b"] },
    ];
    expect(filters.map(chipLabel)).toEqual([
      "id = 5",
      "id IS NULL",
      "id BETWEEN 1 AND 9",
      "name IN ('a', 'b')",
    ]);
    expect(arityOf("notIn")).toBe("many");
  });

  it("counts raw where as one active filter", () => {
    expect(activeFilterCount({ filters: [], rawWhere: " ", sort: [] })).toBe(0);
    expect(activeFilterCount({ filters: [], rawWhere: "a = 1", sort: [] })).toBe(1);
  });
});

describe("cycleSort", () => {
  it("cycles asc, desc, none on a single column", () => {
    const asc = cycleSort([], "id", false);
    expect(asc).toEqual([{ column: "id", descending: false }]);
    const desc = cycleSort(asc, "id", false);
    expect(desc).toEqual([{ column: "id", descending: true }]);
    expect(cycleSort(desc, "id", false)).toEqual([]);
  });

  it("replaces other keys without shift", () => {
    const sort = [{ column: "a", descending: false }];
    expect(cycleSort(sort, "b", false)).toEqual([{ column: "b", descending: false }]);
  });

  it("adds a secondary key with shift and indexes it", () => {
    const sort = cycleSort([{ column: "a", descending: false }], "b", true);
    expect(sort.map((key) => key.column)).toEqual(["a", "b"]);
    expect(sortIndex(sort, "b")).toBe(2);
    expect(sortIndex(sort, "z")).toBeNull();
  });

  it("flips and removes a secondary key in place", () => {
    const start = [
      { column: "a", descending: false },
      { column: "b", descending: false },
    ];
    const flipped = cycleSort(start, "a", true);
    expect(flipped[0]).toEqual({ column: "a", descending: true });
    expect(cycleSort(flipped, "a", true)).toEqual([{ column: "b", descending: false }]);
  });
});
