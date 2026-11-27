import { acceptCompletion } from "@codemirror/autocomplete";
import { Prec, type Extension } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { sql, type SQLDialect } from "@codemirror/lang-sql";

import type { ColumnInfo, DbObject, ObjectRef } from "@/types/ipc";
import { schemaCompletionSource } from "./completionSource";

export interface SqlLanguageOptions {
  dialect: SQLDialect;
  database: string | null;
  loadTables: (database: string) => Promise<DbObject[]>;
  loadColumns: (object: ObjectRef) => Promise<ColumnInfo[]>;
}

export function sqlLanguage(options: SqlLanguageOptions): Extension {
  return [
    sql({ dialect: options.dialect, upperCaseKeywords: true }),
    options.dialect.language.data.of({ autocomplete: schemaCompletionSource(options) }),
    Prec.highest(keymap.of([{ key: "Tab", run: acceptCompletion }])),
  ];
}
