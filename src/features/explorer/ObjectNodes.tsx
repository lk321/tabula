import { useQuery } from "@tanstack/react-query";
import { Code, Columns3, Eye, Folder, KeyRound, SquareFunction, Table2 } from "lucide-react";
import { useState } from "react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { objectLabel, openDataTab, openSqlTab, useTabs } from "@/features/workspace/tabs";
import { ipc, queryKeys } from "@/lib/ipc";
import type { DbObject } from "@/types/ipc";

import { TreeRow, TreeStatus } from "./TreeRow";

const OBJECT_ICONS = {
  table: Table2,
  view: Eye,
  procedure: Code,
  function: SquareFunction,
};

function ColumnRows({ connectionId, object, level }: NodeProps) {
  const columns = useQuery({
    queryKey: queryKeys.columns(connectionId, object),
    queryFn: () => ipc.getColumns(connectionId, object),
  });
  return (
    <>
      <TreeStatus
        level={level}
        loading={columns.isPending}
        error={columns.error}
        onRetry={() => void columns.refetch()}
      />
      {columns.data?.map((column) => (
        <TreeRow
          key={column.name}
          level={level}
          icon={column.primaryKey ? KeyRound : Columns3}
          iconClassName={column.primaryKey ? "text-primary" : "text-muted-foreground"}
          label={column.name}
          trailing={column.nullable ? `${column.dataType} · nullable` : column.dataType}
          title={column.dataType}
        />
      ))}
    </>
  );
}

interface NodeProps {
  connectionId: string;
  object: DbObject;
  level: number;
}

function ObjectNode({ connectionId, object, level }: NodeProps) {
  const [expanded, setExpanded] = useState(false);
  const { dispatch } = useTabs();
  const hasColumns = object.kind === "table" || object.kind === "view";
  const row = (
    <TreeRow
      level={level}
      icon={OBJECT_ICONS[object.kind]}
      label={objectLabel(object)}
      expanded={hasColumns ? expanded : undefined}
      onClick={() => {
        if (hasColumns) setExpanded((value) => !value);
      }}
      onDoubleClick={() => {
        if (hasColumns) dispatch(openDataTab(connectionId, object));
      }}
    />
  );

  if (!hasColumns) return row;

  return (
    <>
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
      {expanded && <ColumnRows connectionId={connectionId} object={object} level={level + 1} />}
    </>
  );
}

function objectKey(object: DbObject) {
  return `${object.kind}:${object.schema ?? ""}:${object.name}`;
}

interface GroupNodeProps {
  connectionId: string;
  label: string;
  objects: DbObject[];
  level: number;
}

export function GroupNode({ connectionId, label, objects, level }: GroupNodeProps) {
  const [expanded, setExpanded] = useState(false);
  return (
    <>
      <TreeRow
        level={level}
        icon={Folder}
        label={label}
        trailing={String(objects.length)}
        expanded={expanded}
        onClick={() => {
          setExpanded((value) => !value);
        }}
      />
      {expanded &&
        objects.map((object) => (
          <ObjectNode
            key={objectKey(object)}
            connectionId={connectionId}
            object={object}
            level={level + 1}
          />
        ))}
    </>
  );
}
