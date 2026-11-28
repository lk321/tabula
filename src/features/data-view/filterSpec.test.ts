import { describe, expect, it } from "vitest";

import { buildSpec, EMPTY_FILTER, isEmptyFilter, validateFilterBar } from "./filterSpec";

describe("filter bar spec", () => {
  it("turns blank inputs into null and trims the rest", () => {
    expect(buildSpec(EMPTY_FILTER)).toEqual({ filter: null, projection: null, sort: null });
    expect(buildSpec({ filter: ' { a: "x" } ', projection: "", sort: "{ a: -1 }" })).toEqual({
      filter: '{ a: "x" }',
      projection: null,
      sort: "{ a: -1 }",
    });
  });

  it("accepts empty and object-like text", () => {
    expect(validateFilterBar(EMPTY_FILTER)).toBeNull();
    expect(
      validateFilterBar({ filter: "{}", projection: "{ a: 1 }", sort: "{ a: 1 }" }),
    ).toBeNull();
  });

  it("reports the first field that is not an object", () => {
    expect(validateFilterBar({ filter: "a: 1", projection: "", sort: "" })).toEqual({
      field: "filter",
      message: "Filter must be an object like { }",
    });
    expect(validateFilterBar({ filter: "{}", projection: "", sort: "[1]" })?.field).toBe("sort");
  });

  it("detects the empty state", () => {
    expect(isEmptyFilter(EMPTY_FILTER)).toBe(true);
    expect(isEmptyFilter({ ...EMPTY_FILTER, sort: " {} " })).toBe(false);
  });
});
