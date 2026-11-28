import { useSyncExternalStore } from "react";

export interface RollbackPrompt {
  count: number;
  settle: (confirmed: boolean) => void;
}

let current: RollbackPrompt | null = null;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function confirmRollback(count: number): Promise<boolean> {
  current?.settle(false);
  return new Promise((resolve) => {
    const prompt: RollbackPrompt = {
      count,
      settle: (confirmed) => {
        if (current === prompt) current = null;
        emit();
        resolve(confirmed);
      },
    };
    current = prompt;
    emit();
  });
}

export function useRollbackPrompt(): RollbackPrompt | null {
  return useSyncExternalStore(subscribe, () => current);
}
