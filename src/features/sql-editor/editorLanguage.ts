import type { Extension } from "@codemirror/state";
import type { QueryClient } from "@tanstack/react-query";

import { ipc, queryKeys } from "@/lib/ipc";
import type { Engine, ObjectRef, QueryLanguage } from "@/types/ipc";

import { sqlLanguage } from "./completion/sqlLanguage";
import { dialectFor } from "./dialects";
import { mongoLanguage } from "./mongo-completion/mongoLanguage";
import { mongoStatementAt } from "./mongoStatements";
import { createStatementHighlight, type StatementLocator } from "./statementHighlight";
import { statementAt } from "./statements";

export interface EditorLanguageInput {
  language: QueryLanguage;
  engine: Engine | undefined;
  database: string | null;
  connectionId: string;
  queryClient: QueryClient;
}

export interface EditorLanguage {
  extensions: Extension[];
  locate: StatementLocator;
}

export function locatorFor(language: QueryLanguage): StatementLocator {
  return language === "mongo" ? mongoStatementAt : statementAt;
}

export function buildEditorLanguage(input: EditorLanguageInput): EditorLanguage {
  const { language, engine, database, connectionId, queryClient } = input;
  const loadTables = (name: string) =>
    queryClient.query({
      queryKey: queryKeys.tables(connectionId, name),
      queryFn: () => ipc.getTables(connectionId, name),
    });
  const loadColumns = (object: ObjectRef) =>
    queryClient.query({
      queryKey: queryKeys.columns(connectionId, object),
      queryFn: () => ipc.getColumns(connectionId, object),
    });
  const locate = locatorFor(language);
  const syntax =
    language === "mongo"
      ? mongoLanguage({
          database,
          loadTables,
          loadColumns,
          loadDatabases: () =>
            queryClient.query({
              queryKey: queryKeys.databases(connectionId),
              queryFn: () => ipc.getDatabases(connectionId),
            }),
        })
      : sqlLanguage({ dialect: dialectFor(engine), database, loadTables, loadColumns });
  return { extensions: [syntax, createStatementHighlight(locate)], locate };
}
