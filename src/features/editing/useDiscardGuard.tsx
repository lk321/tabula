import { useState, type ReactNode } from "react";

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

import { changesLabel } from "./pending";

interface DiscardGuard {
  guard: (action: () => void) => void;
  dialog: ReactNode;
}

export function useDiscardGuard(count: number, discard: () => void): DiscardGuard {
  const [waiting, setWaiting] = useState<(() => void) | null>(null);

  function guard(action: () => void) {
    if (count === 0) action();
    else setWaiting(() => action);
  }

  const dialog = (
    <AlertDialog
      open={waiting !== null}
      onOpenChange={(open) => {
        if (!open) setWaiting(null);
      }}
    >
      <AlertDialogContent className="sm:max-w-md">
        <AlertDialogHeader>
          <AlertDialogTitle>Discard pending changes?</AlertDialogTitle>
          <AlertDialogDescription>
            {`You have ${changesLabel(count)} that were not applied. Continuing discards them.`}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Keep editing</AlertDialogCancel>
          <AlertDialogAction
            variant="destructive"
            onClick={() => {
              const action = waiting;
              setWaiting(null);
              discard();
              action?.();
            }}
          >
            Discard changes
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );

  return { guard, dialog };
}
