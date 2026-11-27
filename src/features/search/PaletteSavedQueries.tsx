import { FileCode2 } from "lucide-react";

import { HighlightedText } from "@/components/HighlightedText";
import { CommandGroup, CommandItem, CommandSeparator } from "@/components/ui/command";
import type { SavedQuery } from "@/types/ipc";

import { savedQueryItemId } from "./rank";

interface PaletteSavedQueriesProps {
  queries: SavedQuery[];
  connectionNames: ReadonlyMap<string, string>;
  normalizedTerm: string;
  onOpen: (query: SavedQuery) => void;
}

export function PaletteSavedQueries({
  queries,
  connectionNames,
  normalizedTerm,
  onOpen,
}: PaletteSavedQueriesProps) {
  if (queries.length === 0) return null;
  return (
    <>
      <CommandSeparator />
      <CommandGroup heading="Saved queries">
        {queries.map((query) => (
          <CommandItem
            key={savedQueryItemId(query.id)}
            value={savedQueryItemId(query.id)}
            onSelect={() => {
              onOpen(query);
            }}
          >
            <FileCode2 className="text-muted-foreground size-3.5 shrink-0" />
            <span className="truncate text-xs">
              <HighlightedText text={query.name} normalizedTerm={normalizedTerm} />
            </span>
            <span className="text-muted-foreground ml-auto truncate text-[11px]">
              {connectionNames.get(query.connectionId)}
            </span>
          </CommandItem>
        ))}
      </CommandGroup>
    </>
  );
}
