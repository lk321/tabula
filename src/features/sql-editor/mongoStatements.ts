import type { Statement } from "./statements";

const OPENERS = "([{";
const CLOSERS = ")]}";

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
  return text.length;
}

function isBlankLineAhead(text: string, newlineAt: number): boolean {
  let i = newlineAt + 1;
  while (i < text.length && /[ \t\r]/.test(text.charAt(i))) i++;
  return text.charAt(i) === "\n";
}

export function mongoDelimiters(text: string): number[] {
  const delimiters: number[] = [];
  let depth = 0;
  let i = 0;
  while (i < text.length) {
    const ch = text.charAt(i);
    const next = text.charAt(i + 1);
    if (ch === "'" || ch === '"' || ch === "`") {
      i = skipQuoted(text, i, ch);
    } else if (ch === "/" && next === "/") {
      const end = text.indexOf("\n", i);
      i = end < 0 ? text.length : end;
    } else if (ch === "/" && next === "*") {
      const end = text.indexOf("*/", i + 2);
      i = end < 0 ? text.length : end + 2;
    } else {
      if (OPENERS.includes(ch)) depth++;
      else if (CLOSERS.includes(ch)) depth = Math.max(0, depth - 1);
      else if (depth === 0 && (ch === ";" || (ch === "\n" && isBlankLineAhead(text, i))))
        delimiters.push(i);
      i++;
    }
  }
  return delimiters;
}

export function splitMongoStatements(text: string): Statement[] {
  const statements: Statement[] = [];
  let start = 0;
  for (const end of [...mongoDelimiters(text), text.length]) {
    let from = start;
    let to = end;
    while (from < to && /\s/.test(text.charAt(from))) from++;
    while (to > from && /\s/.test(text.charAt(to - 1))) to--;
    if (from < to) statements.push({ from, to, text: text.slice(from, to) });
    start = end + 1;
  }
  return statements;
}

export function mongoStatementAt(text: string, pos: number): Statement | null {
  let preceding: Statement | null = null;
  for (const statement of splitMongoStatements(text)) {
    if (pos >= statement.from && pos <= statement.to) return statement;
    if (statement.to < pos) preceding = statement;
  }
  return preceding;
}

export function currentMongoPrefix(text: string, pos: number): string {
  const head = text.slice(0, pos);
  const delimiters = mongoDelimiters(head);
  const last = delimiters.at(-1);
  return last === undefined ? head : head.slice(last + 1);
}
