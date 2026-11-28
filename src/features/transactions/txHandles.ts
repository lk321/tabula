import { useEffect, useRef } from "react";

export interface TxHandle {
  canEnd: () => boolean;
  commit: () => void;
  rollback: () => void;
}

const handles = new Map<string, TxHandle>();

export function getTxHandle(tabId: string): TxHandle | undefined {
  return handles.get(tabId);
}

export function useTxHandle(tabId: string, handle: TxHandle) {
  const latest = useRef(handle);
  useEffect(() => {
    latest.current = handle;
  });
  useEffect(() => {
    const stable: TxHandle = {
      canEnd: () => latest.current.canEnd(),
      commit: () => {
        latest.current.commit();
      },
      rollback: () => {
        latest.current.rollback();
      },
    };
    handles.set(tabId, stable);
    return () => {
      if (handles.get(tabId) === stable) handles.delete(tabId);
    };
  }, [tabId]);
}
