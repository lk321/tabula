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

import { OpenTransactionDialog } from "@/features/transactions/OpenTransactionDialog";
import { useTransactionActions } from "@/features/transactions/useTransactionActions";

import { useTabs, type SqlEditorTabState } from "./tabs";

function CloseWithTransactionDialog({ tab }: { tab: SqlEditorTabState }) {
  const { dispatch } = useTabs();
  const { commit, rollback } = useTransactionActions(tab);

  async function endAndClose(end: () => Promise<boolean>): Promise<boolean> {
    const ended = await end();
    if (ended) dispatch({ type: "requestClose", id: tab.id });
    return ended;
  }

  return (
    <OpenTransactionDialog
      open
      description={`"${tab.title}" has an uncommitted transaction. Commit it or roll it back before closing.`}
      onCommit={() => endAndClose(commit)}
      onRollback={() => endAndClose(rollback)}
      onCancel={() => {
        dispatch({ type: "cancelClose" });
      }}
    />
  );
}

export function DiscardChangesDialog() {
  const { state, dispatch } = useTabs();
  const pending = state.tabs.find((tab) => tab.id === state.pendingCloseId);

  if (pending?.kind === "sql" && pending.tx?.info != null) {
    return <CloseWithTransactionDialog tab={pending} />;
  }

  return (
    <AlertDialog
      open={pending !== undefined}
      onOpenChange={(open) => {
        if (!open) dispatch({ type: "cancelClose" });
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Discard changes?</AlertDialogTitle>
          <AlertDialogDescription>
            &quot;{pending?.title}&quot; has unsaved changes that will be lost.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            onClick={() => {
              if (pending) dispatch({ type: "close", id: pending.id });
            }}
          >
            Discard
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
