import { useReducer, useState } from "react";

import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { CommandHost } from "@/features/commands/CommandHost";
import { useSidebarPanel } from "@/features/commands/useSidebarPanel";
import { ConnectionDialog } from "@/features/connections/ConnectionDialog";
import { Sidebar } from "@/features/explorer/Sidebar";
import { CommandPalette } from "@/features/search/CommandPalette";
import { initialPaletteState, paletteReducer } from "@/features/search/paletteState";
import { useStartupUpdateCheck } from "@/features/updates/useStartupUpdateCheck";
import { SessionGate } from "@/features/session/SessionGate";
import { Workspace } from "@/features/workspace/Workspace";
import type { ConnectionConfig } from "@/types/ipc";

interface DialogState {
  open: boolean;
  connection: ConnectionConfig | null;
}

export default function App() {
  const [dialog, setDialog] = useState<DialogState>({ open: false, connection: null });
  const [palette, dispatchPalette] = useReducer(paletteReducer, initialPaletteState);
  const sidebarRef = useSidebarPanel();
  useStartupUpdateCheck();

  function openConnectionDialog(connection: ConnectionConfig | null) {
    setDialog({ open: true, connection });
  }

  return (
    <SessionGate>
      <div className="bg-background text-foreground h-full w-full">
        <ResizablePanelGroup orientation="horizontal">
          <ResizablePanel
            panelRef={sidebarRef}
            defaultSize="22%"
            minSize="15%"
            collapsible
            collapsedSize={0}
            className="bg-sidebar"
          >
            <Sidebar
              onNewConnection={() => {
                openConnectionDialog(null);
              }}
              onEditConnection={openConnectionDialog}
              onOpenPalette={() => {
                dispatchPalette({ type: "open", mode: "search" });
              }}
            />
          </ResizablePanel>
          <ResizableHandle />
          <ResizablePanel defaultSize="78%" minSize="30%">
            <Workspace />
          </ResizablePanel>
        </ResizablePanelGroup>
      </div>
      <ConnectionDialog
        key={dialog.connection?.id ?? "new"}
        open={dialog.open}
        connection={dialog.connection}
        onOpenChange={(open) => {
          setDialog((current) => ({ ...current, open }));
        }}
      />
      <CommandPalette state={palette} dispatch={dispatchPalette} />
      <CommandHost
        openPalette={(mode) => {
          dispatchPalette({ type: "open", mode });
        }}
        openConnectionDialog={openConnectionDialog}
      />
    </SessionGate>
  );
}
