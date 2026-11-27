import { describe, expect, it } from "vitest";

import type { GuardWarning, QueryOutcome } from "@/types/ipc";

import { initialRunState, runReducer, type RunAction, type RunState } from "./runMachine";

const warning: GuardWarning = { kind: "drop", statement: "drop table t", message: "drops" };
const outcome: QueryOutcome = { results: [], elapsedMs: 5 };

function apply(actions: RunAction[], from: RunState = initialRunState): RunState {
  return actions.reduce(runReducer, from);
}

describe("runReducer", () => {
  it("runs directly when there are no warnings", () => {
    const state = apply([
      { type: "request", sql: "select 1" },
      { type: "started", queryId: "q1", startedAt: 1, confirmed: false },
    ]);
    expect(state).toEqual({
      status: "running",
      sql: "select 1",
      queryId: "q1",
      startedAt: 1,
      confirmed: false,
    });
  });

  it("never executes after the dialog is cancelled", () => {
    const confirming = apply([
      { type: "request", sql: "drop table t" },
      { type: "needsConfirmation", warnings: [warning] },
    ]);
    expect(confirming.status).toBe("confirming");
    const afterCancel = apply([{ type: "dismiss" }], confirming);
    expect(afterCancel).toEqual({ status: "idle" });
    const late = apply(
      [{ type: "started", queryId: "q", startedAt: 1, confirmed: true }],
      afterCancel,
    );
    expect(late.status).toBe("idle");
  });

  it("cancelling restores the previous result", () => {
    const done = apply([
      { type: "request", sql: "select 1" },
      { type: "started", queryId: "q1", startedAt: 1, confirmed: false },
      { type: "finished", queryId: "q1", outcome },
    ]);
    const restored = apply(
      [
        { type: "request", sql: "drop table t" },
        { type: "needsConfirmation", warnings: [warning] },
        { type: "dismiss" },
      ],
      done,
    );
    expect(restored).toEqual(done);
  });

  it("confirming yields exactly one running state with confirmed true", () => {
    const confirming = apply([
      { type: "request", sql: "drop table t" },
      { type: "needsConfirmation", warnings: [warning] },
    ]);
    const started: RunAction = { type: "started", queryId: "q2", startedAt: 2, confirmed: true };
    const running = apply([started], confirming);
    expect(running).toEqual({
      status: "running",
      sql: "drop table t",
      queryId: "q2",
      startedAt: 2,
      confirmed: true,
    });
    const again = apply([{ ...started, queryId: "q3" }], running);
    expect(again).toBe(running);
  });

  it("does not start unconfirmed from the confirming state", () => {
    const confirming = apply([
      { type: "request", sql: "drop table t" },
      { type: "needsConfirmation", warnings: [warning] },
    ]);
    const next = apply(
      [{ type: "started", queryId: "q", startedAt: 1, confirmed: false }],
      confirming,
    );
    expect(next).toBe(confirming);
  });

  it("ignores requests while busy", () => {
    const checking = apply([{ type: "request", sql: "select 1" }]);
    expect(apply([{ type: "request", sql: "select 2" }], checking)).toBe(checking);
    const confirming = apply([{ type: "needsConfirmation", warnings: [warning] }], checking);
    expect(apply([{ type: "request", sql: "select 2" }], confirming)).toBe(confirming);
    const running = apply(
      [{ type: "started", queryId: "q", startedAt: 1, confirmed: true }],
      confirming,
    );
    expect(apply([{ type: "request", sql: "select 2" }], running)).toBe(running);
  });

  it("ignores blank requests", () => {
    expect(apply([{ type: "request", sql: "  \n" }])).toBe(initialRunState);
  });

  it("maps a cancelled error to a cancelled failure", () => {
    const state = apply([
      { type: "request", sql: "select sleep(9)" },
      { type: "started", queryId: "q1", startedAt: 1, confirmed: false },
      { type: "failed", queryId: "q1", message: "Query cancelled", cancelled: true },
    ]);
    expect(state).toEqual({ status: "failed", message: "Query cancelled", cancelled: true });
  });

  it("ignores results for a different query id", () => {
    const running = apply([
      { type: "request", sql: "select 1" },
      { type: "started", queryId: "q1", startedAt: 1, confirmed: false },
    ]);
    expect(apply([{ type: "finished", queryId: "other", outcome }], running)).toBe(running);
  });

  it("fails without executing when the check fails", () => {
    const state = apply([
      { type: "request", sql: "select 1" },
      { type: "checkFailed", message: "boom" },
    ]);
    expect(state).toEqual({ status: "failed", message: "boom", cancelled: false });
  });
});
