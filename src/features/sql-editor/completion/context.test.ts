import { describe, expect, it } from "vitest";

import { completionContext, tableRefs } from "./context";

function at(marked: string) {
  const offset = marked.indexOf("|");
  const text = marked.replace("|", "");
  return { info: completionContext(text, offset), refs: tableRefs(text), offset };
}

describe("tableRefs", () => {
  it("reads FROM and JOIN references with aliases", () => {
    expect(tableRefs("SELECT * FROM orders o JOIN customers AS c ON o.cid = c.id")).toEqual([
      { name: "orders", alias: "o" },
      { name: "customers", alias: "c" },
    ]);
  });

  it("reads INTO, UPDATE and comma lists", () => {
    expect(tableRefs("INSERT INTO t (a) VALUES (1)")).toEqual([{ name: "t" }]);
    expect(tableRefs("UPDATE t SET a = 1")).toEqual([{ name: "t" }]);
    expect(tableRefs("SELECT * FROM a x, b y, c WHERE 1 = 1")).toEqual([
      { name: "a", alias: "x" },
      { name: "b", alias: "y" },
      { name: "c" },
    ]);
  });

  it("reads quoted identifiers in all three styles", () => {
    expect(tableRefs("SELECT * FROM `my db`.`my t` `x y`")).toEqual([
      { schema: "my db", name: "my t", alias: "x y" },
    ]);
    expect(tableRefs("SELECT * FROM [dbo].[Order Items] AS [oi]")).toEqual([
      { schema: "dbo", name: "Order Items", alias: "oi" },
    ]);
    expect(tableRefs('SELECT * FROM "s"."t" "a"')).toEqual([
      { schema: "s", name: "t", alias: "a" },
    ]);
  });

  it("reads 2- and 3-part names", () => {
    expect(tableRefs("SELECT * FROM shop.orders o")).toEqual([
      { schema: "shop", name: "orders", alias: "o" },
    ]);
    expect(tableRefs("SELECT * FROM shop.dbo.orders")).toEqual([
      { database: "shop", schema: "dbo", name: "orders" },
    ]);
  });

  it("does not take clause keywords as aliases", () => {
    expect(tableRefs("SELECT * FROM t WHERE a = 1")).toEqual([{ name: "t" }]);
    expect(tableRefs("SELECT * FROM t LEFT JOIN u ON 1 = 1")).toEqual([
      { name: "t" },
      { name: "u" },
    ]);
  });

  it("ignores strings and comments", () => {
    expect(tableRefs("SELECT 'from x' FROM t -- from y\n /* join z */")).toEqual([{ name: "t" }]);
  });
});

describe("completionContext", () => {
  it("E-7: general context with refs of joined tables", () => {
    const { info, refs } = at("SELECT | FROM orders o JOIN customers c ON ");
    expect(info.kind).toBe("general");
    expect(refs).toEqual([
      { name: "orders", alias: "o" },
      { name: "customers", alias: "c" },
    ]);
    expect(at("SELECT * FROM orders o JOIN customers c ON |").info.kind).toBe("general");
  });

  it("E-8: column context with alias qualifier", () => {
    const { info, refs } = at("SELECT o.| FROM orders o");
    expect(info).toMatchObject({ kind: "column", qualifier: "o", parts: ["o"] });
    expect(refs[0]).toEqual({ name: "orders", alias: "o" });
  });

  it.each([
    ["SELECT * FROM |"],
    ["SELECT * FROM a JOIN |"],
    ["SELECT * FROM a LEFT JOIN |"],
    ["SELECT * FROM a LEFT OUTER JOIN |"],
    ["INSERT INTO |"],
    ["UPDATE |"],
    ["SELECT * FROM a x, |"],
    ["SELECT * FROM a x,\n  |"],
  ])("table context: %s", (marked) => {
    expect(at(marked).info.kind).toBe("table");
  });

  it("comma outside a FROM list is general", () => {
    expect(at("SELECT a, |").info.kind).toBe("general");
    expect(at("SELECT * FROM a WHERE x IN (1, |").info.kind).toBe("general");
    expect(at("SELECT * FROM a WHERE b = 1 AND c = 2, |").info.kind).toBe("general");
  });

  it("handles db. and schema. qualifiers", () => {
    expect(at("SELECT * FROM shop.|").info).toMatchObject({ kind: "table", qualifier: "shop" });
    expect(at("SELECT * FROM dbo.|").info).toMatchObject({ kind: "table", qualifier: "dbo" });
    expect(at("SELECT * FROM shop.dbo.|").info).toMatchObject({
      kind: "table",
      qualifier: "shop.dbo",
      parts: ["shop", "dbo"],
    });
  });

  it("handles quoted qualifiers", () => {
    expect(at("SELECT * FROM `my db`.|").info).toMatchObject({ kind: "table", qualifier: "my db" });
    expect(at("SELECT * FROM [dbo].|").info).toMatchObject({ kind: "table", qualifier: "dbo" });
    expect(at('SELECT * FROM "s".|').info).toMatchObject({ kind: "table", qualifier: "s" });
    expect(at("SELECT [o].| FROM orders [o]").info).toMatchObject({
      kind: "column",
      qualifier: "o",
    });
    expect(at("SELECT `o`.| FROM orders `o`").info).toMatchObject({ kind: "column" });
    expect(at('SELECT "o".| FROM orders "o"').info).toMatchObject({ kind: "column" });
  });

  it("works with the cursor in the middle of a word", () => {
    const table = at("SELECT * FROM ord|");
    expect(table.info).toMatchObject({ kind: "table", from: 14 });
    const column = at("SELECT o.na| FROM orders o");
    expect(column.info).toMatchObject({ kind: "column", qualifier: "o", from: 9 });
    const general = at("SELECT na| FROM orders o");
    expect(general.info).toMatchObject({ kind: "general", from: 7 });
    expect(at("SELECT * FROM [ord|").info).toMatchObject({ kind: "table", from: 15 });
  });

  it("returns none inside strings and comments", () => {
    expect(at("SELECT 'abc FROM |").info.kind).toBe("none");
    expect(at("SELECT 1 -- FROM |").info.kind).toBe("none");
    expect(at("SELECT 1 /* FROM |").info.kind).toBe("none");
  });

  it("ignores FROM inside closed strings and comments", () => {
    expect(at("SELECT 'FROM ' |").info.kind).toBe("general");
    expect(at("SELECT 1 /* FROM */ |").info.kind).toBe("general");
  });
});
