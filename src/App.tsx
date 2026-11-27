import { Plus } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { ConnectionDialog } from "@/features/connections/ConnectionDialog";
import { ObjectExplorer } from "@/features/explorer/ObjectExplorer";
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
            <div className="flex h-full flex-col">
              <div className="border-border flex h-8 shrink-0 items-center justify-between border-b pr-1 pl-3">
                <span className="text-[13px] font-semibold">DataForge</span>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  aria-label="New connection"
                  title="New connection"
                  onClick={() => {
                    setDialog({ open: true, connection: null });
                  }}
                >
                  <Plus />
                </Button>
              </div>
              <ObjectExplorer
                onEditConnection={(connection) => {
                  setDialog({ open: true, connection });
                }}
              />
            </div>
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
    </TabsProvider>
  );
}
