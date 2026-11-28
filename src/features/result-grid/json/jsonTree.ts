import type { JsonValue } from "@/types/ipc";

export type JsonKind = "object" | "array" | "string" | "number" | "boolean" | "null";

export interface JsonEntry {
  key: string;
  value: JsonValue;
  path: string;
}

export const EXPANDED_DOCUMENT_LIMIT = 50;

export function kindOf(value: JsonValue): JsonKind {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  switch (typeof value) {
    case "string":
      return "string";
    case "number":
      return "number";
    case "boolean":
      return "boolean";
    default:
      return "object";
  }
}

export function isContainer(value: JsonValue): value is JsonValue[] | Record<string, JsonValue> {
  const kind = kindOf(value);
  return kind === "object" || kind === "array";
}

export function childPath(parent: string, key: string): string {
  return `${parent}/${key.replaceAll("~", "~0").replaceAll("/", "~1")}`;
}

export function entriesOf(value: JsonValue, path = ""): JsonEntry[] {
  if (Array.isArray(value)) {
    return value.map((item, index) => ({
      key: String(index),
      value: item,
      path: childPath(path, String(index)),
    }));
  }
  if (value !== null && typeof value === "object") {
    return Object.entries(value).map(([key, item]) => ({
      key,
      value: item,
      path: childPath(path, key),
    }));
  }
  return [];
}

export function summarize(value: JsonValue): string {
  if (Array.isArray(value)) return `[ ${String(value.length)} ]`;
  if (value !== null && typeof value === "object")
    return `{ ${String(Object.keys(value).length)} }`;
  return "";
}

export function nodeId(documentIndex: number, path: string): string {
  return `${String(documentIndex)}:${path}`;
}

export function defaultExpanded(depth: number, documentIndex: number): boolean {
  return depth === 0 && documentIndex < EXPANDED_DOCUMENT_LIMIT;
}

export function isExpanded(
  toggled: ReadonlySet<string>,
  documentIndex: number,
  depth: number,
  path: string,
): boolean {
  return defaultExpanded(depth, documentIndex) !== toggled.has(nodeId(documentIndex, path));
}

export function toggleNode(toggled: ReadonlySet<string>, id: string): Set<string> {
  const next = new Set(toggled);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

export function documentKey(document: JsonValue, index: number): string {
  const id =
    document !== null && typeof document === "object" && !Array.isArray(document)
      ? document._id
      : undefined;
  return `${id === undefined ? "doc" : JSON.stringify(id)}#${String(index)}`;
}

export function scalarText(value: JsonValue): string {
  return JSON.stringify(value);
}
