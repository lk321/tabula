export type BarKind = "filter" | "projection" | "sort";

export type BarContextInfo =
  | { kind: "none" }
  | { kind: "key"; from: number; level: "root" | "field" }
  | { kind: "value"; from: number };

interface Frame {
  open: "{" | "[";
  owner: string | null;
}

const OWNER = /(["']?)([\w$.]+)\1\s*:$/;
const WORD = /[\w$]*$/;
const SIGNED_WORD = /[-\w$]*$/;
const CLOSERS: Record<string, string> = { "}": "{", "]": "[" };

export const FILTER_LOGICAL = ["$and", "$or", "$nor", "$expr", "$text", "$where", "$comment"];
export const FILTER_OPERATORS = [
  "$eq",
  "$ne",
  "$gt",
  "$gte",
  "$lt",
  "$lte",
  "$in",
  "$nin",
  "$exists",
  "$regex",
  "$not",
  "$elemMatch",
  "$size",
  "$type",
  "$all",
  "$mod",
  "$options",
];
export const PROJECTION_VALUES = ["1", "0"];
export const SORT_VALUES = ["1", "-1"];

function skipString(text: string, start: number): number {
  const quote = text.charAt(start);
  let i = start + 1;
  while (i < text.length) {
    const ch = text.charAt(i);
    if (ch === "\\") i += 2;
    else if (ch === quote) return i + 1;
    else i++;
  }
  return -1;
}

function frames(text: string): Frame[] | null {
  const stack: Frame[] = [];
  let i = 0;
  while (i < text.length) {
    const ch = text.charAt(i);
    if (ch === '"' || ch === "'") {
      const end = skipString(text, i);
      if (end < 0) return null;
      i = end;
      continue;
    }
    if (ch === "{" || ch === "[") {
      const before = text.slice(0, i).trimEnd();
      const owner = OWNER.exec(before)?.[2] ?? null;
      stack.push({ open: ch, owner });
    } else if (ch in CLOSERS && stack.at(-1)?.open === CLOSERS[ch]) {
      stack.pop();
    }
    i++;
  }
  return stack;
}

function keyLevel(stack: readonly Frame[]): "root" | "field" {
  const frame = stack.at(-1);
  const parent = stack.at(-2);
  if (!frame || !parent || parent.open === "[") return "root";
  const owner = frame.owner;
  if (owner === null || owner === "$elemMatch") return "root";
  return "field";
}

export function barContext(prefix: string): BarContextInfo {
  const stack = frames(prefix);
  const top = stack?.at(-1);
  if (!stack || top?.open !== "{") return { kind: "none" };
  const word = WORD.exec(prefix)?.[0] ?? "";
  const from = prefix.length - word.length;
  const last = prefix.slice(0, from).trimEnd().at(-1);
  if (last === "{" || last === ",") return { kind: "key", from, level: keyLevel(stack) };
  const signed = SIGNED_WORD.exec(prefix)?.[0] ?? "";
  const valueFrom = prefix.length - signed.length;
  if (prefix.slice(0, valueFrom).trimEnd().endsWith(":")) return { kind: "value", from: valueFrom };
  return { kind: "none" };
}
