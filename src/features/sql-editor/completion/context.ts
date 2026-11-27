import { tokenize, type Token } from "./tokens";

export interface TableRef {
  database?: string;
  schema?: string;
  name: string;
  alias?: string;
}

export type CompletionContextInfo =
  | { kind: "table"; qualifier?: string; parts: string[]; from: number }
  | { kind: "column"; qualifier: string; parts: string[]; from: number }
  | { kind: "general"; from: number }
  | { kind: "none"; from: number };

const TABLE_KEYWORDS = new Set(["from", "join", "into", "update", "table"]);
const REF_KEYWORDS = new Set(["from", "join", "into", "update"]);
const FROM = new Set(["from"]);
const AS = new Set(["as"]);

const CLAUSE_KEYWORDS = new Set([
  "select",
  "where",
  "on",
  "group",
  "order",
  "having",
  "set",
  "values",
  "union",
  "limit",
  "by",
  "using",
]);

const NOT_ALIAS = new Set([
  ...CLAUSE_KEYWORDS,
  "from",
  "join",
  "into",
  "as",
  "inner",
  "left",
  "right",
  "full",
  "cross",
  "outer",
  "natural",
  "straight_join",
  "with",
  "window",
  "for",
  "offset",
  "fetch",
  "output",
  "apply",
  "lateral",
  "partition",
  "except",
  "intersect",
  "update",
  "table",
]);

function wordIs(token: Token | undefined, words: Set<string>): boolean {
  return token?.type === "word" && words.has(token.value.toLowerCase());
}

function isIdent(token: Token | undefined): token is Token {
  return token?.type === "quoted" || token?.type === "word";
}

function isPunct(token: Token | undefined, value: string): boolean {
  return token?.type === "punct" && token.value === value;
}

function readName(tokens: Token[], start: number): { parts: string[]; next: number } | undefined {
  const first = tokens[start];
  if (!isIdent(first) || wordIs(first, NOT_ALIAS)) return undefined;
  const parts = [first.value];
  let i = start + 1;
  while (parts.length < 3 && isPunct(tokens[i], ".")) {
    const part = tokens[i + 1];
    if (!isIdent(part)) break;
    parts.push(part.value);
    i += 2;
  }
  return { parts, next: i };
}

function refFromParts(parts: string[], alias: string | undefined): TableRef {
  const ref: TableRef = { name: parts.at(-1) ?? "" };
  if (parts.length === 3) {
    ref.database = parts[0];
    ref.schema = parts[1];
  } else if (parts.length === 2) {
    ref.schema = parts[0];
  }
  if (alias !== undefined) ref.alias = alias;
  return ref;
}

function readAlias(tokens: Token[], start: number): { alias?: string; next: number } {
  let i = start;
  const explicit = wordIs(tokens[i], AS);
  if (explicit) i++;
  const candidate = tokens.at(i);
  if (candidate?.type === "quoted") return { alias: candidate.value, next: i + 1 };
  if (candidate?.type === "word" && (explicit || !wordIs(candidate, NOT_ALIAS))) {
    return { alias: candidate.value, next: i + 1 };
  }
  return { next: start };
}

export function tableRefs(statement: string): TableRef[] {
  const { tokens } = tokenize(statement);
  const refs: TableRef[] = [];
  let i = 0;
  while (i < tokens.length) {
    const token = tokens[i];
    if (!wordIs(token, REF_KEYWORDS)) {
      i++;
      continue;
    }
    const isFrom = wordIs(token, FROM);
    i++;
    for (;;) {
      const name = readName(tokens, i);
      if (!name) break;
      const alias = readAlias(tokens, name.next);
      refs.push(refFromParts(name.parts, alias.alias));
      i = alias.next;
      if (!isFrom || !isPunct(tokens[i], ",")) break;
      i++;
    }
  }
  return refs;
}

function inFromList(before: Token[], from: number): boolean {
  let depth = 0;
  for (let i = from; i >= 0; i--) {
    const token = before[i];
    if (isPunct(token, ")")) {
      depth++;
    } else if (isPunct(token, "(")) {
      if (depth === 0) return false;
      depth--;
    } else if (depth === 0 && wordIs(token, FROM)) {
      return true;
    } else if (depth === 0 && wordIs(token, CLAUSE_KEYWORDS)) {
      return false;
    }
  }
  return false;
}

export function completionContext(statement: string, offset: number): CompletionContextInfo {
  const { tokens, inLiteral } = tokenize(statement.slice(0, offset));
  if (inLiteral) return { kind: "none", from: offset };
  const last = tokens.at(-1);
  const partial = last?.end === offset && (last.type === "word" || last.open) ? last : undefined;
  const from = partial ? (partial.open ? partial.start + 1 : partial.start) : offset;
  const before = partial ? tokens.slice(0, -1) : tokens;

  const parts: string[] = [];
  let cursor = before.length;
  while (isPunct(before[cursor - 1], ".") && isIdent(before[cursor - 2])) {
    parts.unshift(before[cursor - 2]?.value ?? "");
    cursor -= 2;
  }
  if (parts.length === 0 && isPunct(before.at(-1), ".")) return { kind: "none", from };

  const prev = before[cursor - 1];
  const isTable =
    wordIs(prev, TABLE_KEYWORDS) || (isPunct(prev, ",") && inFromList(before, cursor - 2));
  if (isTable) {
    if (parts.length === 0) return { kind: "table", parts, from };
    return { kind: "table", qualifier: parts.join("."), parts, from };
  }
  if (parts.length > 0) return { kind: "column", qualifier: parts.join("."), parts, from };
  return { kind: "general", from };
}
