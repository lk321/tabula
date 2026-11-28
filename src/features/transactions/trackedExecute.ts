import { toast } from "sonner";

import { ipc } from "@/lib/ipc";
import type { QueryOutcome } from "@/types/ipc";

import { AUTO_TX, type TabTx, type TxAction } from "./txState";

export interface TxBridge {
  current: () => TabTx;
  send: (action: TxAction) => void;
}

export interface TrackedRun {
  connectionId: string;
  database: string | null;
  maxRows: number;
  sql: string;
  queryId: string;
  confirmed: boolean;
}

export const ENDED_MESSAGE = "The transaction was rolled back by the server";

async function syncAfterFailure(id: string, bridge: TxBridge): Promise<void> {
  try {
    const info = await ipc.transactionStatus(id);
    bridge.send({ type: "updated", info });
    if (info.state === "closed") toast.warning(ENDED_MESSAGE);
  } catch {
    bridge.send({ type: "ended" });
  }
}

export async function trackedExecute(run: TrackedRun, bridge: TxBridge): Promise<QueryOutcome> {
  const tx = bridge.current();
  if (tx.info?.state === "aborted") {
    throw new Error("The transaction is aborted. Roll it back to continue.");
  }
  let transactionId = tx.info?.id ?? null;
  if (tx.manual && transactionId === null) {
    const info = await ipc.beginTransaction(run.connectionId, run.database);
    bridge.send({ type: "began", info });
    transactionId = info.id;
  }
  try {
    const outcome = await ipc.executeQuery(run.connectionId, run.sql, {
      database: run.database,
      maxRows: run.maxRows,
      queryId: run.queryId,
      confirmed: run.confirmed,
      transactionId,
    });
    if (outcome.transaction) {
      bridge.send({ type: "updated", info: outcome.transaction });
      if (outcome.transaction.state === "closed") toast.warning(ENDED_MESSAGE);
    }
    return outcome;
  } catch (error) {
    if (transactionId !== null) await syncAfterFailure(transactionId, bridge);
    throw error;
  }
}

export interface TxCell {
  get: () => TabTx;
  set: (tx: TabTx | undefined) => void;
}

export function createTxCell(initial: TabTx | undefined): TxCell {
  let value = initial ?? AUTO_TX;
  return {
    get: () => value,
    set: (tx) => {
      value = tx ?? AUTO_TX;
    },
  };
}
