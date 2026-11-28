import type {
  Completion,
  CompletionContext,
  CompletionResult,
  CompletionSource,
} from "@codemirror/autocomplete";

import type { ColumnInfo } from "../../../types/ipc";
import {
  barContext,
  FILTER_LOGICAL,
  FILTER_OPERATORS,
  PROJECTION_VALUES,
  SORT_VALUES,
  type BarContextInfo,
  type BarKind,
} from "./barContext";

export interface BarSourceOptions {
  kind: BarKind;
  loadFields: () => Promise<ColumnInfo[]>;
}

const WORD_FILTER = /^[-\w$]*$/;
const FIELD_BOOST = 3;

function keywords(labels: readonly string[]): Completion[] {
  return labels.map((label) => ({ label, type: "keyword" }));
}

function valueCompletions(kind: BarKind): Completion[] {
  if (kind === "projection") return keywords(PROJECTION_VALUES);
  if (kind === "sort") return keywords(SORT_VALUES);
  return [];
}

async function keyCompletions(
  options: BarSourceOptions,
  info: Extract<BarContextInfo, { kind: "key" }>,
): Promise<Completion[]> {
  if (options.kind === "filter" && info.level === "field") {
    return keywords(FILTER_OPERATORS);
  }
  const columns = await options.loadFields();
  const fields: Completion[] = columns.map((column) => ({
    label: column.name,
    type: "property",
    detail: column.dataType,
    boost: FIELD_BOOST,
  }));
  return options.kind === "filter" ? [...fields, ...keywords(FILTER_LOGICAL)] : fields;
}

async function compute(
  context: CompletionContext,
  options: BarSourceOptions,
): Promise<CompletionResult | null> {
  const prefix = context.state.sliceDoc(0, context.pos);
  const info = barContext(prefix);
  if (info.kind === "none") return null;
  const from = context.pos - (prefix.length - info.from);
  const completions =
    info.kind === "key" ? await keyCompletions(options, info) : valueCompletions(options.kind);
  if (completions.length === 0) return null;
  return { from, options: completions, validFor: WORD_FILTER };
}

export function barCompletionSource(options: BarSourceOptions): CompletionSource {
  return async (context) => {
    try {
      return await compute(context, options);
    } catch {
      return null;
    }
  };
}
