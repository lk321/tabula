import type { CellValue, ColumnKind } from "@/types/ipc";

export type ParseResult = { ok: true; value: CellValue } | { ok: false; error: string };

const INTEGER = /^[+-]?\d+$/;
const DECIMAL = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/;
const MULTILINE_KINDS = new Set<ColumnKind>(["text", "json", "other"]);
const LONG_TEXT = 80;

export function isMultiline(kind: ColumnKind, value: CellValue): boolean {
  if (!MULTILINE_KINDS.has(kind) || typeof value !== "string") return kind === "json";
  return value.length > LONG_TEXT || value.includes("\n");
}

export function parseInput(text: string, kind: ColumnKind): ParseResult {
  switch (kind) {
    case "integer": {
      const trimmed = text.trim();
      if (trimmed === "") return { ok: true, value: null };
      if (!INTEGER.test(trimmed)) return { ok: false, error: "Enter a whole number" };
      const parsed = Number(trimmed);
      return { ok: true, value: Number.isSafeInteger(parsed) ? parsed : trimmed };
    }
    case "float": {
      const trimmed = text.trim();
      if (trimmed === "") return { ok: true, value: null };
      if (!DECIMAL.test(trimmed)) return { ok: false, error: "Enter a number" };
      return { ok: true, value: Number(trimmed) };
    }
    case "decimal": {
      const trimmed = text.trim();
      if (trimmed === "") return { ok: true, value: null };
      if (!DECIMAL.test(trimmed)) return { ok: false, error: "Enter a number" };
      return { ok: true, value: trimmed };
    }
    case "bool": {
      const lowered = text.trim().toLowerCase();
      if (lowered === "") return { ok: true, value: null };
      if (["true", "1", "t", "yes"].includes(lowered)) return { ok: true, value: true };
      if (["false", "0", "f", "no"].includes(lowered)) return { ok: true, value: false };
      return { ok: false, error: "Enter true or false" };
    }
    case "date":
    case "time":
    case "dateTime":
    case "dateTimeTz":
    case "uuid":
      return { ok: true, value: text.trim() === "" ? null : text.trim() };
    default:
      return { ok: true, value: text };
  }
}

export function toggleBool(value: CellValue): boolean {
  if (typeof value === "boolean") return !value;
  if (typeof value === "number") return value === 0;
  return value !== "true" && value !== "1";
}
