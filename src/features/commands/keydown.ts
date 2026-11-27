import type { Command } from "./registry";
import { matchShortcut, type KeyEventLike, type Shortcut } from "./shortcut";

export interface KeydownEnv {
  isMac: boolean;
  menuInstalled: boolean;
}

const RESERVED: Shortcut = { key: "q", mod: true };

function isReserved(shortcut: Shortcut): boolean {
  return (
    shortcut.key.toLowerCase() === RESERVED.key &&
    shortcut.mod === true &&
    shortcut.shift !== true &&
    shortcut.alt !== true
  );
}

export function keydownOwns(command: Command, env: KeydownEnv): boolean {
  const { shortcut } = command;
  if (!shortcut || command.editorScoped === true || isReserved(shortcut)) return false;
  const menuOwns = env.isMac && env.menuInstalled && command.menu !== undefined;
  return !menuOwns;
}

export function findKeydownCommand(
  commands: readonly Command[],
  event: KeyEventLike,
  env: KeydownEnv,
): Command | undefined {
  return commands.find((command) => {
    const primary =
      command.shortcut !== undefined &&
      keydownOwns(command, env) &&
      matchShortcut(event, command.shortcut, env.isMac);
    if (primary) return true;
    return (command.extraShortcuts ?? []).some(
      (shortcut) => !isReserved(shortcut) && matchShortcut(event, shortcut, env.isMac),
    );
  });
}
