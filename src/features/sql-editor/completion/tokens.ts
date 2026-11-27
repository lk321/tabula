export interface Token {
  type: "word" | "quoted" | "punct" | "other";
  value: string;
  start: number;
  end: number;
  open: boolean;
}

export interface TokenizeResult {
  tokens: Token[];
  inLiteral: boolean;
}

const WORD = /[\p{L}\p{N}_$#@]/u;

function closerFor(ch: string): string {
  return ch === "[" ? "]" : ch;
}

function readQuoted(text: string, start: number): { end: number; value: string; open: boolean } {
  const close = closerFor(text.charAt(start));
  let value = "";
  let i = start + 1;
  while (i < text.length) {
    const ch = text.charAt(i);
    if (ch === close) {
      if (text.charAt(i + 1) === close) {
        value += close;
        i += 2;
        continue;
      }
      return { end: i + 1, value, open: false };
    }
    value += ch;
    i++;
  }
  return { end: text.length, value, open: true };
}

export function tokenize(text: string): TokenizeResult {
  const tokens: Token[] = [];
  let inLiteral = false;
  let i = 0;
  while (i < text.length) {
    const ch = text.charAt(i);
    const next = text.charAt(i + 1);
    if (/\s/.test(ch)) {
      i++;
    } else if (ch === "-" && next === "-") {
      const end = text.indexOf("\n", i);
      if (end < 0) inLiteral = true;
      i = end < 0 ? text.length : end;
    } else if (ch === "/" && next === "*") {
      const end = text.indexOf("*/", i + 2);
      if (end < 0) inLiteral = true;
      i = end < 0 ? text.length : end + 2;
    } else if (ch === "'") {
      const quoted = readQuoted(text, i);
      if (quoted.open) inLiteral = true;
      i = quoted.end;
    } else if (ch === '"' || ch === "`" || ch === "[") {
      const quoted = readQuoted(text, i);
      tokens.push({
        type: "quoted",
        value: quoted.value,
        start: i,
        end: quoted.end,
        open: quoted.open,
      });
      i = quoted.end;
    } else if (WORD.test(ch)) {
      let end = i + 1;
      while (end < text.length && WORD.test(text.charAt(end))) end++;
      tokens.push({ type: "word", value: text.slice(i, end), start: i, end, open: false });
      i = end;
    } else {
      const type = ch === "." || ch === "," || ch === "(" || ch === ")" ? "punct" : "other";
      tokens.push({ type, value: ch, start: i, end: i + 1, open: false });
      i++;
    }
  }
  return { tokens, inLiteral };
}
