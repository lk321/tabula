import { useSyncExternalStore } from "react";

import type { HostKeyIssue } from "@/lib/ipc";

export interface HostKeyPromptRequest {
  issue: HostKeyIssue;
  connectionId?: string;
  onTrusted?: () => void;
  onManage?: () => void;
}

let current: HostKeyPromptRequest | null = null;
const listeners = new Set<() => void>();

function emit() {
  for (const listener of listeners) listener();
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot() {
  return current;
}

export function promptHostKey(request: HostKeyPromptRequest) {
  if (current !== null) return;
  current = request;
  emit();
}

export function dismissHostKeyPrompt() {
  if (current === null) return;
  current = null;
  emit();
}

export function useHostKeyPromptRequest() {
  return useSyncExternalStore(subscribe, getSnapshot);
}
