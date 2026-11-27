import { matchScore, normalizeTerm } from "@/lib/match";
import type { ConnectionConfig, DbObject, SavedQuery } from "@/types/ipc";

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

export function rankSavedQueries(queries: SavedQuery[], term: string): SavedQuery[] {
  const normalized = normalizeTerm(term);
  if (normalized === "") return [];
  return byScoreThenName(
    queries,
    (query) => query.name,
    (query) => matchScore(query.name, normalized),
  );
}

export function rankCommands<T extends { title: string }>(commands: T[], term: string): T[] {
  const normalized = normalizeTerm(term);
  if (normalized === "") return commands;
  const scored: { command: T; score: number }[] = [];
  for (const command of commands) {
    const score = matchScore(command.title, normalized);
    if (Number.isFinite(score)) scored.push({ command, score });
  }
  scored.sort((a, b) => a.score - b.score);
  return scored.map((entry) => entry.command);
}

export function groupCommands<T extends { group: string }>(
  commands: T[],
): { group: string; commands: T[] }[] {
  const groups = new Map<string, T[]>();
  for (const command of commands) {
    const existing = groups.get(command.group);
    if (existing) existing.push(command);
    else groups.set(command.group, [command]);
  }
  return Array.from(groups, ([group, grouped]) => ({ group, commands: grouped }));
}

export function commandItemId(commandId: string): string {
  return `command:${commandId}`;
}

export function savedQueryItemId(id: string): string {
  return `saved:${id}`;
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
