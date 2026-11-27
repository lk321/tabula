import { HighlightedText } from "@/components/HighlightedText";
import { CommandGroup, CommandItem, CommandSeparator } from "@/components/ui/command";
import type { Command } from "@/features/commands/registry";
import { isMac } from "@/features/commands/platform";
import { Kbd } from "@/components/Kbd";
import { shortcutKeys } from "@/features/commands/shortcut";

import { commandItemId, groupCommands } from "./rank";

interface PaletteCommandsProps {
  commands: Command[];
  normalizedTerm: string;
  separated: boolean;
  onRun: (command: Command) => void;
}

export function PaletteCommands({
  commands,
  normalizedTerm,
  separated,
  onRun,
}: PaletteCommandsProps) {
  return groupCommands(commands).map((entry, index) => (
    <div key={entry.group}>
      {(separated || index > 0) && <CommandSeparator />}
      <CommandGroup heading={entry.group}>
        {entry.commands.map((command) => (
          <CommandItem
            key={command.id}
            value={commandItemId(command.id)}
            onSelect={() => {
              onRun(command);
            }}
          >
            <span className="truncate text-xs">
              <HighlightedText text={command.title} normalizedTerm={normalizedTerm} />
            </span>
            {command.shortcut && (
              <Kbd keys={shortcutKeys(command.shortcut, isMac)} className="ml-auto" />
            )}
          </CommandItem>
        ))}
      </CommandGroup>
    </div>
  ));
}
