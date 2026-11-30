import type { GuardWarning, QueryOutcome } from "@/types/ipc";

export type Settled =
  | { status: "idle" }
  | { status: "done"; outcome: QueryOutcome; startedAt: number; sql: string }
  | { status: "failed"; message: string; cancelled: boolean };

export type RunState =
  | Settled
  | { status: "checking"; sql: string; previous: Settled }
  | { status: "confirming"; sql: string; warnings: GuardWarning[]; previous: Settled }
  | { status: "running"; sql: string; queryId: string; startedAt: number; confirmed: boolean };

export type RunAction =
  | { type: "request"; sql: string }
  | { type: "needsConfirmation"; warnings: GuardWarning[] }
  | { type: "started"; queryId: string; startedAt: number; confirmed: boolean }
  | { type: "dismiss" }
  | { type: "checkFailed"; message: string }
  | { type: "finished"; queryId: string; outcome: QueryOutcome }
  | { type: "failed"; queryId: string; message: string; cancelled: boolean };

export const initialRunState: RunState = { status: "idle" };

export function isBusy(state: RunState): state is Exclude<RunState, Settled> {
  return state.status === "checking" || state.status === "confirming" || state.status === "running";
}

export function runReducer(state: RunState, action: RunAction): RunState {
  switch (action.type) {
    case "request":
      if (isBusy(state) || action.sql.trim() === "") return state;
      return { status: "checking", sql: action.sql, previous: state };
    case "needsConfirmation":
      if (state.status !== "checking" || action.warnings.length === 0) return state;
      return {
        status: "confirming",
        sql: state.sql,
        warnings: action.warnings,
        previous: state.previous,
      };
    case "started":
      if (
        (state.status === "checking" && !action.confirmed) ||
        (state.status === "confirming" && action.confirmed)
      ) {
        return {
          status: "running",
          sql: state.sql,
          queryId: action.queryId,
          startedAt: action.startedAt,
          confirmed: action.confirmed,
        };
      }
      return state;
    case "dismiss":
      return state.status === "confirming" ? state.previous : state;
    case "checkFailed":
      if (state.status !== "checking") return state;
      return { status: "failed", message: action.message, cancelled: false };
    case "finished":
      if (state.status !== "running" || state.queryId !== action.queryId) return state;
      return {
        status: "done",
        outcome: action.outcome,
        startedAt: state.startedAt,
        sql: state.sql,
      };
    case "failed":
      if (state.status !== "running" || state.queryId !== action.queryId) return state;
      return { status: "failed", message: action.message, cancelled: action.cancelled };
  }
}

export function visibleState(state: RunState): Settled {
  if (state.status === "checking" || state.status === "confirming") return state.previous;
  if (state.status === "running") return { status: "idle" };
  return state;
}
