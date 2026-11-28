import { useEffect } from "react";
import { toast } from "sonner";

import { useTabs, type SqlEditorTabState } from "@/features/workspace/tabs";
import { ipc } from "@/lib/ipc";

import { ENDED_MESSAGE } from "./trackedExecute";

const WATCH_INTERVAL_MS = 60_000;

export function useTransactionWatch(tab: SqlEditorTabState) {
  const { dispatch } = useTabs();
  const transactionId = tab.tx?.info?.id ?? null;
  const tabId = tab.id;

  useEffect(() => {
    if (transactionId === null) return;
    let active = true;
    const timer = setInterval(() => {
      void ipc
        .transactionStatus(transactionId)
        .then((info) => {
          if (!active || info.state !== "closed") return;
          dispatch({ type: "tx", tabId, action: { type: "updated", info } });
          toast.warning(ENDED_MESSAGE);
        })
        .catch(() => undefined);
    }, WATCH_INTERVAL_MS);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, [transactionId, tabId, dispatch]);
}
