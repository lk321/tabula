import { Loader2 } from "lucide-react";
import { useEffect, useState } from "react";

import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ExportMenu } from "@/features/export/ExportMenu";
import { ResultViewer } from "@/features/result-grid/ResultViewer";
import type { QueryOutcome, ResultSet } from "@/types/ipc";

import { visibleState, type RunState } from "./runMachine";
import type { ResultEdit } from "./useResultEditing";

const TIMER_INTERVAL_MS = 100;

function describeResult(result: ResultSet): string {
  if (result.columns.length === 0) return `${String(result.rowsAffected ?? 0)} rows affected`;
  const rows = `${String(result.rows.length)} rows`;
  return result.hasMore ? `${rows} (first 10,000)` : rows;
}

function ElapsedTimer({ startedAt }: { startedAt: number }) {
  const [now, setNow] = useState(startedAt);

  useEffect(() => {
    const id = setInterval(() => {
      setNow(Date.now());
    }, TIMER_INTERVAL_MS);
    return () => {
      clearInterval(id);
    };
  }, []);

  return <span className="tabular-nums">{`${((now - startedAt) / 1000).toFixed(1)} s`}</span>;
}

function StatusLine({ state }: { state: RunState }) {
  return (
    <div className="text-muted-foreground border-border flex h-7 shrink-0 items-center gap-3 border-b px-3 text-xs">
      {state.status === "checking" && (
        <>
          <Loader2 className="size-3.5 animate-spin" aria-label="Analyzing" />
          <span>Analyzing…</span>
        </>
      )}
      {state.status === "running" && (
        <>
          <Loader2 className="size-3.5 animate-spin" aria-label="Running" />
          <span>Running…</span>
          <ElapsedTimer startedAt={state.startedAt} />
        </>
      )}
      {state.status === "done" && <DoneSummary outcome={state.outcome} />}
      {(state.status === "idle" || state.status === "failed" || state.status === "confirming") && (
        <span>{state.status === "confirming" ? "Waiting for confirmation" : "Ready"}</span>
      )}
    </div>
  );
}

function DoneSummary({ outcome }: { outcome: QueryOutcome }) {
  return (
    <>
      <span>{outcome.elapsedMs} ms</span>
      {outcome.results.map((result, index) => (
        <span key={`status-${String(index)}`}>{describeResult(result)}</span>
      ))}
    </>
  );
}

function FailureNotice({ message, cancelled }: { message: string; cancelled: boolean }) {
  if (cancelled) {
    return (
      <div
        role="status"
        className="border-border bg-muted text-muted-foreground m-2 rounded-md border p-3 text-xs"
      >
        Query cancelled
      </div>
    );
  }
  return (
    <div
      role="alert"
      className="border-destructive/40 bg-destructive/10 text-destructive m-2 rounded-md border p-3 font-mono text-xs whitespace-pre-wrap"
    >
      {message}
    </div>
  );
}

interface ResultTabsProps {
  outcome: QueryOutcome;
  connectionId: string;
  edit: ResultEdit | null;
}

function ResultTabs({ outcome, connectionId, edit }: ResultTabsProps) {
  const [active, setActive] = useState("0");
  const shown = outcome.results.at(Number(active)) ?? null;
  return (
    <Tabs value={active} onValueChange={setActive} className="min-h-0 flex-1 gap-0">
      <div className="flex shrink-0 items-center gap-2 pr-2 text-xs">
        <TabsList variant="line" className="h-8 flex-1 justify-start px-2">
          {outcome.results.map((result, index) => (
            <TabsTrigger
              key={`tab-${String(index)}-${String(result.columns.length)}`}
              value={String(index)}
              className="flex-none text-xs"
            >
              {`Result ${String(index + 1)}`}
            </TabsTrigger>
          ))}
        </TabsList>
        {edit?.toolbar}
        <ExportMenu
          result={shown}
          connectionId={connectionId}
          defaultTable="result"
          fileBase="result"
        />
      </div>
      {outcome.results.map((result, index) => (
        <TabsContent
          key={`content-${String(index)}-${String(result.columns.length)}`}
          value={String(index)}
          className="min-h-0"
          onKeyDown={edit?.onKeyDown}
        >
          {edit ? (
            <ResultViewer result={edit.result} editing={edit.grid} />
          ) : result.columns.length > 0 ? (
            <ResultViewer result={result} />
          ) : (
            <div className="text-muted-foreground p-3 text-xs">
              {`${String(result.rowsAffected ?? 0)} rows affected`}
            </div>
          )}
        </TabsContent>
      ))}
    </Tabs>
  );
}

interface ResultsPanelProps {
  state: RunState;
  connectionId: string;
  edit: ResultEdit | null;
}

export function ResultsPanel({ state, connectionId, edit }: ResultsPanelProps) {
  const shown = visibleState(state);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <StatusLine state={state} />
      {shown.status === "failed" && (
        <FailureNotice message={shown.message} cancelled={shown.cancelled} />
      )}
      {shown.status === "done" && (
        <ResultTabs
          key={shown.startedAt}
          outcome={shown.outcome}
          connectionId={connectionId}
          edit={edit}
        />
      )}
    </div>
  );
}
