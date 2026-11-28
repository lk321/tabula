import { describe, expect, it } from "vitest";

import type { CellValue, ColumnKind, ResultSet } from "@/types/ipc";

import { quoteStyleFor, toCsv, toInserts, toJson } from "./formats";

function result(columns: [string, ColumnKind][], rows: CellValue[][]): ResultSet {
  return {
    columns: columns.map(([name, kind]) => ({ name, kind, dataType: kind })),
    rows,
    rowsAffected: null,
    hasMore: false,
  };
}

describe("toCsv", () => {
  it("writes header, CRLF endings and distinguishes NULL from empty string", () => {
    const csv = toCsv(
      result(
        [
          ["a", "text"],
          ["b", "text"],
        ],
        [
          [null, ""],
          ["x", "y"],
        ],
      ),
    );
    expect(csv).toBe("a,b\r\n,\r\nx,y");
  });

  it("quotes commas, quotes, CR and LF and doubles quotes", () => {
    const csv = toCsv(
      result([["v", "text"]], [["a,b"], ['say "hi"'], ["l1\nl2"], ["l1\rl2"], ["l1\r\nl2"]]),
    );
    expect(csv).toBe('v\r\n"a,b"\r\n"say ""hi"""\r\n"l1\nl2"\r\n"l1\rl2"\r\n"l1\r\nl2"');
  });

  it("quotes header names that need it", () => {
    expect(toCsv(result([["a,b", "text"]], []))).toBe('"a,b"');
  });

  it("keeps unicode, big integers, decimals, booleans, binary and dates as text", () => {
    const csv = toCsv(
      result(
        [
          ["u", "text"],
          ["i", "integer"],
          ["d", "decimal"],
          ["b", "bool"],
          ["x", "binary"],
          ["t", "dateTime"],
        ],
        [["héllo 日本 😀", "9007199254740993", "12.50", true, "0xdeadbeef", "2024-01-02 03:04:05"]],
      ),
    );
    expect(csv.split("\r\n")[1]).toBe(
      "héllo 日本 😀,9007199254740993,12.50,true,0xdeadbeef,2024-01-02 03:04:05",
    );
  });

  it("formats 100,000 rows in under a second", () => {
    const rows: CellValue[][] = [];
    for (let i = 0; i < 100_000; i++) rows.push([i, `name ${String(i)}`, null, i % 2 === 0]);
    const big = result(
      [
        ["id", "integer"],
        ["name", "text"],
        ["n", "text"],
        ["f", "bool"],
      ],
      rows,
    );
    const start = performance.now();
    const csv = toCsv(big);
    expect(performance.now() - start).toBeLessThan(1000);
    expect(csv.split("\r\n")).toHaveLength(100_001);
  });
});

describe("toJson", () => {
  it("emits an array of objects with values as received", () => {
    const json = toJson(
      result(
        [
          ["id", "integer"],
          ["big", "integer"],
          ["d", "decimal"],
          ["n", "text"],
        ],
        [[1, "9007199254740993", "1.50", null]],
      ),
    );
    expect(JSON.parse(json)).toEqual([{ id: 1, big: "9007199254740993", d: "1.50", n: null }]);
    expect(json).toContain('"big": "9007199254740993"');
  });

  it("suffixes duplicate column names deterministically", () => {
    const json = toJson(
      result(
        [
          ["a", "integer"],
          ["a", "integer"],
          ["a", "integer"],
          ["a_2", "integer"],
        ],
        [[1, 2, 3, 4]],
      ),
    );
    expect(JSON.parse(json)).toEqual([{ a: 1, a_2: 2, a_3: 3, a_2_2: 4 }]);
  });

  it("returns an empty array without rows", () => {
    expect(toJson(result([["a", "text"]], []))).toBe("[]");
  });
});

describe("toInserts", () => {
  const sample = result(
    [
      ["id", "integer"],
      ["name", "text"],
      ["price", "decimal"],
      ["big", "integer"],
      ["ok", "bool"],
      ["blob", "binary"],
      ["at", "dateTime"],
    ],
    [[1, "O'Brien", "9.99", "9007199254740993", true, "0xCAFE", "2024-05-06 07:08:09"]],
  );

  it("quotes numeric text that would overflow", () => {
    const overflow = result([["f", "float"]], [["1e999"], ["2.5e3"]]);
    expect(toInserts(overflow, "t", "double")).toBe(
      `INSERT INTO "t" ("f") VALUES ('1e999');\nINSERT INTO "t" ("f") VALUES (2.5e3);`,
    );
  });

  it("renders literals per kind", () => {
    expect(toInserts(sample, "people", "double")).toBe(
      `INSERT INTO "people" ("id", "name", "price", "big", "ok", "blob", "at") VALUES (1, 'O''Brien', 9.99, 9007199254740993, TRUE, X'CAFE', '2024-05-06 07:08:09');`,
    );
  });

  it("renders NULL, FALSE and quotes non-numeric values in numeric columns", () => {
    const out = toInserts(
      result(
        [
          ["a", "integer"],
          ["b", "float"],
          ["c", "bool"],
          ["d", "text"],
          ["e", "binary"],
        ],
        [[null, "NaN", false, "", "not-hex"]],
      ),
      "t",
      "double",
    );
    expect(out).toBe(
      `INSERT INTO "t" ("a", "b", "c", "d", "e") VALUES (NULL, 'NaN', FALSE, '', 'not-hex');`,
    );
  });

  it("writes one statement per row", () => {
    const out = toInserts(result([["a", "integer"]], [[1], [2]]), "t", "double");
    expect(out.split("\n")).toEqual([
      `INSERT INTO "t" ("a") VALUES (1);`,
      `INSERT INTO "t" ("a") VALUES (2);`,
    ]);
  });

  it("quotes schema-qualified tables per style", () => {
    const one = result([["a", "integer"]], [[1]]);
    expect(toInserts(one, "dbo.orders", "bracket")).toContain("INSERT INTO [dbo].[orders] ([a])");
    expect(toInserts(one, "app.orders", "backtick")).toContain("INSERT INTO `app`.`orders` (`a`)");
    expect(toInserts(one, "public.orders", "double")).toContain(
      'INSERT INTO "public"."orders" ("a")',
    );
  });

  it("escapes quote characters inside identifiers", () => {
    expect(toInserts(result([["we`ird", "integer"]], [[1]]), "ta`b", "backtick")).toContain(
      "INSERT INTO `ta``b` (`we``ird`)",
    );
    expect(toInserts(result([["we]ird", "integer"]], [[1]]), "ta]b", "bracket")).toContain(
      "INSERT INTO [ta]]b] ([we]]ird])",
    );
    expect(toInserts(result([['we"ird', "integer"]], [[1]]), 'ta"b', "double")).toContain(
      'INSERT INTO "ta""b" ("we""ird")',
    );
  });
});

describe("quoteStyleFor", () => {
  it("maps engines to identifier quoting", () => {
    expect(quoteStyleFor("mysql")).toBe("backtick");
    expect(quoteStyleFor("mssql")).toBe("bracket");
  });
});
