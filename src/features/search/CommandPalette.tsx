import type { Dispatch } from "react";

import { Command as CommandRoot, CommandInput, CommandList } from "@/components/ui/command";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { commandsFor, staticCommands, type Command } from "@/features/commands/registry";
import { getCommandContext, runCommand } from "@/features/commands/runtime";
import { openDataTab, openSavedTab, openSqlTab, useTabs } from "@/features/workspace/tabs";
import { normalizeTerm } from "@/lib/match";
import { useSavedQueriesQuery } from "@/lib/queries";
import type { DbObject, HistoryEntry, SavedQuery } from "@/types/ipc";

import { PaletteCommands } from "./PaletteCommands";
import { PaletteConnections } from "./PaletteConnections";
import { PaletteHistory } from "./PaletteHistory";
import { PaletteObjects, ROW_CLASS } from "./PaletteObjects";
import { PaletteSavedQueries } from "./PaletteSavedQueries";
import {
  commandQuery,
  type PaletteAction,
  type PaletteMode,
  type PaletteState,
} from "./paletteState";
import { rankCommands, rankConnections, rankDatabases, rankSavedQueries } from "./rank";
import { useDebouncedValue } from "./useDebouncedValue";
import { MIN_REMOTE_CHARS, usePaletteData } from "./usePaletteData";

const PLACEHOLDERS: Record<PaletteMode, string> = {
  search: "Search connections, tables, views, routines, commands...",
  commands: "Run a command...",
  pickConnection: "Pick a connection or database for the new query...",
};

interface CommandPaletteProps {
  state: PaletteState;
  dispatch: Dispatch<PaletteAction>;
}

function visibleCommands(mode: PaletteMode, term: string): Command[] {
  if (mode === "pickConnection") return [];
  const ctx = getCommandContext();
  if (!ctx) return [];
  const query = mode === "commands" ? commandQuery(term) : term;
  const pool = mode === "search" && normalizeTerm(query) === "" ? staticCommands : commandsFor(ctx);
  return rankCommands(
    pool.filter((command) => command.enabled(ctx)),
    query,
  );
}

export function CommandPalette({ state, dispatch }: CommandPaletteProps) {
  const { open, mode, term } = state;
  const { dispatch: dispatchTab } = useTabs();
  const savedQueries = useSavedQueriesQuery().data;
  const debouncedTerm = useDebouncedValue(term, 250);
  const { connections, databaseEntries, groups, historyItems, remoteEnabled } = usePaletteData(
    open && mode === "search",
    debouncedTerm,
  );

  const objectTerm = mode === "commands" ? "" : term;
  const normalized = normalizeTerm(mode === "commands" ? commandQuery(term) : term);
  const showObjects = mode !== "commands";
  const rankedConnections = showObjects ? rankConnections(connections, objectTerm) : [];
  const rankedDatabases = !showObjects
    ? []
    : mode === "pickConnection" && normalized === ""
      ? databaseEntries
      : rankDatabases(databaseEntries, objectTerm);
  const rankedSaved = mode === "search" ? rankSavedQueries(savedQueries ?? [], term) : [];
  const connectionNames = new Map(
    connections.map((connection) => [connection.id, connection.name]),
  );
  const commands = visibleCommands(mode, term);
  const visibleGroups = mode === "search" && remoteEnabled ? groups : [];
  const visibleHistory = mode === "search" ? historyItems : [];
  const showHint = mode === "search" && normalized.length < MIN_REMOTE_CHARS;
  const hasResults =
    rankedConnections.length > 0 ||
    rankedDatabases.length > 0 ||
    rankedSaved.length > 0 ||
    visibleHistory.length > 0 ||
    commands.length > 0 ||
    visibleGroups.some((group) => group.objects.length > 0 || group.loading || group.error);

  function close() {
    dispatch({ type: "close" });
  }

  function openSql(connectionId: string, database: string | null) {
    dispatchTab(openSqlTab(connectionId, database));
    close();
  }

  function pickObject(connectionId: string, object: DbObject) {
    if (object.kind === "table" || object.kind === "view") {
      dispatchTab(openDataTab(connectionId, object));
      close();
    } else {
      openSql(connectionId, object.database);
    }
  }

  function openSaved(query: SavedQuery) {
    dispatchTab(openSavedTab(query));
    close();
  }

  function openHistory(entry: HistoryEntry) {
    dispatchTab(openSqlTab(entry.connectionId, entry.database, entry.sql));
    close();
  }

  function runPaletteCommand(command: Command) {
    close();
    runCommand(command.id);
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) close();
      }}
    >
      <DialogContent
        showCloseButton={false}
        className="top-[18%] translate-y-0 gap-0 overflow-hidden p-0 sm:max-w-xl"
      >
        <DialogTitle className="sr-only">Search</DialogTitle>
        <DialogDescription className="sr-only">
          Search connections, databases, tables, views, routines and commands
        </DialogDescription>
        <CommandRoot shouldFilter={false} className="[&_[cmdk-item]]:px-2 [&_[cmdk-item]]:py-1.5">
          <CommandInput
            value={term}
            onValueChange={(value) => {
              dispatch({ type: "term", term: value });
            }}
            placeholder={PLACEHOLDERS[mode]}
          />
          <CommandList className="max-h-96">
            <PaletteConnections
              connections={rankedConnections}
              databases={rankedDatabases}
              normalizedTerm={normalized}
              onOpenSql={openSql}
            />
            <PaletteObjects
              groups={visibleGroups}
              normalizedTerm={normalized}
              onPickObject={pickObject}
            />
            <PaletteSavedQueries
              queries={rankedSaved}
              connectionNames={connectionNames}
              normalizedTerm={normalized}
              onOpen={openSaved}
            />
            <PaletteHistory
              items={visibleHistory}
              normalizedTerm={normalized}
              onOpen={openHistory}
            />
            <PaletteCommands
              commands={commands}
              normalizedTerm={normalized}
              separated={
                rankedConnections.length > 0 ||
                rankedDatabases.length > 0 ||
                rankedSaved.length > 0 ||
                visibleHistory.length > 0 ||
                visibleGroups.length > 0
              }
              onRun={runPaletteCommand}
            />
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
        </CommandRoot>
      </DialogContent>
    </Dialog>
  );
}
