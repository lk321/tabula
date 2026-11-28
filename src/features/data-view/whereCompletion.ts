import type { CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { sql } from "@codemirror/lang-sql";
import type { Extension } from "@codemirror/state";

import { dialectFor } from "@/features/sql-editor/dialects";
import type { ColumnInfo, Engine } from "@/types/ipc";

const KEYWORDS = ["AND", "OR", "NOT", "IN", "LIKE", "BETWEEN", "IS NULL", "IS NOT NULL", "EXISTS"];
const COLUMN_BOOST = 2;
const WORD_FILTER = /^[\w$]*$/;

export function whereCompletionOptions(columns: readonly ColumnInfo[]) {
  return [
    ...columns.map((column) => ({
      label: column.name,
      type: "property",
      detail: column.dataType,
      boost: COLUMN_BOOST,
    })),
    ...KEYWORDS.map((label) => ({ label, type: "keyword" })),
  ];
}

export function whereExtension(
  engine: Engine | undefined,
  columns: readonly ColumnInfo[],
): Extension {
  const dialect = dialectFor(engine);
  const options = whereCompletionOptions(columns);
  const source = (context: CompletionContext): CompletionResult | null => {
    const word = context.matchBefore(/[\w$]*/);
    if (!word || (word.from === word.to && !context.explicit)) return null;
    return { from: word.from, options, validFor: WORD_FILTER };
  };
  return [
    sql({ dialect, upperCaseKeywords: true }),
    dialect.language.data.of({ autocomplete: source }),
  ];
}
