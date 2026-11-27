import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import {
  useDeleteConnection,
  useDisconnectConnection,
} from "@/features/connections/useConnectionMutations";
import { SavedQueriesGroup } from "@/features/saved-queries/SavedQueriesGroup";
import { openSqlTab, useTabs } from "@/features/workspace/tabs";
import { ipc, queryKeys } from "@/lib/ipc";
import type { ConnectionConfig } from "@/types/ipc";

import { DatabaseNode } from "./DatabaseNode";
import { connectionRowProps } from "./connectionRow";
import { TREE_ICONS } from "./objectIcons";
import { connectionRowId } from "./rowIds";
import { StatusDot } from "./StatusDot";
import { TreeRow, TreeStatus } from "./TreeRow";

interface ConnectionNodeProps {
  connection: ConnectionConfig;
  onEdit: (connection: ConnectionConfig) => void;
}

export function ConnectionNode({ connection, onEdit }: ConnectionNodeProps) {
  const [expanded, setExpanded] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const { dispatch } = useTabs();
  const queryClient = useQueryClient();
  const disconnect = useDisconnectConnection();
  const remove = useDeleteConnection();
  const databases = useQuery({
    queryKey: queryKeys.databases(connection.id),
    queryFn: () => ipc.getDatabases(connection.id),
    enabled: expanded,
  });

  return (
    <div className="mt-1.5 first:mt-0">
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <TreeRow
            rowId={connectionRowId(connection.id)}
            level={0}
            icon={TREE_ICONS.connection}
            label={connection.name}
            expanded={expanded}
            leading={<StatusDot query={databases} />}
            {...connectionRowProps(connection)}
            onClick={() => {
              setExpanded((value) => !value);
            }}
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
              void queryClient.invalidateQueries({ queryKey: queryKeys.connection(connection.id) });
            }}
          >
            Refresh
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              disconnect.mutate(connection.id);
            }}
          >
            Disconnect
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            onSelect={() => {
              onEdit(connection);
            }}
          >
            Edit…
          </ContextMenuItem>
          <ContextMenuItem
            variant="destructive"
            onSelect={() => {
              setConfirmDelete(true);
            }}
          >
            Delete…
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {expanded && (
        <>
          <TreeStatus
            level={1}
            loading={databases.isPending}
            error={databases.error}
            onRetry={() => void databases.refetch()}
          />
          <SavedQueriesGroup connectionId={connection.id} />
          {databases.data?.map((database) => (
            <DatabaseNode key={database.name} connectionId={connection.id} database={database} />
          ))}
        </>
      )}
      <AlertDialog open={confirmDelete} onOpenChange={setConfirmDelete}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Delete connection</AlertDialogTitle>
            <AlertDialogDescription>
              Delete &quot;{connection.name}&quot; and close its open tabs? This cannot be undone.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                remove.mutate(connection.id);
              }}
            >
              Delete
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </div>
  );
}
