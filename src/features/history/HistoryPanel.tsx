import { History, Trash2, X } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useDebouncedValue } from "@/features/search/useDebouncedValue";
import { openSqlTab, useTabs } from "@/features/workspace/tabs";
import { errorMessage } from "@/lib/ipc";
import type { HistoryEntry } from "@/types/ipc";

import { ClearHistoryDialog } from "./ClearHistoryDialog";
import { HistoryEntryRow } from "./HistoryEntryRow";
import { useClearHistory, useHistoryQuery } from "./useHistory";

interface HistoryPanelProps {
  connectionId: string;
  onClose: () => void;
}

export function HistoryPanel({ connectionId, onClose }: HistoryPanelProps) {
  const { dispatch } = useTabs();
  const [term, setTerm] = useState("");
  const [confirmingClear, setConfirmingClear] = useState(false);
  const debouncedTerm = useDebouncedValue(term.trim(), 250);
  const history = useHistoryQuery(connectionId, debouncedTerm);
  const clear = useClearHistory(connectionId);
  const entries = history.data ?? [];
  const now = history.dataUpdatedAt || 0;

  function open(entry: HistoryEntry) {
    dispatch(openSqlTab(entry.connectionId, entry.database, entry.sql));
  }

  function confirmClear() {
    setConfirmingClear(false);
    clear.mutate(undefined, {
      onError: (error) => {
        toast.error(errorMessage(error));
      },
    });
  }

  return (
    <aside className="border-border bg-background flex h-full w-80 shrink-0 flex-col border-l">
      <div className="flex h-9 shrink-0 items-center gap-2 border-b px-2">
        <History className="text-muted-foreground size-3.5" />
        <span className="text-xs font-medium">History</span>
        <Button
          size="icon"
          variant="ghost"
          className="ml-auto size-6"
          title="Clear history"
          aria-label="Clear history"
          disabled={entries.length === 0 && debouncedTerm === ""}
          onClick={() => {
            setConfirmingClear(true);
          }}
        >
          <Trash2 className="size-3.5" />
        </Button>
        <Button
          size="icon"
          variant="ghost"
          className="size-6"
          title="Close history"
          aria-label="Close history"
          onClick={onClose}
        >
          <X className="size-3.5" />
        </Button>
      </div>
      <div className="shrink-0 border-b p-2">
        <Input
          value={term}
          onChange={(event) => {
            setTerm(event.target.value);
          }}
          placeholder="Search history..."
          aria-label="Search history"
          className="h-7 text-xs"
        />
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        {history.isError && (
          <div role="alert" className="text-destructive p-3 text-xs">
            {errorMessage(history.error)}
          </div>
        )}
        {!history.isError && history.isSuccess && entries.length === 0 && (
          <div className="text-muted-foreground p-3 text-xs">
            {debouncedTerm === "" ? "No queries run yet" : "No matching queries"}
          </div>
        )}
        {entries.map((entry) => (
          <HistoryEntryRow key={entry.id} entry={entry} now={now} onOpen={open} />
        ))}
      </div>
      <ClearHistoryDialog
        open={confirmingClear}
        onConfirm={confirmClear}
        onCancel={() => {
          setConfirmingClear(false);
        }}
      />
    </aside>
  );
}
