import type { CellValue, ColumnKind } from "@/types/ipc";

const NUMERIC_KINDS = new Set<ColumnKind>(["integer", "float", "decimal"]);

const INITIAL_WIDTHS: Partial<Record<ColumnKind, number>> = {
  integer: 110,
  float: 110,
  decimal: 110,
  bool: 70,
  date: 170,
  time: 170,
  dateTime: 170,
  dateTimeTz: 170,
  uuid: 290,
};

const DEFAULT_WIDTH = 200;

export function formatCell(value: CellValue, kind: ColumnKind): string {
  if (value === null) return "NULL";
  if (typeof value === "boolean") return value ? "true" : "false";
  if (kind === "bool" && typeof value === "number") return value === 0 ? "false" : "true";
  return String(value);
}

export function isNumericKind(kind: ColumnKind): boolean {
  return NUMERIC_KINDS.has(kind);
}

export function initialWidth(kind: ColumnKind): number {
  return INITIAL_WIDTHS[kind] ?? DEFAULT_WIDTH;
}
