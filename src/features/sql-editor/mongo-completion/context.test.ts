import { describe, expect, it } from "vitest";

import { collectionOf, mongoContext } from "./context";

function at(marked: string) {
  const offset = marked.indexOf("|");
  const prefix = marked.slice(0, offset);
  return { prefix, info: mongoContext(prefix) };
}

describe("mongoContext", () => {
  it("completes after db.", () => {
    expect(at("db.|").info).toEqual({ kind: "db", from: 3 });
    expect(at("db.us|").info).toEqual({ kind: "db", from: 3 });
  });

  it("completes collection methods after db.coll. and db.getCollection()", () => {
    expect(at("db.users.|").info).toEqual({ kind: "collection", from: 9 });
    expect(at("db.users.fi|").info).toEqual({ kind: "collection", from: 9 });
    expect(at('db.getCollection("x").|').info.kind).toBe("collection");
    expect(at('db["x"].|').info.kind).toBe("collection");
  });

  it("completes cursor methods after a call in a chain", () => {
    expect(at("db.users.find({}).|").info.kind).toBe("cursor");
    expect(at("db.users.find({ a: (1) }).sort({ a: 1 }).|").info.kind).toBe("cursor");
    expect(at("db.users.find({\n  a: 1\n})\n  .|").info.kind).toBe("cursor");
  });

  it("completes database names after use", () => {
    expect(at("use |").info).toEqual({ kind: "use", from: 4 });
    expect(at("db.a.find();\nuse ad|").info.kind).toBe("use");
  });

  it("completes keys inside object literals with the collection", () => {
    expect(at("db.users.find({ |").info).toEqual({ kind: "key", from: 16, collection: "users" });
    expect(at("db.users.find({ a: 1, $|").info).toMatchObject({ kind: "key", collection: "users" });
    expect(at('db.getCollection("my-coll").find({ |').info).toMatchObject({
      kind: "key",
      collection: "my-coll",
    });
    expect(at("db.users.updateOne({ a: 1 }, { $set: { |").info.kind).toBe("key");
  });

  it("does not complete keys at value positions, arrays, strings or comments", () => {
    expect(at("db.users.find({ a: |").info.kind).toBe("none");
    expect(at("db.users.aggregate([ |").info.kind).toBe("none");
    expect(at('db.users.find({ a: "x.|').info.kind).toBe("none");
    expect(at("// db.|").info.kind).toBe("none");
    expect(at("foo.|").info.kind).toBe("none");
  });
});

describe("collectionOf", () => {
  it("reads the three target forms and ignores db methods", () => {
    expect(collectionOf("db.users.find()")).toBe("users");
    expect(collectionOf('db.getCollection("a.b").find()')).toBe("a.b");
    expect(collectionOf("db['x y'].find()")).toBe("x y");
    expect(collectionOf("db.getCollectionNames()")).toBeNull();
    expect(collectionOf("// note\ndb.users.find()")).toBe("users");
    expect(collectionOf("use x")).toBeNull();
  });
});
