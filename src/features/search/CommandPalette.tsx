import { Code, Database, Eye, Loader2, Server, SquareFunction, Table2 } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import { HighlightedText } from "@/components/HighlightedText";
import {
  Command,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
} from "@/components/ui/command";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { normalizeTerm } from "@/lib/match";
import { openDataTab, openSqlTab, useTabs } from "@/features/workspace/tabs";
import type { DbObject, ObjectKind } from "@/types/ipc";

import {
  connectionItemId,
  databaseItemId,
  objectItemId,
  objectSecondary,
  rankConnections,
  rankDatabases,
} from "./rank";
import { MIN_REMOTE_CHARS, usePaletteData } from "./usePaletteData";
import { useDebouncedValue } from "./useDebouncedValue";
import { usePaletteState } from "./usePaletteState";

const KIND_ICONS: Record<ObjectKind, LucideIcon> = {
  table: Table2,
  view: Eye,
  function: SquareFunction,
  procedure: Code,
};

const ROW_CLASS = "flex items-center gap-2 px-2 py-1.5 text-xs text-muted-foreground";

export function CommandPalette() {
  const { open, term, dispatch } = usePaletteState();
  const { dispatch: dispatchTab } = useTabs();
  const debouncedTerm = useDebouncedValue(term, 250);
  const { connections, databaseEntries, groups, remoteEnabled } = usePaletteData(
    open,
    debouncedTerm,
  );

  const normalized = normalizeTerm(term);
  const rankedConnections = rankConnections(connections, term);
  const rankedDatabases = rankDatabases(databaseEntries, term);
  const showHint = normalized.length < MIN_REMOTE_CHARS;
  const visibleGroups = remoteEnabled ? groups : [];
  const hasResults =
    rankedConnections.length > 0 ||
    rankedDatabases.length > 0 ||
    visibleGroups.some((group) => group.objects.length > 0 || group.loading || group.error);

  function pick(action: ReturnType<typeof openSqlTab>) {
    dispatchTab(action);
    dispatch({ type: "close" });
  }

  function pickObject(connectionId: string, object: DbObject) {
    if (object.kind === "table" || object.kind === "view") {
      pick(openDataTab(connectionId, object));
    } else {
      pick(openSqlTab(connectionId, object.database));
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) dispatch({ type: "close" });
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="top-[18%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-xl"
      >
        <DialogTitle className="sr-only">Search</DialogTitle>
        <DialogDescription className="sr-only">
          Search connections, databases, tables, views and routines
        </DialogDescription>
        <Command shouldFilter={false} className="[&_[cmdk-item]]:px-2 [&_[cmdk-item]]:py-1.5">
          <CommandInput
            value={term}
            onValueChange={(value) => {
              dispatch({ type: "term", term: value });
            }}
            placeholder="Search connections, tables, views, routines..."
          />
          <CommandList className="max-h-96">
            {rankedConnections.length > 0 && (
              <CommandGroup heading="Connections">
                {rankedConnections.map((connection) => (
                  <CommandItem
                    key={connectionItemId(connection.id)}
                    value={connectionItemId(connection.id)}
                    onSelect={() => {
                      pick(openSqlTab(connection.id, connection.database));
                    }}
                  >
                    <Server className="text-muted-foreground size-3.5 shrink-0" />
                    <span className="truncate text-xs">
                      <HighlightedText text={connection.name} normalizedTerm={normalized} />
                    </span>
                    <span className="text-muted-foreground ml-auto truncate text-[11px]">
                      <HighlightedText text={connection.host} normalizedTerm={normalized} />
                    </span>
                  </CommandItem>
                ))}
              </CommandGroup>
            )}
            {rankedDatabases.length > 0 && (
              <>
                <CommandSeparator />
                <CommandGroup heading="Databases">
                  {rankedDatabases.map((entry) => (
                    <CommandItem
                      key={databaseItemId(entry)}
                      value={databaseItemId(entry)}
                      onSelect={() => {
                        pick(openSqlTab(entry.connectionId, entry.name));
                      }}
                    >
                      <Database className="text-muted-foreground size-3.5 shrink-0" />
                      <span className="truncate text-xs">
                        <HighlightedText text={entry.name} normalizedTerm={normalized} />
                      </span>
                      <span className="text-muted-foreground ml-auto truncate text-[11px]">
                        {entry.connectionName}
                      </span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              </>
            )}
            {visibleGroups.map((group) => (
              <div key={group.connection.id}>
                <CommandSeparator />
                <CommandGroup heading={group.connection.name}>
                  {group.loading && (
                    <div role="status" className={ROW_CLASS}>
                      <Loader2 className="size-3.5 animate-spin" />
                      Searching...
                    </div>
                  )}
                  {group.error && (
                    <div role="alert" className="text-destructive px-2 py-1.5 text-xs">
                      {group.error}
                    </div>
                  )}
                  {group.objects.map((object) => {
                    const Icon = KIND_ICONS[object.kind];
                    const id = objectItemId(group.connection.id, object);
                    return (
                      <CommandItem
                        key={id}
                        value={id}
                        onSelect={() => {
                          pickObject(group.connection.id, object);
                        }}
                      >
                        <Icon className="text-muted-foreground size-3.5 shrink-0" />
                        <span className="truncate text-xs">
                          <HighlightedText text={object.name} normalizedTerm={normalized} />
                        </span>
                        <span className="text-muted-foreground ml-auto truncate text-[11px]">
                          {objectSecondary(object, group.connection.name)}
                        </span>
                      </CommandItem>
                    );
                  })}
                </CommandGroup>
              </div>
            ))}
            {showHint && (
              <div className={ROW_CLASS}>
                Type at least 2 characters to search tables, views and routines
              </div>
            )}
            {!showHint && !hasResults && <div className={ROW_CLASS}>No results</div>}
          </CommandList>
          <div className="text-muted-foreground border-t px-3 py-1.5 text-[11px]">
            ↑↓ navigate · ↵ open · esc close
          </div>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
