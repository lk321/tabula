import type { UseQueryResult } from "@tanstack/react-query";

import { cn } from "@/lib/utils";

type QueryState = Pick<UseQueryResult, "status" | "fetchStatus">;
type DotState = "idle" | "fetching" | "success" | "error";

function dotState(query: QueryState): DotState {
  if (query.status === "error") return "error";
  if (query.fetchStatus === "fetching") return "fetching";
  return query.status === "success" ? "success" : "idle";
}

const DOT_CLASSES: Record<DotState, string> = {
  idle: "bg-muted-foreground/40",
  fetching: "bg-muted-foreground animate-pulse",
  success: "bg-emerald-500",
  error: "bg-destructive",
};

const DOT_LABELS: Record<DotState, string> = {
  idle: "Not connected",
  fetching: "Connecting",
  success: "Connected",
  error: "Connection error",
};

export function StatusDot({ query }: { query: QueryState }) {
  const state = dotState(query);
  return (
    <span
      role="img"
      aria-label={DOT_LABELS[state]}
      title={DOT_LABELS[state]}
      className={cn("ring-sidebar size-1.5 shrink-0 rounded-full ring-1", DOT_CLASSES[state])}
    />
  );
}
