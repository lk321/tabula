import type { GuardWarning, QueryOutcome } from "@/types/ipc";

import type { RunAction } from "./runMachine";

export interface RunControllerDeps {
  checkQuery: (sql: string) => Promise<GuardWarning[]>;
  executeQuery: (sql: string, queryId: string, confirmed: boolean) => Promise<QueryOutcome>;
  cancelQuery: (queryId: string) => Promise<unknown>;
  dispatch: (action: RunAction) => void;
  newId: () => string;
  now: () => number;
  describeError: (error: unknown) => { message: string; cancelled: boolean };
}

type Phase =
  | { name: "idle" }
  | { name: "checking" }
  | { name: "confirming"; sql: string }
  | { name: "running"; queryId: string };

export interface RunController {
  request: (sql: string) => Promise<void>;
  confirm: () => void;
  dismiss: () => void;
  stop: () => void;
}

export function createRunController(deps: RunControllerDeps): RunController {
  let phase: Phase = { name: "idle" };

  function releaseIfRunning(queryId: string): void {
    if (phase.name === "running" && phase.queryId === queryId) phase = { name: "idle" };
  }

  async function execute(sql: string, confirmed: boolean): Promise<void> {
    const queryId = deps.newId();
    phase = { name: "running", queryId };
    deps.dispatch({ type: "started", queryId, startedAt: deps.now(), confirmed });
    try {
      const outcome = await deps.executeQuery(sql, queryId, confirmed);
      deps.dispatch({ type: "finished", queryId, outcome });
    } catch (error) {
      deps.dispatch({ type: "failed", queryId, ...deps.describeError(error) });
    } finally {
      releaseIfRunning(queryId);
    }
  }

  async function request(sql: string): Promise<void> {
    if (phase.name !== "idle" || sql.trim() === "") return;
    phase = { name: "checking" };
    deps.dispatch({ type: "request", sql });
    let warnings: GuardWarning[];
    try {
      warnings = await deps.checkQuery(sql);
    } catch (error) {
      phase = { name: "idle" };
      deps.dispatch({ type: "checkFailed", message: deps.describeError(error).message });
      return;
    }
    if (warnings.length > 0) {
      phase = { name: "confirming", sql };
      deps.dispatch({ type: "needsConfirmation", warnings });
      return;
    }
    await execute(sql, false);
  }

  function confirm(): void {
    if (phase.name !== "confirming") return;
    void execute(phase.sql, true);
  }

  function dismiss(): void {
    if (phase.name !== "confirming") return;
    phase = { name: "idle" };
    deps.dispatch({ type: "dismiss" });
  }

  function stop(): void {
    if (phase.name !== "running") return;
    deps.cancelQuery(phase.queryId).catch(() => undefined);
  }

  return { request, confirm, dismiss, stop };
}
