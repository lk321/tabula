import { Loader2 } from "lucide-react";

import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ResultGrid } from "@/features/result-grid/ResultGrid";
import { errorMessage } from "@/lib/ipc";
import type { QueryOutcome, ResultSet } from "@/types/ipc";

function describeResult(result: ResultSet): string {
  if (result.columns.length === 0) return `${String(result.rowsAffected ?? 0)} rows affected`;
  const rows = `${String(result.rows.length)} rows`;
  return result.hasMore ? `${rows} (first 10,000)` : rows;
}

interface ResultsPanelProps {
  outcome: QueryOutcome | undefined;
  error: unknown;
  isPending: boolean;
  submittedAt: number;
}

function StatusLine({ outcome, isPending }: Pick<ResultsPanelProps, "outcome" | "isPending">) {
  return (
    <div className="text-muted-foreground border-border flex h-7 shrink-0 items-center gap-3 border-b px-3 text-xs">
      {isPending && <Loader2 className="size-3.5 animate-spin" aria-label="Running" />}
      {isPending && <span>Running...</span>}
      {!isPending && outcome && (
        <>
          <span>{outcome.elapsedMs} ms</span>
          {outcome.results.map((result, index) => (
            <span key={`status-${String(index)}`}>{describeResult(result)}</span>
          ))}
        </>
      )}
      {!isPending && !outcome && <span>Ready</span>}
    </div>
  );
}

export function ResultsPanel({ outcome, error, isPending, submittedAt }: ResultsPanelProps) {
  const hasError = error !== null && error !== undefined;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <StatusLine outcome={outcome} isPending={isPending} />
      {hasError && !isPending && (
        <div
          role="alert"
          className="border-destructive/40 bg-destructive/10 text-destructive m-2 rounded-md border p-3 font-mono text-xs whitespace-pre-wrap"
        >
          {errorMessage(error)}
        </div>
      )}
      {!hasError && outcome && (
        <Tabs key={submittedAt} defaultValue="0" className="min-h-0 flex-1 gap-0">
          <TabsList variant="line" className="h-8 shrink-0 justify-start px-2">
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
          {outcome.results.map((result, index) => (
            <TabsContent
              key={`content-${String(index)}-${String(result.columns.length)}`}
              value={String(index)}
              className="min-h-0"
            >
              {result.columns.length > 0 ? (
                <ResultGrid result={result} />
              ) : (
                <div className="text-muted-foreground p-3 text-xs">
                  {`${String(result.rowsAffected ?? 0)} rows affected`}
                </div>
              )}
            </TabsContent>
          ))}
        </Tabs>
      )}
    </div>
  );
}
