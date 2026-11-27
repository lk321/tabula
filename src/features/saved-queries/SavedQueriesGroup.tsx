import { useState } from "react";

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { TREE_ICONS } from "@/features/explorer/objectIcons";
import { savedGroupRowId, savedQueryRowId } from "@/features/explorer/rowIds";
import { TreeRow } from "@/features/explorer/TreeRow";
import { openSavedTab, useTabs } from "@/features/workspace/tabs";
import { errorMessage } from "@/lib/ipc";
import { useSavedQueriesQuery } from "@/lib/queries";
import type { SavedQuery } from "@/types/ipc";

import { DeleteSavedDialog } from "./DeleteSavedDialog";
import { NameDialog } from "./NameDialog";
import { queriesForConnection } from "./sort";
import { useDeleteSavedQuery, useRenameSavedQuery } from "./useSavedQueryMutations";

const LEVEL = 1;

function SavedQueryRow({ query }: { query: SavedQuery }) {
  const { dispatch } = useTabs();
  const [renaming, setRenaming] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const rename = useRenameSavedQuery();
  const remove = useDeleteSavedQuery();

  function open() {
    dispatch(openSavedTab(query));
  }

  return (
    <>
      <ContextMenu>
        <ContextMenuTrigger asChild>
          <TreeRow
            rowId={savedQueryRowId(query.id)}
            level={LEVEL + 1}
            icon={TREE_ICONS.savedQuery}
            label={query.name}
            title={query.name}
            data-openable=""
            onDoubleClick={open}
          />
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem onSelect={open}>Open</ContextMenuItem>
          <ContextMenuItem
            onSelect={() => {
              rename.reset();
              setRenaming(true);
            }}
          >
            Rename…
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            variant="destructive"
            onSelect={() => {
              setDeleting(true);
            }}
          >
            Delete…
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {renaming && (
        <NameDialog
          title="Rename saved query"
          submitLabel="Rename"
          initialName={query.name}
          pending={rename.isPending}
          error={rename.error ? errorMessage(rename.error) : null}
          onSubmit={(name) => {
            rename.mutate(
              { query, name },
              {
                onSuccess: () => {
                  setRenaming(false);
                },
              },
            );
          }}
          onCancel={() => {
            setRenaming(false);
          }}
        />
      )}
      <DeleteSavedDialog
        query={deleting ? query : null}
        onConfirm={(target) => {
          setDeleting(false);
          remove.mutate(target);
        }}
        onCancel={() => {
          setDeleting(false);
        }}
      />
    </>
  );
}

export function SavedQueriesGroup({ connectionId }: { connectionId: string }) {
  const [expanded, setExpanded] = useState(true);
  const queries = queriesForConnection(useSavedQueriesQuery().data ?? [], connectionId);
  if (queries.length === 0) return null;
  return (
    <>
      <TreeRow
        rowId={savedGroupRowId(connectionId)}
        level={LEVEL}
        icon={TREE_ICONS.savedGroup}
        label="Saved queries"
        trailing={String(queries.length)}
        expanded={expanded}
        onClick={() => {
          setExpanded((value) => !value);
        }}
      />
      {expanded && queries.map((query) => <SavedQueryRow key={query.id} query={query} />)}
    </>
  );
}
