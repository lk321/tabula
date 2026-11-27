import { useState } from "react";

import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { ConnectionDialog } from "@/features/connections/ConnectionDialog";
import { Sidebar } from "@/features/explorer/Sidebar";
import { CommandPalette } from "@/features/search/CommandPalette";
import { TabsProvider } from "@/features/workspace/TabsProvider";
import { Workspace } from "@/features/workspace/Workspace";
import type { ConnectionConfig } from "@/types/ipc";

interface DialogState {
  open: boolean;
  connection: ConnectionConfig | null;
}

export default function App() {
  const [dialog, setDialog] = useState<DialogState>({ open: false, connection: null });

  return (
    <TabsProvider>
      <div className="bg-background text-foreground h-full w-full">
        <ResizablePanelGroup orientation="horizontal">
          <ResizablePanel defaultSize="22%" minSize="15%" className="bg-sidebar">
            <Sidebar
              onNewConnection={() => {
                setDialog({ open: true, connection: null });
              }}
              onEditConnection={(connection) => {
                setDialog({ open: true, connection });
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
      <CommandPalette />
    </TabsProvider>
  );
}
