import { useQueryClient } from "@tanstack/react-query";
import { Columns3, Database, KeyRound, Server } from "lucide-react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { objectLabel, openDataTab, openSqlTab, useTabs } from "@/features/workspace/tabs";
import type { ConnectionConfig } from "@/types/ipc";

import { OBJECT_ICONS } from "./objectIcons";
import { readSnapshot, useCacheVersion } from "./cacheSnapshot";
import { connectionRowProps } from "./connectionRow";
import {
  filterTree,
  type FilteredConnection,
  type FilteredDatabase,
  type FilteredObject,
} from "./filterTree";
import { TreeContainer } from "./TreeContainer";
import { TreeRow } from "./TreeRow";

interface FilteredExplorerProps {
  normalizedTerm: string;
  onEditConnection: (connection: ConnectionConfig) => void;
}

function ObjectRows({
  connectionId,
  entry,
  term,
}: {
  connectionId: string;
  entry: FilteredObject;
  term: string;
}) {
  const { dispatch } = useTabs();
  const { object, columns } = entry;
  const openable = object.kind === "table" || object.kind === "view";
  const row = (
    <TreeRow
      level={2}
      icon={OBJECT_ICONS[object.kind]}
      label={objectLabel(object)}
      highlight={term}
      data-openable={openable ? "" : undefined}
      onDoubleClick={() => {
        if (openable) dispatch(openDataTab(connectionId, object));
      }}
    />
  );
  return (
    <>
      {openable ? (
        <ContextMenu>
          <ContextMenuTrigger asChild>{row}</ContextMenuTrigger>
          <ContextMenuContent>
            <ContextMenuItem
              onSelect={() => {
                dispatch(openDataTab(connectionId, object));
              }}
            >
              Open data
            </ContextMenuItem>
            <ContextMenuItem
              onSelect={() => {
                dispatch(openSqlTab(connectionId, object.database));
              }}
            >
              New query
            </ContextMenuItem>
          </ContextMenuContent>
        </ContextMenu>
      ) : (
        row
      )}
      {columns.map((column) => (
        <TreeRow
          key={column.name}
          level={3}
          icon={column.primaryKey ? KeyRound : Columns3}
          iconClassName={column.primaryKey ? "text-primary" : "text-muted-foreground"}
          label={column.name}
          highlight={term}
          trailing={column.dataType}
          title={column.dataType}
        />
      ))}
    </>
  );
}

function DatabaseRows({
  connectionId,
  entry,
  term,
}: {
  connectionId: string;
  entry: FilteredDatabase;
  term: string;
}) {
  const { dispatch } = useTabs();
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <TreeRow
            level={1}
            icon={Database}
            label={entry.database.name}
            highlight={term}
            dimmed={entry.database.isSystem}
          />
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem
            onSelect={() => {
              dispatch(openSqlTab(connectionId, entry.database.name));
            }}
          >
            New query
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {entry.objects.map((object) => (
        <ObjectRows
          key={`${object.object.kind}:${object.object.schema ?? ""}:${object.object.name}`}
          connectionId={connectionId}
          entry={object}
          term={term}
        />
      ))}
    </>
  );
}

function ConnectionRows({
  entry,
  term,
  onEdit,
}: {
  entry: FilteredConnection;
  term: string;
  onEdit: (connection: ConnectionConfig) => void;
}) {
  const { dispatch } = useTabs();
  const { connection } = entry;
  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <TreeRow
            level={0}
            icon={Server}
            label={connection.name}
            highlight={term}
            {...connectionRowProps(connection)}
          />
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem
            onSelect={() => {
              dispatch(openSqlTab(connection.id, connection.database));
            }}
          >
            New query
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              onEdit(connection);
            }}
          >
            Edit…
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {entry.databases.map((database) => (
        <DatabaseRows
          key={database.database.name}
          connectionId={connection.id}
          entry={database}
          term={term}
        />
      ))}
    </>
  );
}

export function FilteredExplorer({ normalizedTerm, onEditConnection }: FilteredExplorerProps) {
  const client = useQueryClient();
  useCacheVersion();
  const tree = filterTree(readSnapshot(client), normalizedTerm);

  return (
    <TreeContainer>
      {tree.length === 0 && (
        <div className="text-muted-foreground px-3 py-2 text-xs">
          <p>No loaded items match</p>
          <p className="mt-1">Press ⌘P to search all objects</p>
        </div>
      )}
      {tree.map((entry) => (
        <ConnectionRows
          key={entry.connection.id}
          entry={entry}
          term={normalizedTerm}
          onEdit={onEditConnection}
        />
      ))}
    </TreeContainer>
  );
}
