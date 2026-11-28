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

import { useRollbackPrompt } from "./rollbackPrompt";

export function RollbackPromptDialog() {
  const prompt = useRollbackPrompt();
  const count = prompt?.count ?? 0;

  return (
    <AlertDialog
      open={prompt !== null}
      onOpenChange={(open) => {
        if (!open) prompt?.settle(false);
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Open transactions</AlertDialogTitle>
          <AlertDialogDescription>
            {count === 1
              ? "1 tab has an uncommitted transaction. It will be rolled back."
              : `${String(count)} tabs have uncommitted transactions. They will be rolled back.`}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            onClick={() => {
              prompt?.settle(true);
            }}
          >
            Roll back and continue
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
