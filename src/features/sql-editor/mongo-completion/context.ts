import { DB_METHODS } from "./catalog";

export type MongoContextInfo =
  | { kind: "use"; from: number }
  | { kind: "db"; from: number }
  | { kind: "collection"; from: number }
  | { kind: "cursor"; from: number }
  | { kind: "key"; from: number; collection: string | null }
  | { kind: "none" };

interface Scan {
  stack: string[];
  pairs: Map<number, number>;
  open: boolean;
}

const IDENT = "[A-Za-z_$][\\w$]*";
const DB_METHOD_SET: ReadonlySet<string> = new Set(DB_METHODS);
const LEADING_NOISE = /^(?:\s|\/\/[^\n]*\n|\/\*[\s\S]*?\*\/)+/;
const CLOSE_TO_OPEN: Record<string, string> = { ")": "(", "]": "[", "}": "{" };

function skipQuoted(text: string, start: number, quote: string): number {
  let i = start + 1;
  while (i < text.length) {
    const ch = text.charAt(i);
    if (ch === "\\") {
      i += 2;
      continue;
    }
    if (ch === quote) return i + 1;
    i++;
  }
  return -1;
}

function scan(text: string): Scan {
  const stack: { ch: string; pos: number }[] = [];
  const pairs = new Map<number, number>();
  let i = 0;
  while (i < text.length) {
    const ch = text.charAt(i);
    const next = text.charAt(i + 1);
    if (ch === "'" || ch === '"' || ch === "`") {
      const end = skipQuoted(text, i, ch);
      if (end < 0) return { stack: stack.map((e) => e.ch), pairs, open: true };
      i = end;
    } else if (ch === "/" && next === "/") {
      const end = text.indexOf("\n", i);
      if (end < 0) return { stack: stack.map((e) => e.ch), pairs, open: true };
      i = end;
    } else if (ch === "/" && next === "*") {
      const end = text.indexOf("*/", i + 2);
      if (end < 0) return { stack: stack.map((e) => e.ch), pairs, open: true };
      i = end + 2;
    } else {
      if (ch === "(" || ch === "[" || ch === "{") {
        stack.push({ ch, pos: i });
      } else if (ch in CLOSE_TO_OPEN) {
        const top = stack.at(-1);
        if (top?.ch === CLOSE_TO_OPEN[ch]) {
          stack.pop();
          pairs.set(i, top.pos);
        }
      }
      i++;
    }
  }
  return { stack: stack.map((e) => e.ch), pairs, open: false };
}

export function collectionOf(statement: string): string | null {
  const text = statement.replace(LEADING_NOISE, "");
  const call = /^db\s*\.\s*getCollection\(\s*(['"`])((?:(?!\1).)*)\1\s*\)/.exec(text);
  if (call) return call[2];
  const index = /^db\s*\[\s*(['"`])((?:(?!\1).)*)\1\s*\]/.exec(text);
  if (index) return index[2];
  const dotted = new RegExp(`^db\\s*\\.\\s*(${IDENT})`).exec(text);
  const name = dotted?.[1];
  if (name === undefined || DB_METHOD_SET.has(name)) return null;
  return name;
}

function afterDot(receiver: string, scanned: Scan, from: number) {
  const last = receiver.length - 1;
  if (receiver.endsWith(")")) {
    const open = scanned.pairs.get(last);
    if (open === undefined) return { kind: "none" } as const;
    const head = receiver.slice(0, open);
    const callee = new RegExp(`(${IDENT})\\s*$`).exec(head);
    if (!callee) return { kind: "none" } as const;
    const owner = head.slice(0, head.length - callee[0].length);
    if (callee[1] === "getCollection" && /\bdb\s*\.\s*$/.test(owner)) {
      return { kind: "collection", from } as const;
    }
    return /\.\s*$/.test(owner) ? ({ kind: "cursor", from } as const) : ({ kind: "none" } as const);
  }
  if (receiver.endsWith("]")) {
    const open = scanned.pairs.get(last);
    const isDb = open !== undefined && /\bdb\s*$/.test(receiver.slice(0, open));
    return isDb ? ({ kind: "collection", from } as const) : ({ kind: "none" } as const);
  }
  const ident = new RegExp(`(${IDENT})\\s*$`).exec(receiver);
  if (!ident) return { kind: "none" } as const;
  const owner = receiver.slice(0, receiver.length - ident[0].length);
  if (ident[1] === "db" && !/[\w$.]$/.test(owner)) return { kind: "db", from } as const;
  if (/\bdb\s*\.\s*$/.test(owner)) return { kind: "collection", from } as const;
  return { kind: "none" } as const;
}

export function mongoContext(prefix: string): MongoContextInfo {
  const scanned = scan(prefix);
  if (scanned.open) return { kind: "none" };
  const word = /[\w$]*$/.exec(prefix)?.[0] ?? "";
  const from = prefix.length - word.length;
  const before = prefix.slice(0, from);
  if (/(?:^|\n)[ \t]*use[ \t]+$/.test(before)) return { kind: "use", from };
  const dot = /\s*\.$/.exec(before);
  if (dot) return afterDot(before.slice(0, before.length - dot[0].length), scanned, from);
  const last = before.trimEnd().at(-1);
  if (scanned.stack.at(-1) === "{" && (last === "{" || last === ",")) {
    return { kind: "key", from, collection: collectionOf(prefix) };
  }
  return { kind: "none" };
}
