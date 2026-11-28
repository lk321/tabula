import { History, Play, Square } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { shortcutLabel } from "@/features/commands/registry";
import { TransactionControls } from "@/features/transactions/TransactionControls";
import { isTransactionAborted } from "@/features/transactions/txState";
import type { SqlEditorTabState } from "@/features/workspace/tabs";

interface EditorToolbarProps {
  tab: SqlEditorTabState;
  transactionsSupported: boolean;
  database: string | null;
  production: boolean;
  running: boolean;
  checking: boolean;
  onRun: () => void;
  onRunAll: () => void;
  onStop: () => void;
  historyOpen: boolean;
  onToggleHistory: () => void;
}

export function EditorToolbar({
  tab,
  transactionsSupported,
  database,
  production,
  running,
  checking,
  onRun,
  onRunAll,
  onStop,
  historyOpen,
  onToggleHistory,
}: EditorToolbarProps) {
  const blocked = isTransactionAborted(tab.tx);
  return (
    <div className="border-border flex h-9 shrink-0 items-center gap-3 border-b px-2">
      {running ? (
        <Button
          size="sm"
          variant="destructive"
          className="h-7 gap-1.5"
          title={`Stop ${shortcutLabel("query.stop")}`}
          onClick={onStop}
        >
          <Square className="size-3.5" />
          Stop
          <span className="text-[10px] opacity-70">{shortcutLabel("query.stop")}</span>
        </Button>
      ) : (
        <Button
          size="sm"
          className="h-7 gap-1.5"
          title={
            blocked
              ? "Roll back the aborted transaction to run statements"
              : `Run statement ${shortcutLabel("query.run")}`
          }
          disabled={checking || blocked}
          onClick={onRun}
        >
          <Play className="size-3.5" />
          Run
          <span className="text-primary-foreground/70 text-[10px]">
            {shortcutLabel("query.run")}
          </span>
        </Button>
      )}
      <Button
        size="sm"
        variant="secondary"
        className="h-7 gap-1.5"
        title={`Run all ${shortcutLabel("query.runAll")}`}
        disabled={running || checking || blocked}
        onClick={onRunAll}
      >
        Run all
        <span className="text-muted-foreground text-[10px]">{shortcutLabel("query.runAll")}</span>
      </Button>
      <span className="text-muted-foreground text-xs">{database ?? "default database"}</span>
      {production && <Badge variant="destructive">PRODUCTION</Badge>}
      <TransactionControls tab={tab} supported={transactionsSupported} running={running} />
      <Button
        size="sm"
        variant={historyOpen ? "secondary" : "ghost"}
        className="ml-auto h-7 gap-1.5"
        title={`Query history ${shortcutLabel("view.history")}`}
        aria-pressed={historyOpen}
        onClick={onToggleHistory}
      >
        <History className="size-3.5" />
        History
      </Button>
    </div>
  );
}
