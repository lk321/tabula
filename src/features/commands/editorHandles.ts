export interface EditorHandle {
  run: () => void;
  runAll: () => void;
  stop: () => void;
  toggleHistory: () => void;
  isRunning: () => boolean;
  getText: () => string;
  save: () => void;
  saveAs: () => void;
  rename: () => void;
  requestDelete: () => void;
}

const handles = new Map<string, EditorHandle>();

export function registerEditorHandle(tabId: string, handle: EditorHandle): () => void {
  handles.set(tabId, handle);
  return () => {
    if (handles.get(tabId) === handle) handles.delete(tabId);
  };
}

export function getEditorHandle(tabId: string): EditorHandle | undefined {
  return handles.get(tabId);
}

export function editorHandleCount(): number {
  return handles.size;
}
