import type { DocumentQuery } from "@/types/ipc";

export interface FilterBarValues {
  filter: string;
  projection: string;
  sort: string;
}

export type FilterBarField = keyof FilterBarValues;

export interface FilterBarIssue {
  field: FilterBarField;
  message: string;
}

export const EMPTY_FILTER: FilterBarValues = { filter: "", projection: "", sort: "" };

const FIELD_LABELS: Record<FilterBarField, string> = {
  filter: "Filter",
  projection: "Projection",
  sort: "Sort",
};

const FIELDS: FilterBarField[] = ["filter", "projection", "sort"];

export function validateObjectText(text: string): string | null {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  if (!trimmed.startsWith("{") || !trimmed.endsWith("}")) return "must be an object like { }";
  return null;
}

export function validateFilterBar(values: FilterBarValues): FilterBarIssue | null {
  for (const field of FIELDS) {
    const problem = validateObjectText(values[field]);
    if (problem !== null) return { field, message: `${FIELD_LABELS[field]} ${problem}` };
  }
  return null;
}

function orNull(text: string): string | null {
  const trimmed = text.trim();
  return trimmed === "" ? null : trimmed;
}

export function buildSpec(values: FilterBarValues): DocumentQuery {
  return {
    filter: orNull(values.filter),
    projection: orNull(values.projection),
    sort: orNull(values.sort),
  };
}

export function isEmptyFilter(values: FilterBarValues): boolean {
  return FIELDS.every((field) => values[field].trim() === "");
}
