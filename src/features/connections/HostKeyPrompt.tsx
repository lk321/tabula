import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { toast } from "sonner";

import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { errorMessage, hostKeyIssue, ipc, queryKeys } from "@/lib/ipc";
import type { ConnectionConfig } from "@/types/ipc";

import {
  dismissHostKeyPrompt,
  promptHostKey,
  useHostKeyPromptRequest,
  type HostKeyPromptRequest,
} from "./hostKeyStore";

interface HostKeyPromptProps {
  connections: ConnectionConfig[];
  onEditConnection: (connection: ConnectionConfig) => void;
}

function useQueryHostKeyErrors() {
  const queryClient = useQueryClient();
  useEffect(() => {
    return queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || event.action.type !== "error") return;
      const error: unknown = event.action.error;
      const issue = hostKeyIssue(error);
      const key: unknown = event.query.queryKey;
      if (!Array.isArray(key)) return;
      const scope: unknown = key.at(0);
      const connectionId: unknown = key.at(1);
      if (issue === null || scope !== "connection" || typeof connectionId !== "string") return;
      promptHostKey({
        issue,
        connectionId,
        onTrusted: () => {
          void queryClient.invalidateQueries({ queryKey: queryKeys.connection(connectionId) });
        },
      });
    });
  }, [queryClient]);
}

function UnknownHostDialog({ request }: { request: HostKeyPromptRequest }) {
  const { host, port, fingerprint } = request.issue;
  const trust = async () => {
    try {
      await ipc.trustHostKey(host, port, fingerprint);
      request.onTrusted?.();
    } catch (error) {
      toast.error(errorMessage(error));
    }
  };
  return (
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle>Trust this SSH host?</AlertDialogTitle>
        <AlertDialogDescription>
          The authenticity of{" "}
          <strong>
            {host}:{port}
          </strong>{" "}
          cannot be verified. Only continue if this fingerprint matches the server.
        </AlertDialogDescription>
      </AlertDialogHeader>
      <code className="bg-muted rounded-md px-2 py-1.5 text-xs break-all">{fingerprint}</code>
      <AlertDialogFooter>
        <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
        <AlertDialogAction
          onClick={() => {
            void trust();
          }}
        >
          Trust and connect
        </AlertDialogAction>
      </AlertDialogFooter>
    </AlertDialogContent>
  );
}

function ChangedHostDialog({
  request,
  onManage,
}: {
  request: HostKeyPromptRequest;
  onManage: (() => void) | null;
}) {
  const { host, port, fingerprint } = request.issue;
  return (
    <AlertDialogContent>
      <AlertDialogHeader>
        <AlertDialogTitle className="text-destructive">SSH host key changed</AlertDialogTitle>
        <AlertDialogDescription>
          The key of{" "}
          <strong>
            {host}:{port}
          </strong>{" "}
          is different from the one you trusted. Someone may be intercepting the connection, so
          Tabula will not connect. If you expected this change, remove the saved host in the SSH tab
          of the connection and connect again.
        </AlertDialogDescription>
      </AlertDialogHeader>
      <code className="bg-muted rounded-md px-2 py-1.5 text-xs break-all">{fingerprint}</code>
      <AlertDialogFooter>
        {onManage !== null && (
          <Button
            variant="link"
            onClick={() => {
              dismissHostKeyPrompt();
              onManage();
            }}
          >
            Manage known hosts
          </Button>
        )}
        <AlertDialogCancel autoFocus>Close</AlertDialogCancel>
      </AlertDialogFooter>
    </AlertDialogContent>
  );
}

export function HostKeyPrompt({ connections, onEditConnection }: HostKeyPromptProps) {
  useQueryHostKeyErrors();
  const request = useHostKeyPromptRequest();
  const owner = connections.find((connection) => connection.id === request?.connectionId);
  const manage =
    request?.onManage ??
    (owner
      ? () => {
          onEditConnection(owner);
        }
      : null);

  return (
    <AlertDialog
      open={request !== null}
      onOpenChange={(open) => {
        if (!open) dismissHostKeyPrompt();
      }}
    >
      {request?.issue.kind === "hostKeyUnknown" && <UnknownHostDialog request={request} />}
      {request?.issue.kind === "hostKeyChanged" && (
        <ChangedHostDialog request={request} onManage={manage} />
      )}
    </AlertDialog>
  );
}
