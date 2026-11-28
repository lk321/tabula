import { DataViewTab } from "@/features/data-view/DataViewTab";
import { StructureTab } from "@/features/structure/StructureTab";
import { SqlEditorTab } from "@/features/sql-editor/SqlEditorTab";
import { RollbackPromptDialog } from "@/features/transactions/RollbackPromptDialog";

import { DiscardChangesDialog } from "./DiscardChangesDialog";
import { EmptyState } from "./EmptyState";
import { TabBar } from "./TabBar";
import { useTabs } from "./tabs";

export function Workspace() {
  const { state } = useTabs();

  return (
    <div className="flex h-full min-w-0 flex-col">
      <TabBar />
      <div className="relative min-h-0 flex-1">
        {state.tabs.length === 0 && <EmptyState />}
        {state.tabs.map((tab) => (
          <div key={tab.id} className={tab.id === state.activeId ? "h-full" : "hidden"}>
            {tab.kind === "sql" && <SqlEditorTab tab={tab} />}
            {tab.kind === "data" && <DataViewTab tab={tab} />}
            {tab.kind === "structure" && <StructureTab tab={tab} />}
          </div>
        ))}
      </div>
      <DiscardChangesDialog />
      <RollbackPromptDialog />
    </div>
  );
}
