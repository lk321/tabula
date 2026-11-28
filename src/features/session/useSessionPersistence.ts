import { useEffect, useRef } from "react";

import type { TabsState } from "@/features/workspace/tabs";
import { ipc } from "@/lib/ipc";

import { pruneSession, sessionMaps, subscribeSession } from "./sessionStore";
import { snapshotFrom } from "./snapshot";

export const SAVE_DEBOUNCE_MS = 500;

export function useSessionPersistence(state: TabsState, enabled: boolean) {
  const stateRef = useRef(state);
  const scheduleRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    stateRef.current = state;
    pruneSession(new Set(state.tabs.map((tab) => tab.id)));
    scheduleRef.current?.();
  }, [state]);

  useEffect(() => {
    if (!enabled) return;
    let timer: ReturnType<typeof setTimeout> | undefined;

    function flush() {
      clearTimeout(timer);
      const { texts, historyOpen } = sessionMaps();
      ipc.saveSession(snapshotFrom(stateRef.current, texts, historyOpen)).catch(() => undefined);
    }

    function schedule() {
      clearTimeout(timer);
      timer = setTimeout(flush, SAVE_DEBOUNCE_MS);
    }

    scheduleRef.current = schedule;
    const unsubscribe = subscribeSession(schedule);
    window.addEventListener("pagehide", flush);
    return () => {
      clearTimeout(timer);
      scheduleRef.current = null;
      unsubscribe();
      window.removeEventListener("pagehide", flush);
    };
  }, [enabled]);
}
