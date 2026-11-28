import { describe, expect, it } from "vitest";

import type { TransactionInfo } from "@/types/ipc";

import { AUTO_TX, closeDecisionFor, toolbarTx, txReducer, type TabTx } from "./txState";

const open: TransactionInfo = { id: "t1", state: "open", statements: 3 };
const aborted: TransactionInfo = { id: "t1", state: "aborted", statements: 3 };
const active: TabTx = { manual: true, info: open };

describe("txReducer", () => {
  it("switches to manual and back to auto when nothing is open", () => {
    const manual = txReducer(AUTO_TX, { type: "setManual" });
    expect(manual).toEqual({ manual: true, info: null });
    expect(txReducer(manual, { type: "setAuto" })).toEqual(AUTO_TX);
  });

  it("refuses to leave manual mode while a transaction is open", () => {
    expect(txReducer(active, { type: "setAuto" })).toBe(active);
  });

  it("tracks began, updated and ended", () => {
    const began = txReducer(AUTO_TX, { type: "began", info: open });
    expect(began).toEqual(active);
    const next = txReducer(began, { type: "updated", info: aborted });
    expect(next.info?.state).toBe("aborted");
    expect(txReducer(next, { type: "ended" })).toEqual({ manual: true, info: null });
  });

  it("clears the transaction when the server reports it closed", () => {
    const closed: TransactionInfo = { id: "t1", state: "closed", statements: 0 };
    expect(txReducer(active, { type: "updated", info: closed })).toEqual({
      manual: true,
      info: null,
    });
  });

  it("ignores updates for a different transaction", () => {
    const other: TransactionInfo = { id: "t2", state: "open", statements: 9 };
    expect(txReducer(active, { type: "updated", info: other })).toBe(active);
  });
});

describe("toolbarTx", () => {
  it("hides everything for engines without transactions", () => {
    const view = toolbarTx(active, false, false);
    expect(view.showMode).toBe(false);
    expect(view.pill).toBeNull();
  });

  it("shows the mode control without a pill in auto-commit", () => {
    const view = toolbarTx(undefined, true, false);
    expect(view).toMatchObject({ showMode: true, manual: false, pill: null, canEnd: false });
  });

  it("shows an amber pill with the statement count", () => {
    const view = toolbarTx(active, true, false);
    expect(view.pill).toEqual({ tone: "open", label: "Transaction · 3 stmts" });
    expect(view.canEnd).toBe(true);
    expect(view.runBlocked).toBe(false);
  });

  it("uses the singular for one statement", () => {
    const one: TabTx = { manual: true, info: { ...open, statements: 1 } };
    expect(toolbarTx(one, true, false).pill?.label).toBe("Transaction · 1 stmt");
  });

  it("flags rollback required and blocks run when aborted", () => {
    const view = toolbarTx({ manual: true, info: aborted }, true, false);
    expect(view.pill).toEqual({ tone: "aborted", label: "Rollback required" });
    expect(view.runBlocked).toBe(true);
  });

  it("disables commit and rollback while a statement runs", () => {
    expect(toolbarTx(active, true, true).canEnd).toBe(false);
  });
});

describe("closeDecisionFor", () => {
  it("closes non-sql tabs immediately", () => {
    expect(closeDecisionFor(null)).toBe("close");
  });

  it("asks about the transaction before the unsaved changes", () => {
    expect(closeDecisionFor({ dirty: true, tx: active })).toBe("transaction");
    expect(closeDecisionFor({ dirty: false, tx: active })).toBe("transaction");
  });

  it("asks to discard when only dirty", () => {
    expect(closeDecisionFor({ dirty: true })).toBe("confirm");
    expect(closeDecisionFor({ dirty: true, tx: { manual: true, info: null } })).toBe("confirm");
  });

  it("closes clean tabs", () => {
    expect(closeDecisionFor({ dirty: false })).toBe("close");
  });
});
