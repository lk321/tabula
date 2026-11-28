import { describe, expect, it } from "vitest";

import { barContext } from "./barContext";

describe("barContext", () => {
  it("offers root keys right after the opening brace", () => {
    expect(barContext("{")).toEqual({ kind: "key", from: 1, level: "root" });
    expect(barContext("{ na")).toEqual({ kind: "key", from: 2, level: "root" });
  });

  it("offers root keys after a comma", () => {
    expect(barContext('{ name: "x", ag')).toEqual({ kind: "key", from: 13, level: "root" });
  });

  it("offers operators inside a field object", () => {
    expect(barContext("{ age: { $")).toEqual({ kind: "key", from: 9, level: "field" });
    expect(barContext("{ age: { $gt: 3, $")).toEqual({ kind: "key", from: 17, level: "field" });
  });

  it("returns to root keys inside logical arrays", () => {
    expect(barContext("{ $or: [ { a")).toEqual({ kind: "key", from: 11, level: "root" });
    expect(barContext("{ $or: [ { a: 1 }, { ")).toEqual({ kind: "key", from: 21, level: "root" });
  });

  it("treats elemMatch contents as root keys", () => {
    expect(barContext("{ items: { $elemMatch: { ")).toEqual({
      kind: "key",
      from: 25,
      level: "root",
    });
  });

  it("offers values after a colon", () => {
    expect(barContext("{ a: ")).toEqual({ kind: "value", from: 5 });
    expect(barContext("{ a: -")).toEqual({ kind: "value", from: 5 });
  });

  it("stays quiet inside strings, plain words and closed objects", () => {
    expect(barContext('{ a: "te')).toEqual({ kind: "none" });
    expect(barContext("{ a: 1 }")).toEqual({ kind: "none" });
    expect(barContext("abc")).toEqual({ kind: "none" });
    expect(barContext("")).toEqual({ kind: "none" });
  });

  it("ignores braces inside strings", () => {
    expect(barContext('{ a: "{", ')).toEqual({ kind: "key", from: 10, level: "root" });
  });

  it("is back at root after a nested object closes", () => {
    expect(barContext("{ a: { $gt: 1 }, ")).toEqual({ kind: "key", from: 17, level: "root" });
  });
});
