import type {
  CellValue,
  ColumnInfo,
  ColumnKind,
  FilterOp,
  RowFilter,
  RowQuery,
  SortKey,
} from "@/types/ipc";

export interface FilterDraft {
  id: string;
  column: string;
  op: FilterOp;
  text: string;
  text2: string;
}

export type ValueArity = "none" | "one" | "two" | "many";

export const EMPTY_ROW_QUERY: RowQuery = { filters: [], rawWhere: null, sort: [] };

const ORDERED: FilterOp[] = ["eq", "ne", "lt", "le", "gt", "ge", "between", "in", "notIn"];
const NULLS: FilterOp[] = ["isNull", "isNotNull"];
const PATTERNS: FilterOp[] = ["like", "notLike"];

export const OPERATOR_LABELS: Record<FilterOp, string> = {
  eq: "=",
  ne: "≠",
  lt: "<",
  le: "≤",
  gt: ">",
  ge: "≥",
  like: "LIKE",
  notLike: "NOT LIKE",
  in: "IN",
  notIn: "NOT IN",
  isNull: "IS NULL",
  isNotNull: "IS NOT NULL",
  between: "BETWEEN",
};

export function operatorsFor(kind: ColumnKind): FilterOp[] {
  switch (kind) {
    case "bool":
      return ["eq", "ne", ...NULLS];
    case "text":
    case "uuid":
    case "other":
      return [...PATTERNS, "eq", "ne", "in", "notIn", ...NULLS, "lt", "le", "gt", "ge", "between"];
    case "json":
    case "binary":
      return [...PATTERNS, ...NULLS];
    default:
      return [...ORDERED, ...NULLS];
  }
}

export function defaultOperator(kind: ColumnKind): FilterOp {
  return kind === "text" ? "like" : "eq";
}

export function arityOf(op: FilterOp): ValueArity {
  if (op === "isNull" || op === "isNotNull") return "none";
  if (op === "between") return "two";
  if (op === "in" || op === "notIn") return "many";
  return "one";
}

export function splitList(text: string): string[] {
  const items: string[] = [];
  let current = "";
  let quote: string | null = null;
  for (const ch of text) {
    if (quote !== null) {
      if (ch === quote) quote = null;
      else current += ch;
    } else if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === ",") {
      items.push(current);
      current = "";
    } else {
      current += ch;
    }
  }
  items.push(current);
  return items.map((item) => item.trim()).filter((item) => item !== "");
}

export function parseValue(kind: ColumnKind, text: string): CellValue {
  const trimmed = text.trim();
  if (kind === "bool") return /^(true|1|t|yes)$/i.test(trimmed);
  if (kind === "integer" || kind === "float" || kind === "decimal") {
    const parsed = Number(trimmed);
    const exact = kind === "integer" ? Number.isSafeInteger(parsed) : Number.isFinite(parsed);
    return trimmed !== "" && exact ? parsed : trimmed;
  }
  return text;
}

export function draftToFilter(
  draft: FilterDraft,
  columns: readonly ColumnInfo[],
): RowFilter | null {
  const column = columns.find((candidate) => candidate.name === draft.column);
  if (!column) return null;
  const kind = column.kind;
  const arity = arityOf(draft.op);
  if (arity === "none") return { column: draft.column, op: draft.op, values: [] };
  if (arity === "two") {
    if (draft.text.trim() === "" || draft.text2.trim() === "") return null;
    return {
      column: draft.column,
      op: draft.op,
      values: [parseValue(kind, draft.text), parseValue(kind, draft.text2)],
    };
  }
  if (arity === "many") {
    const items = splitList(draft.text);
    if (items.length === 0) return null;
    return {
      column: draft.column,
      op: draft.op,
      values: items.map((item) => parseValue(kind, item)),
    };
  }
  if (draft.text === "" && !PATTERNS.includes(draft.op)) return null;
  return { column: draft.column, op: draft.op, values: [parseValue(kind, draft.text)] };
}

export function draftsToFilters(
  drafts: readonly FilterDraft[],
  columns: readonly ColumnInfo[],
): RowFilter[] {
  const filters: RowFilter[] = [];
  for (const draft of drafts) {
    const filter = draftToFilter(draft, columns);
    if (filter) filters.push(filter);
  }
  return filters;
}

function display(value: CellValue | undefined): string {
  if (value === null || value === undefined) return "NULL";
  return typeof value === "string" ? `'${value}'` : String(value);
}

export function chipLabel(filter: RowFilter): string {
  const label = OPERATOR_LABELS[filter.op];
  const [first, second] = filter.values;
  switch (arityOf(filter.op)) {
    case "none":
      return `${filter.column} ${label}`;
    case "two":
      return `${filter.column} ${label} ${display(first)} AND ${display(second)}`;
    case "many":
      return `${filter.column} ${label} (${filter.values.map(display).join(", ")})`;
    default:
      return `${filter.column} ${label} ${display(first)}`;
  }
}

export function activeFilterCount(query: RowQuery): number {
  const raw = query.rawWhere !== null && query.rawWhere.trim() !== "" ? 1 : 0;
  return query.filters.length + raw;
}

export function cycleSort(sort: readonly SortKey[], column: string, additive: boolean): SortKey[] {
  const current = sort.find((key) => key.column === column);
  const others = sort.filter((key) => key.column !== column);
  if (!current) {
    const added = { column, descending: false };
    return additive ? [...others, added] : [added];
  }
  if (!current.descending) {
    const flipped = { column, descending: true };
    return additive ? sort.map((key) => (key.column === column ? flipped : key)) : [flipped];
  }
  return additive ? others : [];
}

export function sortIndex(sort: readonly SortKey[], column: string): number | null {
  const index = sort.findIndex((key) => key.column === column);
  return index < 0 ? null : index + 1;
}

function cellText(value: CellValue | undefined): string {
  return value === null || value === undefined ? "" : String(value);
}

export function filterToDraft(filter: RowFilter, id: string): FilterDraft {
  const [first, second] = filter.values;
  const base = { id, column: filter.column, op: filter.op };
  if (arityOf(filter.op) === "many") {
    return { ...base, text: filter.values.map(cellText).join(", "), text2: "" };
  }
  return { ...base, text: cellText(first), text2: cellText(second) };
}
