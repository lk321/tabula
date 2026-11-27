import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Database } from "lucide-react";
import { useState } from "react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { openSqlTab, useTabs } from "@/features/workspace/tabs";
import { ipc, queryKeys } from "@/lib/ipc";
import type { DatabaseInfo, DbObject } from "@/types/ipc";

import { GroupNode } from "./ObjectNodes";
import { TreeRow, TreeStatus } from "./TreeRow";

interface GroupedObjects {
  tables: DbObject[];
  views: DbObject[];
  routines: DbObject[];
}

function groupObjects(objects: DbObject[]): GroupedObjects {
  const grouped: GroupedObjects = { tables: [], views: [], routines: [] };
  for (const object of objects) {
    if (object.kind === "table") grouped.tables.push(object);
    else if (object.kind === "view") grouped.views.push(object);
    else grouped.routines.push(object);
  }
  return grouped;
}

interface DatabaseNodeProps {
  connectionId: string;
  database: DatabaseInfo;
}

export function DatabaseNode({ connectionId, database }: DatabaseNodeProps) {
  const [expanded, setExpanded] = useState(false);
  const { dispatch } = useTabs();
  const queryClient = useQueryClient();
  const tables = useQuery({
    queryKey: queryKeys.tables(connectionId, database.name),
    queryFn: () => ipc.getTables(connectionId, database.name),
    enabled: expanded,
  });
  const grouped = groupObjects(tables.data ?? []);
  const groups = [
    { label: "Tables", objects: grouped.tables },
    { label: "Views", objects: grouped.views },
    { label: "Routines", objects: grouped.routines },
  ];

  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <TreeRow
            level={1}
            icon={Database}
            label={database.name}
            dimmed={database.isSystem}
            expanded={expanded}
            onClick={() => {
              setExpanded((value) => !value);
            }}
          />
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem
            onSelect={() => {
              dispatch(openSqlTab(connectionId, database.name));
            }}
          >
            New query
          </ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              void queryClient.invalidateQueries({
                queryKey: queryKeys.tables(connectionId, database.name),
              });
            }}
          >
            Refresh
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {expanded && (
        <>
          <TreeStatus
            level={2}
            loading={tables.isPending}
            error={tables.error}
            onRetry={() => void tables.refetch()}
          />
          {groups.map(
            (group) =>
              group.objects.length > 0 && (
                <GroupNode
                  key={group.label}
                  connectionId={connectionId}
                  label={group.label}
                  objects={group.objects}
                  level={2}
                />
              ),
          )}
        </>
      )}
    </>
  );
}
