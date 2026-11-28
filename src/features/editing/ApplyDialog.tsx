import { javascript } from "@codemirror/lang-javascript";
import { sql } from "@codemirror/lang-sql";
import { skipToken, useMutation, useQuery } from "@tanstack/react-query";
import CodeMirror from "@uiw/react-codemirror";
import { Loader2, TriangleAlert } from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { errorMessage, ipc } from "@/lib/ipc";
import type { ChangeSet } from "@/types/ipc";

import { changesLabel, summaryText, type PendingSummary } from "./pending";

interface ApplyDialogProps {
  connectionId: string;
  changeSet: ChangeSet | null;
  summary: PendingSummary;
  production: boolean;
  mongo: boolean;
  onClose: () => void;
  onApplied: () => void;
  onSettled: () => void;
}

function splitNotes(lines: string[]): { notes: string[]; statements: string[] } {
  const notes = lines.filter((line) => line.startsWith("//")).map((line) => line.slice(2).trim());
  return { notes, statements: lines.filter((line) => !line.startsWith("//")) };
}

export function ApplyDialog({
  connectionId,
  changeSet,
  summary,
  production,
  mongo,
  onClose,
  onApplied,
  onSettled,
}: ApplyDialogProps) {
  const preview = useQuery({
    queryKey: ["changePreview", connectionId, changeSet],
    queryFn: changeSet ? () => ipc.previewChanges(connectionId, changeSet) : skipToken,
    gcTime: 0,
    retry: false,
  });
  const apply = useMutation({
    mutationFn: (target: ChangeSet) => ipc.applyChanges(connectionId, target, true),
    onSuccess: (result) => {
      toast.success(`Applied ${changesLabel(result.applied)}`);
      onApplied();
    },
    onSettled,
  });
  const { notes, statements } = splitNotes(preview.data ?? []);
  const failure = preview.error ?? apply.error;
  const busy = apply.isPending;

  return (
    <Dialog
      open={changeSet !== null}
      onOpenChange={(open) => {
        if (!open && !busy) {
          apply.reset();
          onClose();
        }
      }}
    >
      <DialogContent
        className="sm:max-w-2xl"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            Review changes
            {production && <Badge variant="destructive">Production</Badge>}
          </DialogTitle>
          <DialogDescription>
            {summaryText(summary)}
            {mongo ? "" : " · applied together in one transaction"}
          </DialogDescription>
        </DialogHeader>
        {notes.map((note) => (
          <div
            key={note}
            className="flex items-start gap-2 rounded-md border border-amber-500/40 bg-amber-500/10 p-2 text-xs text-amber-500"
          >
            <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
            {note}
          </div>
        ))}
        <div className="border-border max-h-80 overflow-auto rounded-md border">
          {preview.isPending && changeSet !== null ? (
            <div className="text-muted-foreground flex items-center gap-2 p-3 text-xs">
              <Loader2 className="size-3.5 animate-spin" />
              Preparing statements...
            </div>
          ) : (
            <CodeMirror
              value={statements.join("\n")}
              theme="dark"
              readOnly
              editable={false}
              extensions={[mongo ? javascript() : sql()]}
              basicSetup={{ lineNumbers: false, foldGutter: false, highlightActiveLine: false }}
              className="text-xs"
            />
          )}
        </div>
        {failure && (
          <div
            role="alert"
            className="border-destructive/40 bg-destructive/10 text-destructive rounded-md border p-2 font-mono text-xs whitespace-pre-wrap"
          >
            {errorMessage(failure)}
          </div>
        )}
        <DialogFooter>
          <Button variant="outline" autoFocus disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            disabled={busy || !preview.data || changeSet === null}
            onClick={() => {
              if (changeSet) apply.mutate(changeSet);
            }}
          >
            {busy && <Loader2 className="size-3.5 animate-spin" />}
            Apply changes
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
