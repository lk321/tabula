import { acceptCompletion, completionStatus } from "@codemirror/autocomplete";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { placeholder as placeholderExtension, tooltips } from "@codemirror/view";
import CodeMirror, { EditorView, Prec, keymap } from "@uiw/react-codemirror";
import { useEffect, useMemo, useState } from "react";

import { cn } from "@/lib/utils";

interface SingleLineEditorProps {
  value: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  onCancel?: () => void;
  extensions?: Extension[];
  placeholder?: string;
  label: string;
  className?: string;
  autoFocus?: boolean;
}

const COMPACT_THEME = EditorView.theme({
  "&": { fontSize: "12px", backgroundColor: "transparent" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "var(--font-mono, ui-monospace, monospace)", lineHeight: "26px" },
  ".cm-content": { padding: "0 8px", minHeight: "26px" },
  ".cm-line": { padding: "0" },
  ".cm-placeholder": { color: "var(--muted-foreground)" },
});

const SINGLE_LINE = EditorState.transactionFilter.of((transaction) =>
  transaction.newDoc.lines > 1 ? [] : transaction,
);

function inactive(view: EditorView): boolean {
  return completionStatus(view.state) !== "active";
}

function keysFor(onSubmit: () => void, onCancel: (() => void) | undefined): Extension {
  return Prec.highest(
    keymap.of([
      { key: "Tab", run: acceptCompletion },
      {
        key: "Enter",
        run: (view) => {
          if (!inactive(view)) return false;
          onSubmit();
          return true;
        },
      },
      {
        key: "Escape",
        run: (view) => {
          if (!inactive(view) || !onCancel) return false;
          onCancel();
          return true;
        },
      },
    ]),
  );
}

export function SingleLineEditor({
  value,
  onChange,
  onSubmit,
  onCancel,
  extensions = [],
  placeholder,
  label,
  className,
  autoFocus = false,
}: SingleLineEditorProps) {
  const [view, setView] = useState<EditorView | null>(null);
  const keys = useMemo(() => new Compartment(), []);

  useEffect(() => {
    view?.dispatch({ effects: keys.reconfigure(keysFor(onSubmit, onCancel)) });
  }, [view, keys, onSubmit, onCancel]);

  const all = useMemo(
    () => [
      ...extensions,
      keys.of([]),
      SINGLE_LINE,
      COMPACT_THEME,
      tooltips({ parent: document.body }),
      EditorView.contentAttributes.of({ "aria-label": label }),
      placeholderExtension(placeholder ?? ""),
    ],
    [extensions, keys, label, placeholder],
  );

  return (
    <CodeMirror
      value={value}
      onChange={onChange}
      onCreateEditor={setView}
      theme="dark"
      height="28px"
      autoFocus={autoFocus}
      className={cn(
        "border-input focus-within:border-ring focus-within:ring-ring/40 min-w-0 overflow-hidden rounded-md border focus-within:ring-[2px]",
        className,
      )}
      extensions={all}
      basicSetup={{
        lineNumbers: false,
        foldGutter: false,
        highlightActiveLine: false,
        highlightActiveLineGutter: false,
        indentOnInput: false,
        searchKeymap: false,
      }}
    />
  );
}
