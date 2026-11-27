import { matchScore } from "@/lib/match";
import type { ColumnInfo, ConnectionConfig, DatabaseInfo, DbObject } from "@/types/ipc";

import { objectLabel } from "../workspace/tabs";

export interface CachedObject {
  object: DbObject;
  columns: ColumnInfo[] | null;
}

export interface CachedDatabase {
  database: DatabaseInfo;
  objects: CachedObject[] | null;
}

export interface CachedConnection {
  connection: ConnectionConfig;
  databases: CachedDatabase[] | null;
}

export type TreeSnapshot = CachedConnection[];

export interface FilteredObject {
  object: DbObject;
  columns: ColumnInfo[];
}

export interface FilteredDatabase {
  database: DatabaseInfo;
  objects: FilteredObject[];
}

export interface FilteredConnection {
  connection: ConnectionConfig;
  databases: FilteredDatabase[];
}

interface Ranked<T> {
  node: T;
  score: number;
  name: string;
}

function bestScore(own: number, children: Ranked<unknown>[]): number {
  let best = own;
  for (const child of children) {
    if (child.score < best) best = child.score;
  }
  return best;
}

function ordered<T>(items: Ranked<T>[]): T[] {
  return [...items]
    .sort((a, b) => (a.score !== b.score ? a.score - b.score : a.name.localeCompare(b.name)))
    .map((item) => item.node);
}

function filterObjects(objects: CachedObject[], term: string): Ranked<FilteredObject>[] {
  const result: Ranked<FilteredObject>[] = [];
  for (const cached of objects) {
    const name = objectLabel(cached.object);
    const columns: Ranked<ColumnInfo>[] = [];
    for (const column of cached.columns ?? []) {
      const score = matchScore(column.name, term);
      if (Number.isFinite(score)) columns.push({ node: column, score, name: column.name });
    }
    const score = bestScore(matchScore(name, term), columns);
    if (Number.isFinite(score)) {
      result.push({ node: { object: cached.object, columns: ordered(columns) }, score, name });
    }
  }
  return result;
}

function filterDatabases(databases: CachedDatabase[], term: string): Ranked<FilteredDatabase>[] {
  const result: Ranked<FilteredDatabase>[] = [];
  for (const cached of databases) {
    const objects = filterObjects(cached.objects ?? [], term);
    const name = cached.database.name;
    const score = bestScore(matchScore(name, term), objects);
    if (Number.isFinite(score)) {
      result.push({
        node: { database: cached.database, objects: ordered(objects) },
        score,
        name,
      });
    }
  }
  return result;
}

export function filterTree(snapshot: TreeSnapshot, normalizedTerm: string): FilteredConnection[] {
  const result: Ranked<FilteredConnection>[] = [];
  for (const cached of snapshot) {
    const databases = filterDatabases(cached.databases ?? [], normalizedTerm);
    const name = cached.connection.name;
    const score = bestScore(matchScore(name, normalizedTerm), databases);
    if (Number.isFinite(score)) {
      result.push({
        node: { connection: cached.connection, databases: ordered(databases) },
        score,
        name,
      });
    }
  }
  return ordered(result);
}
