import { describe, expect, it } from "vitest";

import type { ForeignKeyInfo } from "@/types/ipc";

import { fkActionBadges, fkTargetLabel, hasColumns, hasKeys, indexBadges } from "./format";

const key: ForeignKeyInfo = {
  name: "fk_child_parent",
  columns: ["tenant", "parent_id"],
  referenced: { database: "shop", schema: "dbo", name: "parent" },
  referencedColumns: ["tenant", "id"],
  onUpdate: null,
  onDelete: "CASCADE",
};

describe("structure format", () => {
  it("labels the foreign key target with schema and ordered columns", () => {
    expect(fkTargetLabel(key)).toBe("dbo.parent(tenant, id)");
    expect(fkTargetLabel({ ...key, referenced: { ...key.referenced, schema: null } })).toBe(
      "parent(tenant, id)",
    );
  });

  it("lists only the foreign key actions that apply", () => {
    expect(fkActionBadges(key)).toEqual(["ON DELETE CASCADE"]);
    expect(fkActionBadges({ ...key, onUpdate: "SET NULL" })).toEqual([
      "ON DELETE CASCADE",
      "ON UPDATE SET NULL",
    ]);
    expect(fkActionBadges({ ...key, onDelete: null })).toEqual([]);
  });

  it("badges primary keys as unique and primary", () => {
    expect(indexBadges({ unique: true, primary: true })).toEqual(["primary", "unique"]);
    expect(indexBadges({ unique: true, primary: false })).toEqual(["unique"]);
    expect(indexBadges({ unique: false, primary: false })).toEqual([]);
  });

  it("knows which kinds have columns and keys", () => {
    expect(hasColumns("view")).toBe(true);
    expect(hasColumns("procedure")).toBe(false);
    expect(hasKeys("table")).toBe(true);
    expect(hasKeys("view")).toBe(false);
  });
});
