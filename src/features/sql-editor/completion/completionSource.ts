import type {
  Completion,
  CompletionContext,
  CompletionResult,
  CompletionSource,
} from "@codemirror/autocomplete";

import type { ColumnInfo, DbObject, ObjectRef } from "../../../types/ipc";
import { statementAt } from "../statements";
import { completionContext, tableRefs, type TableRef } from "./context";

export interface SchemaSourceOptions {
  database: string | null;
  loadTables: (database: string) => Promise<DbObject[]>;
  loadColumns: (object: ObjectRef) => Promise<ColumnInfo[]>;
}

const WORD_FILTER = /^[\p{L}\p{N}_$#@]*$/u;
const COLUMN_BOOST = 2;
const TABLE_BOOST = 1;

interface Loader {
  tables: (database: string) => Promise<DbObject[]>;
  columns: (object: ObjectRef) => Promise<ColumnInfo[]>;
}

function createLoader(options: SchemaSourceOptions): Loader {
  const tableCalls = new Map<string, Promise<DbObject[]>>();
  const columnCalls = new Map<string, Promise<ColumnInfo[]>>();
  return {
    tables(database) {
      const key = database.toLowerCase();
      let call = tableCalls.get(key);
      if (!call) {
        call = options.loadTables(database).catch((): DbObject[] => []);
        tableCalls.set(key, call);
      }
      return call;
    },
    columns(object) {
      const key = `${object.database}\u0000${object.schema ?? ""}\u0000${object.name}`;
      let call = columnCalls.get(key);
      if (!call) {
        call = options.loadColumns(object).catch((): ColumnInfo[] => []);
        columnCalls.set(key, call);
      }
      return call;
    },
  };
}

function eq(a: string | null | undefined, b: string | null | undefined): boolean {
  return (a ?? "").toLowerCase() === (b ?? "").toLowerCase();
}

function pickPreferred(matches: DbObject[]): DbObject | undefined {
  return matches.find((object) => eq(object.schema, "dbo")) ?? matches[0];
}

async function resolveRef(
  ref: TableRef,
  options: SchemaSourceOptions,
  loader: Loader,
): Promise<DbObject | undefined> {
  const database = ref.database ?? options.database;
  if (database !== null) {
    const tables = await loader.tables(database);
    const named = tables.filter((object) => eq(object.name, ref.name));
    const matches =
      ref.schema === undefined ? named : named.filter((o) => eq(o.schema, ref.schema));
    const found = pickPreferred(matches);
    if (found || ref.database !== undefined || ref.schema === undefined) return found;
  }
  if (ref.schema === undefined) return undefined;
  const tables = await loader.tables(ref.schema);
  return pickPreferred(tables.filter((object) => eq(object.name, ref.name)));
}

function refMatchesQualifier(ref: TableRef, parts: string[]): boolean {
  if (parts.length === 1 && ref.alias !== undefined && eq(ref.alias, parts[0])) return true;
  const refParts = [ref.database, ref.schema, ref.name].filter(
    (part): part is string => part !== undefined,
  );
  if (parts.length > refParts.length) return false;
  const tail = refParts.slice(refParts.length - parts.length);
  return tail.every((part, index) => eq(part, parts[index]));
}

function objectLabel(object: DbObject, qualified: boolean): string {
  if (!qualified && object.schema !== null && !eq(object.schema, "dbo")) {
    return `${object.schema}.${object.name}`;
  }
  return object.name;
}

function tableCompletions(objects: DbObject[], qualified: boolean): Completion[] {
  const seen = new Set<string>();
  const completions: Completion[] = [];
  for (const object of objects) {
    if (object.kind !== "table" && object.kind !== "view") continue;
    const label = objectLabel(object, qualified);
    const key = `${label.toLowerCase()}\u0000${object.kind}`;
    if (seen.has(key)) continue;
    seen.add(key);
    completions.push({
      label,
      type: object.kind,
      detail: object.schema ?? object.database,
      boost: TABLE_BOOST,
    });
  }
  return completions;
}

function columnCompletions(columns: ColumnInfo[], owner: string | undefined): Completion[] {
  return columns.map((column) => ({
    label: column.name,
    type: "property",
    detail: owner === undefined ? column.dataType : `${column.dataType} · ${owner}`,
    boost: COLUMN_BOOST,
  }));
}

async function qualifiedTables(
  parts: string[],
  options: SchemaSourceOptions,
  loader: Loader,
): Promise<Completion[]> {
  const first = parts[0];
  if (parts.length === 0) return [];
  if (parts.length >= 2) {
    const second = parts[1];
    const tables = await loader.tables(first);
    return tableCompletions(
      tables.filter((object) => eq(object.schema, second)),
      true,
    );
  }
  if (options.database !== null) {
    const local = await loader.tables(options.database);
    const inSchema = local.filter((object) => eq(object.schema, first));
    if (inSchema.length > 0) return tableCompletions(inSchema, true);
  }
  return tableCompletions(await loader.tables(first), true);
}

async function referencedColumns(
  refs: TableRef[],
  options: SchemaSourceOptions,
  loader: Loader,
): Promise<Completion[]> {
  const groups = await Promise.all(
    refs.map(async (ref) => {
      const object = await resolveRef(ref, options, loader);
      if (!object) return [];
      const columns = await loader.columns({
        database: object.database,
        schema: object.schema,
        name: object.name,
      });
      return columnCompletions(columns, ref.alias ?? ref.name);
    }),
  );
  return groups.flat();
}

function currentStatement(text: string, pos: number): { text: string; offset: number } {
  const statement = statementAt(text, pos);
  if (!statement) return { text: "", offset: 0 };
  if (pos >= statement.from && pos <= statement.to) {
    return { text: statement.text, offset: pos - statement.from };
  }
  const gap = text.slice(statement.to, pos);
  if (pos > statement.to && /^\s*$/.test(gap) && !/\n[ \t\r]*\n/.test(gap)) {
    return { text: text.slice(statement.from, pos), offset: pos - statement.from };
  }
  return { text: "", offset: 0 };
}

async function compute(
  context: CompletionContext,
  options: SchemaSourceOptions,
): Promise<CompletionResult | null> {
  const text = context.state.doc.toString();
  const statement = currentStatement(text, context.pos);
  const info = completionContext(statement.text, statement.offset);
  if (info.kind === "none") return null;
  const loader = createLoader(options);
  const from = context.pos - (statement.offset - info.from);
  let completions: Completion[] = [];

  if (info.kind === "table") {
    if (info.parts.length > 0) {
      completions = await qualifiedTables(info.parts, options, loader);
    } else if (options.database !== null) {
      completions = tableCompletions(await loader.tables(options.database), false);
    }
  } else if (info.kind === "column") {
    const refs = tableRefs(statement.text).filter((ref) => refMatchesQualifier(ref, info.parts));
    completions = await referencedColumns(refs, options, loader);
  } else {
    if (from === context.pos && !context.explicit) return null;
    const [columns, tables] = await Promise.all([
      referencedColumns(tableRefs(statement.text), options, loader),
      options.database === null ? [] : loader.tables(options.database),
    ]);
    completions = [...columns, ...tableCompletions(tables, false)];
  }

  if (completions.length === 0) return null;
  return { from, options: completions, validFor: WORD_FILTER };
}

export function schemaCompletionSource(options: SchemaSourceOptions): CompletionSource {
  return async (context) => {
    try {
      return await compute(context, options);
    } catch {
      return null;
    }
  };
}
