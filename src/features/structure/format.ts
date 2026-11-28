import { objectLabel } from "@/features/workspace/tabs";
import type { ForeignKeyInfo, ObjectKind } from "@/types/ipc";

export function joinColumns(columns: readonly string[]): string {
  return columns.join(", ");
}

export function fkTargetLabel(key: ForeignKeyInfo): string {
  return `${objectLabel(key.referenced)}(${joinColumns(key.referencedColumns)})`;
}

export function fkActionBadges(key: ForeignKeyInfo): string[] {
  const badges: string[] = [];
  if (key.onDelete) badges.push(`ON DELETE ${key.onDelete}`);
  if (key.onUpdate) badges.push(`ON UPDATE ${key.onUpdate}`);
  return badges;
}

export function indexBadges(index: { unique: boolean; primary: boolean }): string[] {
  if (index.primary) return ["primary", "unique"];
  return index.unique ? ["unique"] : [];
}

export function hasKeys(kind: ObjectKind): boolean {
  return kind === "table";
}

export function hasColumns(kind: ObjectKind): boolean {
  return kind === "table" || kind === "view";
}
