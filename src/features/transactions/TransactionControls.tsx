import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@/components/ui/tooltip";
import { shortcutLabel } from "@/features/commands/registry";
import type { SqlEditorTabState } from "@/features/workspace/tabs";
import { cn } from "@/lib/utils";

import { OpenTransactionDialog } from "./OpenTransactionDialog";
import { toolbarTx } from "./txState";
import { useTransactionActions } from "./useTransactionActions";

interface TransactionControlsProps {
  tab: SqlEditorTabState;
  supported: boolean;
  running: boolean;
}

const MODE_TIPS = {
  Auto: "Auto-commit: each statement is saved immediately.",
  Manual:
    "Manual: statements run inside a transaction that stays open until you Commit or Roll back.",
} as const;

export function TransactionControls({ tab, supported, running }: TransactionControlsProps) {
  const { tx, commit, rollback, setManual, setAuto } = useTransactionActions(tab);
  const [confirmingAuto, setConfirmingAuto] = useState(false);
  const view = toolbarTx(tx, supported, running);
  if (!view.showMode) return null;

  function chooseAuto() {
    if (tx.info === null) setAuto();
    else setConfirmingAuto(true);
  }

  return (
    <TooltipProvider delayDuration={400}>
      <div
        role="radiogroup"
        aria-label="Transaction mode"
        className="border-border bg-muted/40 flex h-6 items-center rounded-md border p-0.5 text-[11px]"
      >
        {(["Auto", "Manual"] as const).map((label) => {
          const selected = (label === "Manual") === view.manual;
          return (
            <Tooltip key={label}>
              <TooltipTrigger asChild>
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  disabled={running}
                  onClick={label === "Manual" ? setManual : chooseAuto}
                  className={cn(
                    "rounded-sm px-2 leading-none",
                    selected
                      ? "bg-background text-foreground shadow-sm"
                      : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  {label}
                </button>
              </TooltipTrigger>
              <TooltipContent className="max-w-64">{MODE_TIPS[label]}</TooltipContent>
            </Tooltip>
          );
        })}
      </div>
      {view.pill && (
        <span
          className={cn(
            "rounded-full border px-2 py-0.5 text-[11px] leading-none whitespace-nowrap",
            view.pill.tone === "open"
              ? "border-amber-500/40 bg-amber-500/15 text-amber-500"
              : "border-destructive/40 bg-destructive/15 text-destructive",
          )}
        >
          {view.pill.label}
        </span>
      )}
      {tx.info !== null && (
        <>
          <Button
            size="sm"
            className="h-6 px-2 text-xs"
            disabled={!view.canEnd || tx.info.state === "aborted"}
            title={`Commit transaction ${shortcutLabel("tx.commit")}`}
            onClick={() => {
              void commit();
            }}
          >
            Commit
          </Button>
          <Button
            size="sm"
            variant="ghost"
            className="h-6 px-2 text-xs"
            disabled={!view.canEnd}
            title={`Roll back transaction ${shortcutLabel("tx.rollback")}`}
            onClick={() => {
              void rollback();
            }}
          >
            Rollback
          </Button>
        </>
      )}
      <OpenTransactionDialog
        open={confirmingAuto}
        description="Switching to Auto-commit needs this transaction to end first. Commit it or roll it back?"
        onCommit={async () => {
          const ended = await commit();
          if (ended) {
            setConfirmingAuto(false);
            setAuto();
          }
          return ended;
        }}
        onRollback={async () => {
          const ended = await rollback();
          if (ended) {
            setConfirmingAuto(false);
            setAuto();
          }
          return ended;
        }}
        onCancel={() => {
          setConfirmingAuto(false);
        }}
      />
    </TooltipProvider>
  );
}
