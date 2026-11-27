import { Code, Eye, Loader2, SquareFunction, Table2 } from "lucide-react";
import type { LucideIcon } from "lucide-react";

import { HighlightedText } from "@/components/HighlightedText";
import { CommandGroup, CommandItem, CommandSeparator } from "@/components/ui/command";
import type { DbObject, ObjectKind } from "@/types/ipc";

import { objectItemId, objectSecondary } from "./rank";
import type { ObjectGroup } from "./usePaletteData";

const KIND_ICONS: Record<ObjectKind, LucideIcon> = {
  table: Table2,
  view: Eye,
  function: SquareFunction,
  procedure: Code,
};

export const ROW_CLASS = "flex items-center gap-2 px-2 py-1.5 text-xs text-muted-foreground";

interface PaletteObjectsProps {
  groups: ObjectGroup[];
  normalizedTerm: string;
  onPickObject: (connectionId: string, object: DbObject) => void;
}

export function PaletteObjects({ groups, normalizedTerm, onPickObject }: PaletteObjectsProps) {
  return groups.map((group) => (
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
                onPickObject(group.connection.id, object);
              }}
            >
              <Icon className="text-muted-foreground size-3.5 shrink-0" />
              <span className="truncate text-xs">
                <HighlightedText text={object.name} normalizedTerm={normalizedTerm} />
              </span>
              <span className="text-muted-foreground ml-auto truncate text-[11px]">
                {objectSecondary(object, group.connection.name)}
              </span>
            </CommandItem>
          );
        })}
      </CommandGroup>
    </div>
  ));
}
