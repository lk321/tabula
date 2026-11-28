import { useEffect, useRef } from "react";

import { registerEditorHandle, type EditorHandle } from "./editorHandles";

export function useEditorHandle(tabId: string, handle: EditorHandle) {
  const latest = useRef(handle);
  useEffect(() => {
    latest.current = handle;
  });
  useEffect(
    () =>
      registerEditorHandle(tabId, {
        run: () => {
          latest.current.run();
        },
        runAll: () => {
          latest.current.runAll();
        },
        stop: () => {
          latest.current.stop();
        },
        toggleHistory: () => {
          latest.current.toggleHistory();
        },
        isRunning: () => latest.current.isRunning(),
        getText: () => latest.current.getText(),
        save: () => {
          latest.current.save();
        },
        saveAs: () => {
          latest.current.saveAs();
        },
        rename: () => {
          latest.current.rename();
        },
        requestDelete: () => {
          latest.current.requestDelete();
        },
      }),
    [tabId],
  );
}
