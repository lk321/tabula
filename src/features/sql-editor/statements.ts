export interface Statement {
  from: number;
  to: number;
  text: string;
}

function skipQuoted(text: string, start: number, close: string): number {
  let i = start + 1;
  while (i < text.length) {
    if (text.charAt(i) === close) {
      if (text.charAt(i + 1) === close) {
        i += 2;
        continue;
      }
      return i + 1;
    }
    i++;
  }
  return text.length;
}

function isBlankLineAhead(text: string, newlineAt: number): boolean {
  let i = newlineAt + 1;
  while (i < text.length && /[ \t\r]/.test(text.charAt(i))) i++;
  return text.charAt(i) === "\n";
}

function delimiterPositions(text: string): number[] {
  const delimiters: number[] = [];
  let i = 0;
  while (i < text.length) {
    const ch = text.charAt(i);
    const next = text.charAt(i + 1);
    if (ch === "'" || ch === '"' || ch === "`") {
      i = skipQuoted(text, i, ch);
    } else if (ch === "[") {
      i = skipQuoted(text, i, "]");
    } else if (ch === "-" && next === "-") {
      const end = text.indexOf("\n", i);
      i = end < 0 ? text.length : end;
    } else if (ch === "/" && next === "*") {
      const end = text.indexOf("*/", i + 2);
      i = end < 0 ? text.length : end + 2;
    } else {
      if (ch === ";" || (ch === "\n" && isBlankLineAhead(text, i))) delimiters.push(i);
      i++;
    }
  }
  return delimiters;
}

export function splitStatements(text: string): Statement[] {
  const statements: Statement[] = [];
  let start = 0;
  for (const end of [...delimiterPositions(text), text.length]) {
    let from = start;
    let to = end;
    while (from < to && /\s/.test(text.charAt(from))) from++;
    while (to > from && /\s/.test(text.charAt(to - 1))) to--;
    if (from < to) statements.push({ from, to, text: text.slice(from, to) });
    start = end + 1;
  }
  return statements;
}

export function statementAt(text: string, pos: number): Statement | null {
  let preceding: Statement | null = null;
  for (const statement of splitStatements(text)) {
    if (pos >= statement.from && pos <= statement.to) return statement;
    if (statement.to < pos) preceding = statement;
  }
  return preceding;
}
