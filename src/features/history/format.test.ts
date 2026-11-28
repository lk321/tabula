import { describe, expect, it } from "vitest";

import { firstLine, formatDuration, formatRows, relativeTime } from "./format";

const NOW = Date.parse("2026-11-27T12:00:00Z");

function ago(ms: number): string {
  return new Date(NOW - ms).toISOString();
}

describe("relativeTime", () => {
  it("formats recent and older times", () => {
    expect(relativeTime(ago(5_000), NOW)).toBe("just now");
    expect(relativeTime(ago(5 * 60_000), NOW)).toBe("5m ago");
    expect(relativeTime(ago(3 * 3_600_000), NOW)).toBe("3h ago");
    expect(relativeTime(ago(2 * 86_400_000), NOW)).toBe("2d ago");
  });

  it("never reports the future and tolerates garbage", () => {
    expect(relativeTime(ago(-60_000), NOW)).toBe("just now");
    expect(relativeTime("nope", NOW)).toBe("");
  });

  it("falls back to a date after a week", () => {
    expect(relativeTime(ago(30 * 86_400_000), NOW)).not.toMatch(/ago|just now/);
  });
});

describe("firstLine", () => {
  it("takes the first non-empty line and collapses whitespace", () => {
    expect(firstLine("\n  SELECT   *\n FROM t")).toBe("SELECT *");
    expect(firstLine("   ")).toBe("");
  });

  it("truncates long lines", () => {
    const line = firstLine("x".repeat(500));
    expect(line).toHaveLength(141);
    expect(line.endsWith("…")).toBe(true);
  });
});

describe("formatDuration", () => {
  it("scales units", () => {
    expect(formatDuration(42)).toBe("42 ms");
    expect(formatDuration(1_234)).toBe("1.2 s");
    expect(formatDuration(65_000)).toBe("1m 05s");
  });
});

describe("formatRows", () => {
  it("pluralizes", () => {
    expect(formatRows(1)).toBe("1 row");
    expect(formatRows(0)).toBe("0 rows");
    expect(formatRows(12_345)).toBe("12,345 rows");
  });
});
