import { useReducer, useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { hostKeyIssue } from "@/lib/ipc";
import type { ConnectionConfig } from "@/types/ipc";

import {
  connectionFormReducer,
  initialFormState,
  toConnectionInput,
  validateForm,
} from "./connectionForm";
import { GeneralTab } from "./GeneralTab";
import { promptHostKey } from "./hostKeyStore";
import { SshSection } from "./SshSection";
import { SslSection } from "./SslSection";
import { useSaveConnection, useTestConnection } from "./useConnectionMutations";

interface ConnectionDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  connection: ConnectionConfig | null;
}

function ConnectionForm({
  connection,
  onClose,
}: {
  connection: ConnectionConfig | null;
  onClose: () => void;
}) {
  const [form, dispatch] = useReducer(connectionFormReducer, connection, initialFormState);
  const [selectedTab, setSelectedTab] = useState("general");
  const save = useSaveConnection(onClose);
  const test = useTestConnection();
  const editing = connection !== null;
  const error = validateForm(form);
  const busy = save.isPending || test.isPending;
  const tab = form.engine === "sqlite" ? "general" : selectedTab;

  const runTest = () => {
    test.mutate(toConnectionInput(form, connection), {
      onError: (failure) => {
        const issue = hostKeyIssue(failure);
        if (issue === null) return;
        promptHostKey({
          issue,
          onTrusted: runTest,
          onManage: () => {
            setSelectedTab("ssh");
          },
        });
      },
    });
  };

  return (
    <form
      className="grid gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (error === null) save.mutate(toConnectionInput(form, connection));
      }}
    >
      <Tabs value={tab} onValueChange={setSelectedTab}>
        {form.engine !== "sqlite" && (
          <TabsList className="w-full">
            <TabsTrigger value="general">General</TabsTrigger>
            <TabsTrigger value="ssh">SSH</TabsTrigger>
            <TabsTrigger value="ssl">SSL</TabsTrigger>
          </TabsList>
        )}
        <TabsContent value="general" className="pt-3">
          <GeneralTab form={form} dispatch={dispatch} editing={editing} />
        </TabsContent>
        <TabsContent value="ssh" className="pt-3">
          <SshSection form={form} dispatch={dispatch} editing={editing} />
        </TabsContent>
        <TabsContent value="ssl" className="pt-3">
          <SslSection form={form} dispatch={dispatch} />
        </TabsContent>
      </Tabs>
      <div className="text-destructive h-4 text-xs">{error}</div>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={busy || error !== null} onClick={runTest}>
          Test
        </Button>
        <Button type="button" variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button type="submit" disabled={busy || error !== null}>
          Save
        </Button>
      </DialogFooter>
    </form>
  );
}

export function ConnectionDialog({ open, onOpenChange, connection }: ConnectionDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{connection ? "Edit connection" : "New connection"}</DialogTitle>
          <DialogDescription>Configure access to a database server.</DialogDescription>
        </DialogHeader>
        <ConnectionForm
          connection={connection}
          onClose={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}
