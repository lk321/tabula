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
import type { SavedQuery } from "@/types/ipc";

interface DeleteSavedDialogProps {
  query: SavedQuery | null;
  onConfirm: (query: SavedQuery) => void;
  onCancel: () => void;
}

export function DeleteSavedDialog({ query, onConfirm, onCancel }: DeleteSavedDialogProps) {
  return (
    <AlertDialog
      open={query !== null}
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Delete saved query</AlertDialogTitle>
          <AlertDialogDescription>
            Delete &quot;{query?.name}&quot;? Open tabs keep their text but are no longer linked to
            it. This cannot be undone.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction
            onClick={() => {
              if (query) onConfirm(query);
            }}
          >
            Delete
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
