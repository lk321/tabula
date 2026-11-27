import { MSSQL, MySQL, sql } from "@codemirror/lang-sql";
import CodeMirror, { EditorView, Prec, keymap } from "@uiw/react-codemirror";
import { useMemo, useRef, useState } from "react";

import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import type { SqlEditorTabState } from "@/features/workspace/tabs";
import { useConnection } from "@/lib/queries";

import { EditorToolbar } from "./EditorToolbar";
import { GuardDialog } from "./GuardDialog";
import { ResultsPanel } from "./ResultsPanel";
import { statementHighlight } from "./statementHighlight";
import { statementAt } from "./statements";
import { useRunQuery } from "./useRunQuery";

function sqlToRun(view: EditorView): string {
  const { from, to } = view.state.selection.main;
  if (from !== to) return view.state.sliceDoc(from, to);
  return statementAt(view.state.doc.toString(), from)?.text ?? "";
}

export function SqlEditorTab({ tab }: { tab: SqlEditorTabState }) {
  const connection = useConnection(tab.connectionId);
  const [text, setText] = useState("");
  const viewRef = useRef<EditorView | null>(null);
  const { state, request, confirm, dismiss, stop } = useRunQuery(tab);
  const engine = connection.data?.engine;
  const production = connection.data?.production ?? false;

  const extensions = useMemo(
    () => [
      sql({ dialect: engine === "mssql" ? MSSQL : engine === "mysql" ? MySQL : undefined }),
      statementHighlight,
      Prec.highest(
        keymap.of([
          {
            key: "Mod-Enter",
            run: (view) => {
              void request(sqlToRun(view));
              return true;
            },
          },
          {
            key: "Mod-Shift-Enter",
            run: (view) => {
              void request(view.state.doc.toString());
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
    [engine, request, stop],
  );

  function onRunClick() {
    if (viewRef.current) void request(sqlToRun(viewRef.current));
  }

  function onRunAllClick() {
    if (viewRef.current) void request(viewRef.current.state.doc.toString());
  }

  return (
    <ResizablePanelGroup orientation="vertical" className="h-full">
      <ResizablePanel defaultSize={45} minSize={15}>
        <div className="flex h-full min-h-0 flex-col">
          <EditorToolbar
            database={tab.database}
            production={production}
            running={state.status === "running"}
            checking={state.status === "checking" || state.status === "confirming"}
            onRun={onRunClick}
            onRunAll={onRunAllClick}
            onStop={stop}
          />
          <div className="min-h-0 flex-1">
            <CodeMirror
              value={text}
              onChange={setText}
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
        <ResultsPanel state={state} />
      </ResizablePanel>
      <GuardDialog
        warnings={state.status === "confirming" ? state.warnings : null}
        production={production}
        onConfirm={confirm}
        onCancel={dismiss}
      />
    </ResizablePanelGroup>
  );
}
