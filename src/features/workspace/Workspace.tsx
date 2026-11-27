import { DataViewTab } from "@/features/data-view/DataViewTab";
import { SqlEditorTab } from "@/features/sql-editor/SqlEditorTab";

import { TabBar } from "./TabBar";
import { useTabs } from "./tabs";

const SHORTCUTS = [
  { keys: "⌘/Ctrl + Enter", action: "Run query" },
  { keys: "⌘/Ctrl + W", action: "Close tab" },
];

function EmptyState() {
  return (
    <div className="text-muted-foreground flex h-full flex-col items-center justify-center gap-4 text-[13px]">
      <p>Connect to a database and press New query</p>
      <dl className="grid grid-cols-[auto_auto] gap-x-4 gap-y-1">
        {SHORTCUTS.map((shortcut) => (
          <div key={shortcut.keys} className="contents">
            <dt className="text-foreground font-mono text-xs">{shortcut.keys}</dt>
            <dd>{shortcut.action}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

export function Workspace() {
  const { state } = useTabs();

  return (
    <div className="flex h-full min-w-0 flex-col">
      <TabBar />
      <div className="relative min-h-0 flex-1">
        {state.tabs.length === 0 && <EmptyState />}
        {state.tabs.map((tab) => (
          <div key={tab.id} className={tab.id === state.activeId ? "h-full" : "hidden"}>
            {tab.kind === "sql" ? <SqlEditorTab tab={tab} /> : <DataViewTab tab={tab} />}
          </div>
        ))}
      </div>
    </div>
  );
}
