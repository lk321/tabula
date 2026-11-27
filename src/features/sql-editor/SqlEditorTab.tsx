import { MSSQL, MySQL, sql } from "@codemirror/lang-sql";
import CodeMirror, { EditorView, Prec, keymap } from "@uiw/react-codemirror";
import { Play } from "lucide-react";
import { useMemo, useRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { ResizableHandle, ResizablePanel, ResizablePanelGroup } from "@/components/ui/resizable";
import type { SqlEditorTabState } from "@/features/workspace/tabs";
import { useConnection } from "@/lib/queries";

import { ResultsPanel } from "./ResultsPanel";
import { useRunQuery } from "./useRunQuery";

function sqlToRun(view: EditorView): string {
  const { from, to } = view.state.selection.main;
  return from === to ? view.state.doc.toString() : view.state.sliceDoc(from, to);
}

export function SqlEditorTab({ tab }: { tab: SqlEditorTabState }) {
  const connection = useConnection(tab.connectionId);
  const [text, setText] = useState("");
  const viewRef = useRef<EditorView | null>(null);
  const { run, outcome, error, isPending, submittedAt } = useRunQuery(tab);
  const engine = connection.data?.engine;

  const extensions = useMemo(
    () => [
      sql({ dialect: engine === "mssql" ? MSSQL : engine === "mysql" ? MySQL : undefined }),
      Prec.highest(
        keymap.of([
          {
            key: "Mod-Enter",
            run: (view) => {
              run(sqlToRun(view));
              return true;
            },
          },
        ]),
      ),
    ],
    [engine, run],
  );

  function onRunClick() {
    if (viewRef.current) run(sqlToRun(viewRef.current));
  }

  return (
    <ResizablePanelGroup orientation="vertical" className="h-full">
      <ResizablePanel defaultSize={45} minSize={15}>
        <div className="flex h-full min-h-0 flex-col">
          <div className="border-border flex h-9 shrink-0 items-center gap-3 border-b px-2">
            <Button size="sm" className="h-7 gap-1.5" disabled={isPending} onClick={onRunClick}>
              <Play className="size-3.5" />
              Run
              <span className="text-primary-foreground/70 text-[10px]">⌘↵</span>
            </Button>
            <span className="text-muted-foreground text-xs">
              {tab.database ?? "default database"}
            </span>
          </div>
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
        <ResultsPanel
          outcome={outcome}
          error={error}
          isPending={isPending}
          submittedAt={submittedAt}
        />
      </ResizablePanel>
    </ResizablePanelGroup>
  );
}
