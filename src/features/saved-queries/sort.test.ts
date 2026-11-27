import { describe, expect, it } from "vitest";

import type { SavedQuery } from "@/types/ipc";

import { queriesForConnection } from "./sort";

function query(id: string, connectionId: string, name: string): SavedQuery {
  return { id, connectionId, database: null, name, sql: "", updatedAt: "" };
}

describe("queriesForConnection", () => {
  it("keeps only the connection's queries sorted by name", () => {
    const all = [query("1", "c1", "b"), query("2", "c2", "a"), query("3", "c1", "A")];
    expect(queriesForConnection(all, "c1").map((q) => q.id)).toEqual(["3", "1"]);
  });
});
