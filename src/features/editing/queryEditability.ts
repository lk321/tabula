import type { Engine, ObjectRef, ResultSet, SelectSource, TableStructure } from "@/types/ipc";

import { judge, type Editability } from "./useEditability";

export interface QueryEditability {
  editability: Editability;
  editableColumns: boolean[];
}

export function sourceObject(
  engine: Engine,
  database: string | null,
  table: readonly string[],
): ObjectRef | null {
  const name = table.at(-1);
  if (name === undefined || table.includes("")) return null;
  const qualifiers = table.slice(0, -1);
  switch (engine) {
    case "mysql": {
      const db = qualifiers.length === 1 ? qualifiers[0] : database;
      return qualifiers.length > 1 || db === null ? null : { database: db, schema: null, name };
    }
    case "sqlite":
      return qualifiers.length > 1
        ? null
        : { database: qualifiers[0] ?? "main", schema: null, name };
    case "postgres":
      return qualifiers.length > 1 || database === null
        ? null
        : { database, schema: qualifiers[0] ?? null, name };
    case "mssql": {
      // ponytail: unqualified names fall back to dbo, resolve the login's default schema if users hit it
      const db = qualifiers.length === 2 ? qualifiers[0] : database;
      return qualifiers.length > 2 || db === null
        ? null
        : { database: db, schema: qualifiers.at(-1) ?? null, name };
    }
    case "mongo":
      return null;
  }
}

function folded(name: string): string {
  return name.toLowerCase();
}

export function judgeQuery(
  structure: TableStructure,
  source: SelectSource,
  result: ResultSet,
): QueryEditability {
  const known = new Set(structure.columns.map((column) => column.name));
  const picked = new Set(source.columns);
  const blocked = new Set(source.aliases.map(folded));
  const counts = new Map<string, number>();
  for (const column of result.columns) {
    const name = folded(column.name);
    counts.set(name, (counts.get(name) ?? 0) + 1);
  }
  const editableColumns = result.columns.map(
    ({ name }) =>
      known.has(name) &&
      (source.wildcard || picked.has(name)) &&
      !blocked.has(folded(name)) &&
      counts.get(folded(name)) === 1,
  );
  const base = judge(structure);
  if (base.status !== "editable") return { editability: base, editableColumns };
  const usable = new Set(
    result.columns.filter((_, index) => editableColumns[index]).map((c) => c.name),
  );
  const missing = base.keyColumns.filter((key) => !usable.has(key));
  if (missing.length === 0) return { editability: base, editableColumns };
  return {
    editability: {
      status: "readonly",
      reason: `Select the key column ${missing.join(", ")} to edit`,
    },
    editableColumns,
  };
}
