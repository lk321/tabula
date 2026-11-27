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
import type { GuardKind, GuardWarning } from "@/types/ipc";

const KIND_LABELS: Record<GuardKind, string> = {
  deleteWithoutWhere: "DELETE without WHERE",
  updateWithoutWhere: "UPDATE without WHERE",
  drop: "DROP",
  truncate: "TRUNCATE",
  alter: "ALTER",
  productionWrite: "Write on production",
  unanalyzable: "Could not analyze",
};

function keyed(warnings: GuardWarning[]): { key: string; warning: GuardWarning }[] {
  const seen = new Map<string, number>();
  return warnings.map((warning) => {
    const base = `${warning.kind}:${warning.statement}`;
    const count = (seen.get(base) ?? 0) + 1;
    seen.set(base, count);
    return { key: `${base}#${String(count)}`, warning };
  });
}

interface GuardDialogProps {
  warnings: GuardWarning[] | null;
  production: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export function GuardDialog({ warnings, production, onConfirm, onCancel }: GuardDialogProps) {
  return (
    <AlertDialog
      open={warnings !== null}
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
    >
      <AlertDialogContent className="sm:max-w-xl">
        <AlertDialogHeader>
          <AlertDialogTitle>Confirm dangerous statement(s)</AlertDialogTitle>
          <AlertDialogDescription>
            {production
              ? "This connection is marked as production. Review before executing."
              : "Review the warnings below before executing."}
          </AlertDialogDescription>
        </AlertDialogHeader>
        <ul className="flex max-h-80 flex-col gap-3 overflow-y-auto">
          {keyed(warnings ?? []).map(({ key, warning }) => (
            <li key={key} className="border-border flex flex-col gap-1.5 rounded-md border p-2">
              <span className="text-destructive text-xs font-semibold">
                {KIND_LABELS[warning.kind]}
              </span>
              <span className="text-muted-foreground text-xs">{warning.message}</span>
              <pre className="bg-muted max-h-32 overflow-auto rounded p-2 font-mono text-xs whitespace-pre-wrap">
                {warning.statement}
              </pre>
            </li>
          ))}
        </ul>
        <AlertDialogFooter>
          <AlertDialogCancel autoFocus>Cancel</AlertDialogCancel>
          <AlertDialogAction variant="destructive" onClick={onConfirm}>
            Execute anyway
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
