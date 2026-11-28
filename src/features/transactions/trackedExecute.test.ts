import { beforeEach, describe, expect, it, vi } from "vitest";

import type { QueryOutcome, TransactionInfo } from "@/types/ipc";

import { AUTO_TX, type TabTx, type TxAction } from "./txState";

vi.mock("sonner", () => ({ toast: { warning: vi.fn(), success: vi.fn(), error: vi.fn() } }));

const ipc = vi.hoisted(() => ({
  beginTransaction: vi.fn(),
  executeQuery: vi.fn(),
  transactionStatus: vi.fn(),
}));
vi.mock("@/lib/ipc", () => ({ ipc }));

import { trackedExecute, type TrackedRun } from "./trackedExecute";

const run: TrackedRun = {
  connectionId: "c1",
  database: "db",
  maxRows: 10,
  sql: "UPDATE t SET a = 1",
  queryId: "q1",
  confirmed: false,
};

const info: TransactionInfo = { id: "t1", state: "open", statements: 1 };
const outcome: QueryOutcome = { results: [], elapsedMs: 1, transaction: info };

function bridge(tx: TabTx) {
  const sent: TxAction[] = [];
  return {
    sent,
    current: () => tx,
    send: (action: TxAction) => {
      sent.push(action);
    },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("trackedExecute", () => {
  it("runs plainly in auto-commit without a transaction id", async () => {
    ipc.executeQuery.mockResolvedValue({ results: [], elapsedMs: 1 });
    const b = bridge(AUTO_TX);
    await trackedExecute(run, b);
    expect(ipc.beginTransaction).not.toHaveBeenCalled();
    expect(ipc.executeQuery.mock.calls[0]?.[2]).toMatchObject({ transactionId: null });
    expect(b.sent).toEqual([]);
  });

  it("begins lazily on the first manual statement and reports the outcome", async () => {
    ipc.beginTransaction.mockResolvedValue({ ...info, statements: 0 });
    ipc.executeQuery.mockResolvedValue(outcome);
    const b = bridge({ manual: true, info: null });
    await trackedExecute(run, b);
    expect(ipc.beginTransaction).toHaveBeenCalledWith("c1", "db");
    expect(ipc.executeQuery.mock.calls[0]?.[2]).toMatchObject({ transactionId: "t1" });
    expect(b.sent.map((action) => action.type)).toEqual(["began", "updated"]);
  });

  it("reuses the open transaction", async () => {
    ipc.executeQuery.mockResolvedValue(outcome);
    await trackedExecute(run, bridge({ manual: true, info }));
    expect(ipc.beginTransaction).not.toHaveBeenCalled();
  });

  it("refuses to run while the transaction is aborted", async () => {
    const aborted: TabTx = { manual: true, info: { ...info, state: "aborted" } };
    await expect(trackedExecute(run, bridge(aborted))).rejects.toThrow(/aborted/);
    expect(ipc.executeQuery).not.toHaveBeenCalled();
  });

  it("refreshes the transaction state after a failed statement", async () => {
    ipc.executeQuery.mockRejectedValue(new Error("syntax error"));
    ipc.transactionStatus.mockResolvedValue({ ...info, state: "aborted" });
    const b = bridge({ manual: true, info });
    await expect(trackedExecute(run, b)).rejects.toThrow("syntax error");
    expect(b.sent).toEqual([{ type: "updated", info: { ...info, state: "aborted" } }]);
  });
});
