import { Database, Server } from "lucide-react";

import { HighlightedText } from "@/components/HighlightedText";
import { CommandGroup, CommandItem, CommandSeparator } from "@/components/ui/command";
import type { ConnectionConfig } from "@/types/ipc";

import { connectionItemId, databaseItemId, type DatabaseEntry } from "./rank";

interface PaletteConnectionsProps {
  connections: ConnectionConfig[];
  databases: DatabaseEntry[];
  normalizedTerm: string;
  onOpenSql: (connectionId: string, database: string | null) => void;
}

export function PaletteConnections({
  connections,
  databases,
  normalizedTerm,
  onOpenSql,
}: PaletteConnectionsProps) {
  return (
    <>
      {connections.length > 0 && (
        <CommandGroup heading="Connections">
          {connections.map((connection) => (
            <CommandItem
              key={connectionItemId(connection.id)}
              value={connectionItemId(connection.id)}
              onSelect={() => {
                onOpenSql(connection.id, connection.database);
              }}
            >
              <Server className="text-muted-foreground size-3.5 shrink-0" />
              <span className="truncate text-xs">
                <HighlightedText text={connection.name} normalizedTerm={normalizedTerm} />
              </span>
              <span className="text-muted-foreground ml-auto truncate text-[11px]">
                <HighlightedText text={connection.host} normalizedTerm={normalizedTerm} />
              </span>
            </CommandItem>
          ))}
        </CommandGroup>
      )}
      {databases.length > 0 && (
        <>
          <CommandSeparator />
          <CommandGroup heading="Databases">
            {databases.map((entry) => (
              <CommandItem
                key={databaseItemId(entry)}
                value={databaseItemId(entry)}
                onSelect={() => {
                  onOpenSql(entry.connectionId, entry.name);
                }}
              >
                <Database className="text-muted-foreground size-3.5 shrink-0" />
                <span className="truncate text-xs">
                  <HighlightedText text={entry.name} normalizedTerm={normalizedTerm} />
                </span>
                <span className="text-muted-foreground ml-auto truncate text-[11px]">
                  {entry.connectionName}
                </span>
              </CommandItem>
            ))}
          </CommandGroup>
        </>
      )}
    </>
  );
}
