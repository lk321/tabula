import { describe, expect, it } from "vitest";

import { currentMongoPrefix, mongoStatementAt, splitMongoStatements } from "./mongoStatements";

describe("splitMongoStatements", () => {
  it("splits on semicolons and blank lines", () => {
    const text = "db.a.find()\n\ndb.b.find();db.c.find()";
    expect(splitMongoStatements(text).map((s) => s.text)).toEqual([
      "db.a.find()",
      "db.b.find()",
      "db.c.find()",
    ]);
  });

  it("ignores semicolons inside strings", () => {
    const text = "db.a.find({ x: \"a;b\" }); db.b.find({ y: 'c;d' })";
    expect(splitMongoStatements(text)).toHaveLength(2);
  });

  it("keeps nested brackets with blank lines together", () => {
    const text = "db.a.aggregate([\n  { $match: { a: 1 } },\n\n  { $limit: 5 }\n])\n\ndb.b.find()";
    const statements = splitMongoStatements(text);
    expect(statements).toHaveLength(2);
    expect(statements[0]?.text.startsWith("db.a.aggregate")).toBe(true);
  });

  it("ignores delimiters in line and block comments", () => {
    const text = "// one; two\ndb.a.find() /* x; y */;\ndb.b.find()";
    expect(splitMongoStatements(text).map((s) => s.text)).toEqual([
      "// one; two\ndb.a.find() /* x; y */",
      "db.b.find()",
    ]);
  });

  it("handles escaped quotes", () => {
    const text = 'db.a.find({ x: "a\\";b" });db.b.find()';
    expect(splitMongoStatements(text)).toHaveLength(2);
  });
});

describe("mongoStatementAt", () => {
  it("finds the statement under the cursor", () => {
    const text = "db.a.find();\n\ndb.b.find()";
    expect(mongoStatementAt(text, 3)?.text).toBe("db.a.find()");
    expect(mongoStatementAt(text, text.length)?.text).toBe("db.b.find()");
  });

  it("returns null for empty text", () => {
    expect(mongoStatementAt("  ", 1)).toBeNull();
  });
});

describe("currentMongoPrefix", () => {
  it("starts after the last delimiter", () => {
    expect(currentMongoPrefix("db.a.find();\n\ndb.", 17)).toBe("\ndb.");
  });

  it("keeps the whole text without delimiters", () => {
    expect(currentMongoPrefix("db.a.find({ x: 1,\n\n y", 21)).toBe("db.a.find({ x: 1,\n\n y");
  });
});
