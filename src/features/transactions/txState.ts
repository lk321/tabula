import type { TransactionInfo } from "@/types/ipc";

export interface TabTx {
  manual: boolean;
  info: TransactionInfo | null;
}

export type TxAction =
  | { type: "setManual" }
  | { type: "setAuto" }
  | { type: "began"; info: TransactionInfo }
  | { type: "updated"; info: TransactionInfo }
  | { type: "ended" };

export const AUTO_TX: TabTx = { manual: false, info: null };

export function txReducer(state: TabTx, action: TxAction): TabTx {
  switch (action.type) {
    case "setManual":
      return state.manual ? state : { ...state, manual: true };
    case "setAuto":
      return state.info === null ? AUTO_TX : state;
    case "began":
      return { manual: true, info: action.info };
    case "updated":
      if (action.info.state === "closed") return { ...state, info: null };
      return state.info?.id === action.info.id ? { ...state, info: action.info } : state;
    case "ended":
      return { ...state, info: null };
  }
}

export function isTransactionOpen(tx: TabTx | undefined): boolean {
  return tx?.info != null;
}

export function isTransactionAborted(tx: TabTx | undefined): boolean {
  return tx?.info?.state === "aborted";
}

export type PillTone = "open" | "aborted";

export interface ToolbarTx {
  showMode: boolean;
  manual: boolean;
  pill: { tone: PillTone; label: string } | null;
  canEnd: boolean;
  runBlocked: boolean;
}

export function pluralStatements(count: number): string {
  return `${String(count)} ${count === 1 ? "stmt" : "stmts"}`;
}

function pillOf(info: TransactionInfo | null): ToolbarTx["pill"] {
  if (info === null) return null;
  if (info.state === "aborted") return { tone: "aborted", label: "Rollback required" };
  return { tone: "open", label: `Transaction · ${pluralStatements(info.statements)}` };
}

export function toolbarTx(tx: TabTx | undefined, supported: boolean, busy: boolean): ToolbarTx {
  if (!supported) {
    return { showMode: false, manual: false, pill: null, canEnd: false, runBlocked: false };
  }
  const current = tx ?? AUTO_TX;
  return {
    showMode: true,
    manual: current.manual,
    pill: pillOf(current.info),
    canEnd: current.info !== null && !busy,
    runBlocked: current.info?.state === "aborted",
  };
}

export type TabCloseDecision = "close" | "confirm" | "transaction";

export function closeDecisionFor(sql: { dirty: boolean; tx?: TabTx } | null): TabCloseDecision {
  if (sql === null) return "close";
  if (isTransactionOpen(sql.tx)) return "transaction";
  return sql.dirty ? "confirm" : "close";
}
