import type { DbObject } from "@/types/ipc";

function join(parts: (string | null | undefined)[]): string {
  return JSON.stringify(parts.map((part) => part ?? null));
}

export function connectionRowId(connectionId: string): string {
  return join(["connection", connectionId]);
}

export function databaseRowId(connectionId: string, database: string): string {
  return join(["database", connectionId, database]);
}

export function groupRowId(connectionId: string, database: string, label: string): string {
  return join(["group", connectionId, database, label]);
}

export function objectRowId(connectionId: string, object: DbObject): string {
  return join(["object", connectionId, object.database, object.schema, object.kind, object.name]);
}

export function columnRowId(connectionId: string, object: DbObject, column: string): string {
  return join([
    "column",
    connectionId,
    object.database,
    object.schema,
    object.kind,
    object.name,
    column,
  ]);
}

export function savedGroupRowId(connectionId: string): string {
  return join(["saved-group", connectionId]);
}

export function savedQueryRowId(queryId: string): string {
  return join(["saved-query", queryId]);
}
