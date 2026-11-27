import { Kbd } from "@/components/Kbd";
import { commandKeys, findStaticCommand } from "@/features/commands/registry";
import { runCommand } from "@/features/commands/runtime";

const EMPTY_STATE_COMMANDS = [
  "file.newQuery",
  "file.newConnection",
  "view.search",
  "view.palette",
  "view.toggleSidebar",
];

export function EmptyState() {
  return (
    <div className="flex h-full flex-col items-center justify-center gap-6 select-none">
      <div className="flex flex-col items-center gap-1">
        <p className="text-foreground/80 text-sm font-medium">No open tabs</p>
        <p className="text-muted-foreground text-xs">
          Pick a connection in the sidebar or use a shortcut
        </p>
      </div>
      <ul className="flex w-72 flex-col gap-0.5">
        {EMPTY_STATE_COMMANDS.map((id) => (
          <li key={id}>
            <button
              type="button"
              onClick={() => {
                runCommand(id);
              }}
              className="text-muted-foreground hover:bg-accent/60 hover:text-foreground focus-visible:bg-accent/60 flex h-8 w-full items-center justify-between rounded-md px-2.5 text-[13px] transition-colors outline-none"
            >
              <span>{findStaticCommand(id)?.title}</span>
              <Kbd keys={commandKeys(id)} />
            </button>
          </li>
        ))}
      </ul>
    </div>
  );
}
