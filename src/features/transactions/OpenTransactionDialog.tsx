import { useState } from "react";

import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";

interface OpenTransactionDialogProps {
  open: boolean;
  description: string;
  onCommit: () => Promise<boolean>;
  onRollback: () => Promise<boolean>;
  onCancel: () => void;
}

export function OpenTransactionDialog({
  open,
  description,
  onCommit,
  onRollback,
  onCancel,
}: OpenTransactionDialogProps) {
  const [busy, setBusy] = useState(false);

  async function settle(action: () => Promise<boolean>) {
    setBusy(true);
    try {
      await action();
    } finally {
      setBusy(false);
    }
  }

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next) => {
        if (!next && !busy) onCancel();
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Open transaction</AlertDialogTitle>
          <AlertDialogDescription>{description}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>Cancel</AlertDialogCancel>
          <Button
            variant="ghost"
            disabled={busy}
            onClick={() => {
              void settle(onRollback);
            }}
          >
            Rollback
          </Button>
          <Button
            disabled={busy}
            onClick={() => {
              void settle(onCommit);
            }}
          >
            Commit
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
