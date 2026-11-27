import { commandsFor, type CommandContext } from "./registry";

let current: CommandContext | null = null;

export function setCommandContext(ctx: CommandContext | null): void {
  current = ctx;
}

export function getCommandContext(): CommandContext | null {
  return current;
}

export function runCommand(id: string): void {
  if (!current) return;
  const command = commandsFor(current).find((candidate) => candidate.id === id);
  if (command?.enabled(current) === true) command.run(current);
}
