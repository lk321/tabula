import { describe, expect, it } from "vitest";

import { splitStatements, statementAt } from "./statements";

function texts(input: string): string[] {
  return splitStatements(input).map((s) => s.text);
}

describe("splitStatements", () => {
  it("splits on semicolons and blank lines", () => {
    expect(texts("select 1; select 2")).toEqual(["select 1", "select 2"]);
    expect(texts("select 1\n\nselect 2")).toEqual(["select 1", "select 2"]);
    expect(texts("select 1\n   \t\nselect 2")).toEqual(["select 1", "select 2"]);
  });

  it("keeps multi-line statements together", () => {
    expect(texts("select a\nfrom t\nwhere x = 1;")).toEqual(["select a\nfrom t\nwhere x = 1"]);
  });

  it("ignores delimiters inside quotes, identifiers and comments", () => {
    expect(texts("select ';' ; select 2")).toEqual(["select ';'", "select 2"]);
    expect(texts('select ";" from t')).toEqual(['select ";" from t']);
    expect(texts("select `a;b` from t")).toEqual(["select `a;b` from t"]);
    expect(texts("select [a;b] from t")).toEqual(["select [a;b] from t"]);
    expect(texts("select 1 -- a; b\n, 2")).toEqual(["select 1 -- a; b\n, 2"]);
    expect(texts("select 1 /* a; b\n\nc */, 2")).toEqual(["select 1 /* a; b\n\nc */, 2"]);
    expect(texts("select 'a\n\nb'")).toEqual(["select 'a\n\nb'"]);
  });

  it("handles doubled quote escapes", () => {
    expect(texts("select 'it''s; ok'; select 2")).toEqual(["select 'it''s; ok'", "select 2"]);
  });

  it("returns exact trimmed ranges and drops empty statements", () => {
    const input = "  select 1 ;;\n\n  select 2  ";
    const result = splitStatements(input);
    expect(result.map((s) => input.slice(s.from, s.to))).toEqual(["select 1", "select 2"]);
    expect(splitStatements("")).toEqual([]);
    expect(splitStatements(" \n ; \n\n ")).toEqual([]);
  });
});

describe("statementAt", () => {
  const input = "select 1;\n\nselect 2";

  it("finds the statement under the cursor", () => {
    expect(statementAt(input, input.length)?.text).toBe("select 2");
    expect(statementAt(input, 3)?.text).toBe("select 1");
    expect(statementAt(input, 11)?.text).toBe("select 2");
  });

  it("keeps the cursor right after the semicolon on its statement", () => {
    expect(statementAt(input, 9)?.text).toBe("select 1");
    expect(statementAt("select 1; select 2", 9)?.text).toBe("select 1");
  });

  it("falls back to the closest preceding statement in a gap", () => {
    expect(statementAt(input, 10)?.text).toBe("select 1");
    expect(statementAt("select 1;   \n  \n\n select 2", 12)?.text).toBe("select 1");
  });

  it("returns null without a statement", () => {
    expect(statementAt("", 0)).toBeNull();
    expect(statementAt("  \n\n select 1", 1)).toBeNull();
  });
});
