import type { CellValue, ColumnKind, Engine, ResultSet } from "@/types/ipc";

export type QuoteStyle = "backtick" | "bracket" | "double";

export type ExportFormat = "csv" | "json" | "sql";

const NUMERIC_KINDS: ReadonlySet<ColumnKind> = new Set(["integer", "float", "decimal"]);
const NUMERIC_TEXT = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;
const HEX_BINARY = /^0x(?:[0-9a-fA-F]{2})*$/;
const CSV_SPECIAL = /[",\r\n]/;

export function quoteStyleFor(engine: Engine): QuoteStyle {
  switch (engine) {
    case "mysql":
      return "backtick";
    case "mssql":
      return "bracket";
    default:
      return "double";
  }
}

function csvField(value: CellValue): string {
  if (value === null) return "";
  const text = String(value);
  return CSV_SPECIAL.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
}

export function toCsv(result: ResultSet): string {
  const width = result.columns.length;
  const lines: string[] = new Array<string>(result.rows.length + 1);
  lines[0] = result.columns.map((column) => csvField(column.name)).join(",");
  for (let r = 0; r < result.rows.length; r++) {
    const row = result.rows[r];
    const fields: string[] = new Array<string>(width);
    for (let c = 0; c < width; c++) fields[c] = csvField(row[c]);
    lines[r + 1] = fields.join(",");
  }
  return lines.join("\r\n");
}

function uniqueKeys(names: readonly string[]): string[] {
  const used = new Set<string>();
  const counts = new Map<string, number>();
  return names.map((name) => {
    let key = name;
    let count = counts.get(name) ?? 0;
    while (used.has(key)) {
      count += 1;
      key = `${name}_${String(count + 1)}`;
    }
    counts.set(name, count);
    used.add(key);
    return key;
  });
}

export function toJson(result: ResultSet): string {
  const keys = uniqueKeys(result.columns.map((column) => column.name));
  const records = result.rows.map((row) =>
    Object.fromEntries(keys.map((key, index) => [key, row[index]])),
  );
  return JSON.stringify(records, null, 2);
}

function quoteIdentifier(name: string, style: QuoteStyle): string {
  switch (style) {
    case "backtick":
      return `\`${name.replaceAll("`", "``")}\``;
    case "bracket":
      return `[${name.replaceAll("]", "]]")}]`;
    case "double":
      return `"${name.replaceAll('"', '""')}"`;
  }
}

function quoteTable(table: string, style: QuoteStyle): string {
  return table
    .split(".")
    .map((part) => quoteIdentifier(part, style))
    .join(".");
}

function quoteString(text: string): string {
  return `'${text.replaceAll("'", "''")}'`;
}

function sqlLiteral(value: CellValue, kind: ColumnKind): string {
  if (value === null) return "NULL";
  if (typeof value === "boolean") return value ? "TRUE" : "FALSE";
  if (kind === "bool" && (value === 1 || value === 0 || value === "1" || value === "0")) {
    return Number(value) === 1 ? "TRUE" : "FALSE";
  }
  if (NUMERIC_KINDS.has(kind)) {
    if (typeof value === "number" && Number.isFinite(value)) return String(value);
    if (typeof value === "string" && NUMERIC_TEXT.test(value) && Number.isFinite(Number(value))) {
      return value;
    }
  }
  const text = String(value);
  if (kind === "binary" && HEX_BINARY.test(text)) return `X'${text.slice(2)}'`;
  return quoteString(text);
}

export function toInserts(result: ResultSet, table: string, quote: QuoteStyle): string {
  const columns = result.columns.map((column) => quoteIdentifier(column.name, quote)).join(", ");
  const prefix = `INSERT INTO ${quoteTable(table, quote)} (${columns}) VALUES (`;
  const kinds = result.columns.map((column) => column.kind);
  const statements: string[] = new Array<string>(result.rows.length);
  for (let r = 0; r < result.rows.length; r++) {
    const row = result.rows[r];
    const literals: string[] = new Array<string>(kinds.length);
    for (let c = 0; c < kinds.length; c++) literals[c] = sqlLiteral(row[c], kinds[c]);
    statements[r] = `${prefix}${literals.join(", ")});`;
  }
  return statements.join("\n");
}

export function formatResult(
  result: ResultSet,
  format: ExportFormat,
  table: string,
  quote: QuoteStyle,
): string {
  switch (format) {
    case "csv":
      return toCsv(result);
    case "json":
      return toJson(result);
    case "sql":
      return toInserts(result, table, quote);
  }
}
