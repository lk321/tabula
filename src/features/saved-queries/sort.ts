import type { SavedQuery } from "@/types/ipc";

export function queriesForConnection(queries: SavedQuery[], connectionId: string): SavedQuery[] {
  return queries
    .filter((query) => query.connectionId === connectionId)
    .sort((a, b) => a.name.localeCompare(b.name));
}
