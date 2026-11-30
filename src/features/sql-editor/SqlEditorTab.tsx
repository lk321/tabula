import { useQueryClient } from "@tanstack/react-query";
import CodeMirror, { EditorView, Prec, keymap } from "@uiw/react-codemirror";
import { useMemo, useRef, useState } from "react";

import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import { getEditorHandle } from "@/features/commands/editorHandles";
import { useEditorHandle } from "@/features/commands/useEditorHandle";
import { HistoryPanel } from "@/features/history/HistoryPanel";
import {
  getEditorText,
  isHistoryOpen,
  setEditorText,
  setHistoryOpen,
} from "@/features/session/sessionStore";
import { useSavedQueryActions } from "@/features/saved-queries/useSavedQueryActions";
import { useTxHandle } from "@/features/transactions/txHandles";
import { useTransactionActions } from "@/features/transactions/useTransactionActions";
import { useTransactionWatch } from "@/features/transactions/useTransactionWatch";
import { isDirty, useTabs, type SqlEditorTabState } from "@/features/workspace/tabs";
import { useCapabilities, useConnection } from "@/lib/queries";

import { buildEditorLanguage } from "./editorLanguage";
import { EditorToolbar } from "./EditorToolbar";
import { GuardDialog } from "./GuardDialog";
import { ResultsPanel } from "./ResultsPanel";
import type { StatementLocator } from "./statementHighlight";
import { useResultEditing } from "./useResultEditing";
import { useRunQuery } from "./useRunQuery";

function sqlToRun(view: EditorView, locate: StatementLocator): string {
  const { from, to } = view.state.selection.main;
  if (from !== to) return view.state.sliceDoc(from, to);
  return locate(view.state.doc.toString(), from)?.text ?? "";
}

export function SqlEditorTab({ tab }: { tab: SqlEditorTabState }) {
  const connection = useConnection(tab.connectionId);
  const capabilities = useCapabilities(tab.connectionId);
  const [text, setText] = useState(() => getEditorText(tab.id) ?? tab.initialSql);
  const { dispatch } = useTabs();
  const [historyOpen, setHistoryOpenState] = useState(() => isHistoryOpen(tab.id));
  const viewRef = useRef<EditorView | null>(null);
  const { state, request, confirm, dismiss, stop } = useRunQuery(tab);
  const engine = connection.data?.engine;
  const production = connection.data?.production ?? false;
  const queryClient = useQueryClient();
  const connectionId = tab.connectionId;
  const database = tab.database ?? connection.data?.database ?? null;

  const queryLanguage = capabilities.data?.queryLanguage ?? "sql";
  const editorLanguage = useMemo(
    () =>
      buildEditorLanguage({ language: queryLanguage, engine, database, connectionId, queryClient }),
    [queryLanguage, engine, database, connectionId, queryClient],
  );
  const { locate } = editorLanguage;
  const resultEditing = useResultEditing({
    connectionId,
    state,
    tx: tab.tx,
    language: capabilities.data?.queryLanguage,
    engine,
    database,
    production,
    request,
  });

  const extensions = useMemo(
    () => [
      editorLanguage.extensions,
      Prec.highest(
        keymap.of([
          {
            key: "Mod-Enter",
            run: () => {
              getEditorHandle(tab.id)?.run();
              return true;
            },
          },
          {
            key: "Mod-Shift-Enter",
            run: () => {
              getEditorHandle(tab.id)?.runAll();
              return true;
            },
          },
          {
            key: "Mod-.",
            run: () => {
              stop();
              return true;
            },
          },
        ]),
      ),
    ],
    [editorLanguage, tab.id, stop],
  );

  function onRunClick() {
    if (viewRef.current) resultEditing.run(sqlToRun(viewRef.current, locate));
  }

  function onRunAllClick() {
    if (viewRef.current) resultEditing.run(viewRef.current.state.doc.toString());
  }

  function changeHistory(open: boolean) {
    setHistoryOpenState(open);
    setHistoryOpen(tab.id, open);
  }

  function toggleHistory() {
    changeHistory(!historyOpen);
  }

  function getText() {
    return viewRef.current?.state.doc.toString() ?? text;
  }

  function onTextChange(value: string) {
    setText(value);
    setEditorText(tab.id, value);
    const dirty = isDirty(value, tab.savedQueryId === null ? null : tab.initialSql);
    if (dirty !== tab.dirty) dispatch({ type: "setDirty", tabId: tab.id, dirty });
  }

  const { actions, dialogs } = useSavedQueryActions(tab, getText);

  const transaction = useTransactionActions(tab);
  useTransactionWatch(tab);
  useTxHandle(tab.id, {
    canEnd: () => transaction.tx.info !== null && state.status !== "running",
    commit: () => {
      void transaction.commit();
    },
    rollback: () => {
      void transaction.rollback();
    },
  });

  useEditorHandle(tab.id, {
    run: onRunClick,
    runAll: onRunAllClick,
    stop,
    toggleHistory,
    isRunning: () => state.status === "running",
    getText,
    ...actions,
  });

  return (
    <div className="flex h-full min-w-0">
      <div className="h-full min-w-0 flex-1">
        <ResizablePanelGroup orientation="vertical" className="h-full">
          <ResizablePanel defaultSize={45} minSize={15}>
            <div className="flex h-full min-h-0 flex-col">
              <EditorToolbar
                tab={tab}
                transactionsSupported={capabilities.data?.transactions === true}
                database={tab.database}
                production={production}
                running={state.status === "running"}
                checking={state.status === "checking" || state.status === "confirming"}
                onRun={onRunClick}
                onRunAll={onRunAllClick}
                onStop={stop}
                historyOpen={historyOpen}
                onToggleHistory={toggleHistory}
              />
              <div className="min-h-0 flex-1">
                <CodeMirror
                  value={text}
                  onChange={onTextChange}
                  onCreateEditor={(view) => {
                    viewRef.current = view;
                  }}
                  theme="dark"
                  height="100%"
                  className="h-full text-sm"
                  extensions={extensions}
                  basicSetup={{ foldGutter: false }}
                />
              </div>
            </div>
          </ResizablePanel>
          <ResizableHandle />
          <ResizablePanel defaultSize={55} minSize={15}>
            <ResultsPanel state={state} connectionId={tab.connectionId} edit={resultEditing.edit} />
          </ResizablePanel>
          {dialogs}
          {resultEditing.dialog}
          <GuardDialog
            warnings={state.status === "confirming" ? state.warnings : null}
            production={production}
            onConfirm={confirm}
            onCancel={dismiss}
          />
        </ResizablePanelGroup>
      </div>
      {historyOpen && (
        <HistoryPanel
          connectionId={tab.connectionId}
          onClose={() => {
            changeHistory(false);
          }}
        />
      )}
    </div>
  );
}
