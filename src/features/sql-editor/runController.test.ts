import { describe, expect, it, vi } from "vitest";

import type { GuardWarning, QueryOutcome } from "@/types/ipc";

import { createRunController } from "./runController";
import type { RunAction } from "./runMachine";

const warning: GuardWarning = { kind: "drop", statement: "drop table t", message: "drops" };
const outcome: QueryOutcome = { results: [], elapsedMs: 1 };

function deferred<T>() {
  let resolve: (value: T) => void = () => undefined;
  let reject: (reason: unknown) => void = () => undefined;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function setup(warnings: GuardWarning[] = []) {
  const actions: RunAction[] = [];
  const executions: ReturnType<typeof deferred<QueryOutcome>>[] = [];
  const checkQuery = vi.fn(() => Promise.resolve(warnings));
  const executeQuery = vi.fn(() => {
    const pending = deferred<QueryOutcome>();
    executions.push(pending);
    return pending.promise;
  });
  const cancelQuery = vi.fn(() => Promise.resolve(null));
  let seq = 0;
  const controller = createRunController({
    checkQuery,
    executeQuery,
    cancelQuery,
    dispatch: (action) => actions.push(action),
    newId: () => `q${String((seq += 1))}`,
    now: () => 100,
    describeError: (error) => ({ message: String(error), cancelled: error === "cancelled" }),
  });
  return { controller, actions, executions, checkQuery, executeQuery, cancelQuery };
}

describe("createRunController", () => {
  it("executes once with confirmed=true even if the dialog close fires right after confirm", async () => {
    const t = setup([warning]);
    await t.controller.request("drop table t");
    expect(t.executeQuery).not.toHaveBeenCalled();
    t.controller.confirm();
    t.controller.dismiss();
    t.controller.confirm();
    expect(t.executeQuery).toHaveBeenCalledTimes(1);
    expect(t.executeQuery).toHaveBeenCalledWith("drop table t", "q1", true);
    expect(t.actions.some((a) => a.type === "dismiss")).toBe(false);
    await t.controller.request("select 1");
    expect(t.checkQuery).toHaveBeenCalledTimes(1);
  });

  it("ignores requests while running", async () => {
    const t = setup();
    const first = t.controller.request("select 1");
    await Promise.resolve();
    await Promise.resolve();
    expect(t.executeQuery).toHaveBeenCalledTimes(1);
    await t.controller.request("select 2");
    expect(t.checkQuery).toHaveBeenCalledTimes(1);
    expect(t.executeQuery).toHaveBeenCalledTimes(1);
    t.executions[0]?.resolve(outcome);
    await first;
    void t.controller.request("select 3");
    await Promise.resolve();
    await Promise.resolve();
    expect(t.executeQuery).toHaveBeenCalledTimes(2);
  });

  it("stop cancels the running query id", async () => {
    const t = setup();
    const run = t.controller.request("select sleep(9)");
    await Promise.resolve();
    await Promise.resolve();
    t.controller.stop();
    expect(t.cancelQuery).toHaveBeenCalledWith("q1");
    t.executions[0]?.reject("cancelled");
    await run;
    expect(t.actions.at(-1)).toEqual({
      type: "failed",
      queryId: "q1",
      message: "cancelled",
      cancelled: true,
    });
    t.cancelQuery.mockClear();
    t.controller.stop();
    expect(t.cancelQuery).not.toHaveBeenCalled();
  });

  it("dismiss while confirming executes nothing and frees the controller", async () => {
    const t = setup([warning]);
    await t.controller.request("drop table t");
    t.controller.dismiss();
    t.controller.confirm();
    expect(t.executeQuery).not.toHaveBeenCalled();
    expect(t.actions.at(-1)).toEqual({ type: "dismiss" });
    await t.controller.request("drop table t");
    expect(t.checkQuery).toHaveBeenCalledTimes(2);
  });

  it("does not execute when the check fails", async () => {
    const t = setup();
    t.checkQuery.mockRejectedValueOnce("boom");
    await t.controller.request("select 1");
    expect(t.executeQuery).not.toHaveBeenCalled();
    expect(t.actions.at(-1)).toEqual({ type: "checkFailed", message: "boom" });
  });

  it("settles each run with its own query id", async () => {
    const t = setup();
    const first = t.controller.request("select 1");
    await Promise.resolve();
    await Promise.resolve();
    t.executions[0]?.resolve(outcome);
    await first;
    const second = t.controller.request("select 2");
    await Promise.resolve();
    await Promise.resolve();
    t.executions[1]?.resolve(outcome);
    await second;
    const finished = t.actions.filter((a) => a.type === "finished");
    expect(finished.map((a) => a.queryId)).toEqual(["q1", "q2"]);
  });
});
