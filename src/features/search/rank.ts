import { matchScore, normalizeTerm } from "@/lib/match";
import type { ConnectionConfig, DbObject } from "@/types/ipc";

export interface DatabaseEntry {
  connectionId: string;
  connectionName: string;
  name: string;
}

function byScoreThenName<T>(
  items: T[],
  nameOf: (item: T) => string,
  scoreOf: (item: T) => number,
): T[] {
  const scored: { item: T; score: number; name: string }[] = [];
  for (const item of items) {
    const score = scoreOf(item);
    if (Number.isFinite(score)) scored.push({ item, score, name: nameOf(item) });
  }
  scored.sort((a, b) => a.score - b.score || a.name.localeCompare(b.name));
  return scored.map((entry) => entry.item);
}

export function rankConnections(connections: ConnectionConfig[], term: string): ConnectionConfig[] {
  const normalized = normalizeTerm(term);
  return byScoreThenName(
    connections,
    (connection) => connection.name,
    (connection) =>
      normalized === ""
        ? 0
        : Math.min(
            matchScore(connection.name, normalized),
            matchScore(connection.host, normalized),
          ),
  );
}

export function rankDatabases(entries: DatabaseEntry[], term: string): DatabaseEntry[] {
  const normalized = normalizeTerm(term);
  if (normalized === "") return [];
  return byScoreThenName(
    entries,
    (entry) => entry.name,
    (entry) => matchScore(entry.name, normalized),
  );
}

export function connectionItemId(connectionId: string): string {
  return `connection:${connectionId}`;
}

export function databaseItemId(entry: DatabaseEntry): string {
  return `database:${entry.connectionId}:${entry.name}`;
}

export function objectItemId(connectionId: string, object: DbObject): string {
  return `object:${connectionId}:${object.kind}:${object.database}:${object.schema ?? ""}:${object.name}`;
}

export function objectSecondary(object: DbObject, connectionName: string): string {
  const location = object.schema ? `${object.database}.${object.schema}` : object.database;
  return `${location} · ${connectionName}`;
}
