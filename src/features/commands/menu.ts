import type { Command, MenuId } from "./registry";
import { toAccelerator } from "./shortcut";

export type PredefinedKind =
  | "About"
  | "Hide"
  | "HideOthers"
  | "ShowAll"
  | "Quit"
  | "Undo"
  | "Redo"
  | "Cut"
  | "Copy"
  | "Paste"
  | "SelectAll"
  | "Minimize"
  | "Fullscreen";

export type MenuEntry =
  | { kind: "separator" }
  | { kind: "predefined"; item: PredefinedKind }
  | { kind: "command"; id: string; text: string; accelerator: string | null };

export interface SubmenuSpec {
  id: "app" | "edit" | MenuId;
  text: string;
  entries: MenuEntry[];
}

const SEPARATOR: MenuEntry = { kind: "separator" };

function predefined(...items: PredefinedKind[]): MenuEntry[] {
  return items.map((item) => ({ kind: "predefined", item }));
}

function commandEntries(commands: readonly Command[], submenu: MenuId): MenuEntry[] {
  const placed = commands
    .filter((command) => command.menu?.submenu === submenu)
    .sort((a, b) => (a.menu?.order ?? 0) - (b.menu?.order ?? 0));
  const entries: MenuEntry[] = [];
  for (const command of placed) {
    if (command.menu?.separatorBefore === true && entries.length > 0) entries.push(SEPARATOR);
    const accelerator =
      command.shortcut && command.editorScoped !== true ? toAccelerator(command.shortcut) : null;
    entries.push({ kind: "command", id: command.id, text: command.title, accelerator });
  }
  return entries;
}

export function menuSpec(commands: readonly Command[]): SubmenuSpec[] {
  return [
    {
      id: "app",
      text: "Tabula",
      entries: [
        ...predefined("About"),
        ...commandEntries(commands, "app"),
        SEPARATOR,
        ...predefined("Hide", "HideOthers", "ShowAll"),
        SEPARATOR,
        ...predefined("Quit"),
      ],
    },
    { id: "file", text: "File", entries: commandEntries(commands, "file") },
    {
      id: "edit",
      text: "Edit",
      entries: [
        ...predefined("Undo", "Redo"),
        SEPARATOR,
        ...predefined("Cut", "Copy", "Paste", "SelectAll"),
      ],
    },
    { id: "view", text: "View", entries: commandEntries(commands, "view") },
    { id: "query", text: "Query", entries: commandEntries(commands, "query") },
    {
      id: "window",
      text: "Window",
      entries: [
        ...predefined("Minimize", "Fullscreen"),
        SEPARATOR,
        ...commandEntries(commands, "window"),
      ],
    },
  ];
}
