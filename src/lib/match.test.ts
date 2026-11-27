import { describe, expect, it } from "vitest";

import { matchRange, matchScore, normalizeTerm } from "@/lib/match";

describe("match", () => {
  it("finds case-insensitive ranges", () => {
    expect(matchRange("CustomerOrders", normalizeTerm(" ORD "))).toEqual({ start: 8, end: 11 });
    expect(matchRange("customers", "ord")).toBeNull();
    expect(matchRange("anything", "")).toBeNull();
  });

  it("ranks exact, prefix, substring, miss", () => {
    expect(matchScore("orders", "orders")).toBe(0);
    expect(matchScore("orders_archive", "orders")).toBe(1);
    expect(matchScore("old_orders", "orders")).toBe(2);
    expect(matchScore("users", "orders")).toBe(Number.POSITIVE_INFINITY);
  });
});
