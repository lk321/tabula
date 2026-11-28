import type {
  Completion,
  CompletionContext,
  CompletionResult,
  CompletionSource,
} from "@codemirror/autocomplete";

import type { ColumnInfo, DatabaseInfo, DbObject, ObjectRef } from "../../../types/ipc";
import { currentMongoPrefix } from "../mongoStatements";
import { ALL_OPERATORS, COLLECTION_METHODS, CURSOR_METHODS, DB_METHODS } from "./catalog";
import { mongoContext } from "./context";

export interface MongoSourceOptions {
  database: string | null;
  loadTables: (database: string) => Promise<DbObject[]>;
  loadColumns: (object: ObjectRef) => Promise<ColumnInfo[]>;
  loadDatabases: () => Promise<DatabaseInfo[]>;
}

const WORD_FILTER = /^[\w$]*$/;
const FIELD_BOOST = 3;
const COLLECTION_BOOST = 2;
const PLAIN_IDENT = /^[A-Za-z_$][\w$]*$/;

function methods(names: readonly string[]): Completion[] {
  return names.map((label) => ({ label, type: "method" }));
}

function operators(): Completion[] {
  return ALL_OPERATORS.map((label) => ({ label, type: "keyword" }));
}

async function safely<T>(load: () => Promise<T[]>): Promise<T[]> {
  try {
    return await load();
  } catch {
    return [];
  }
}

async function collectionCompletions(options: MongoSourceOptions): Promise<Completion[]> {
  if (options.database === null) return [];
  const database = options.database;
  const objects = await safely(() => options.loadTables(database));
  return objects.map((object) => ({
    label: object.name,
    type: object.kind,
    boost: COLLECTION_BOOST,
    apply: PLAIN_IDENT.test(object.name)
      ? undefined
      : `getCollection(${JSON.stringify(object.name)})`,
  }));
}

async function fieldCompletions(
  options: MongoSourceOptions,
  collection: string | null,
): Promise<Completion[]> {
  if (options.database === null || collection === null) return [];
  const object: ObjectRef = { database: options.database, schema: null, name: collection };
  const columns = await safely(() => options.loadColumns(object));
  return columns.map((column) => ({
    label: column.name,
    type: "property",
    detail: column.dataType,
    boost: FIELD_BOOST,
  }));
}

async function compute(
  context: CompletionContext,
  options: MongoSourceOptions,
): Promise<CompletionResult | null> {
  const text = context.state.doc.toString();
  const prefix = currentMongoPrefix(text, context.pos);
  const info = mongoContext(prefix);
  if (info.kind === "none") return null;
  const offset = prefix.length - info.from;
  const from = context.pos - offset;
  let completions: Completion[] = [];
  if (info.kind === "use") {
    const databases = await safely(options.loadDatabases);
    completions = databases.map((database) => ({ label: database.name, type: "namespace" }));
  } else if (info.kind === "db") {
    completions = [...methods(DB_METHODS), ...(await collectionCompletions(options))];
  } else if (info.kind === "collection") {
    completions = methods(COLLECTION_METHODS);
  } else if (info.kind === "cursor") {
    completions = methods(CURSOR_METHODS);
  } else {
    if (from === context.pos && !context.explicit) return null;
    const fields = await fieldCompletions(options, info.collection);
    completions = [...fields, ...operators()];
  }
  if (completions.length === 0) return null;
  return { from, options: completions, validFor: WORD_FILTER };
}

export function mongoCompletionSource(options: MongoSourceOptions): CompletionSource {
  return async (context) => {
    try {
      return await compute(context, options);
    } catch {
      return null;
    }
  };
}
