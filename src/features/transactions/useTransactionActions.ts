import { toast } from "sonner";

import { useTabs, type SqlEditorTabState } from "@/features/workspace/tabs";
import { errorMessage, ipc } from "@/lib/ipc";

import { AUTO_TX, type TxAction } from "./txState";

export function useTransactionActions(tab: SqlEditorTabState) {
  const { dispatch } = useTabs();
  const tx = tab.tx ?? AUTO_TX;

  function send(action: TxAction) {
    dispatch({ type: "tx", tabId: tab.id, action });
  }

  async function end(commit: boolean): Promise<boolean> {
    const info = tx.info;
    if (info === null) return true;
    try {
      await (commit ? ipc.commitTransaction(info.id) : ipc.rollbackTransaction(info.id));
      send({ type: "ended" });
      toast.success(commit ? "Transaction committed" : "Transaction rolled back");
      return true;
    } catch (error) {
      toast.error(errorMessage(error));
      try {
        send({ type: "updated", info: await ipc.transactionStatus(info.id) });
      } catch {
        send({ type: "ended" });
      }
      return false;
    }
  }

  return {
    tx,
    commit: () => end(true),
    rollback: () => end(false),
    setManual: () => {
      send({ type: "setManual" });
    },
    setAuto: () => {
      send({ type: "setAuto" });
    },
  };
}
