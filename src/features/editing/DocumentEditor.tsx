import { javascript } from "@codemirror/lang-javascript";
import CodeMirror from "@uiw/react-codemirror";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { checkDocumentText } from "./documentJson";

interface DocumentEditorProps {
  initialText: string;
  saveLabel: string;
  cancelLabel: string;
  onSave: (text: string) => void;
  onCancel: () => void;
}

export function DocumentEditor({
  initialText,
  saveLabel,
  cancelLabel,
  onSave,
  onCancel,
}: DocumentEditorProps) {
  const [text, setText] = useState(initialText);
  const problem = checkDocumentText(text);

  function save() {
    if (problem === null) onSave(text);
  }

  return (
    <div
      className="border-ring/60 my-1 flex flex-col gap-1 rounded-md border"
      onKeyDown={(event) => {
        if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
          event.preventDefault();
          save();
        } else if (event.key === "Escape") {
          event.stopPropagation();
          onCancel();
        }
      }}
    >
      <CodeMirror
        value={text}
        theme="dark"
        autoFocus
        extensions={[javascript()]}
        basicSetup={{ lineNumbers: false, foldGutter: false }}
        maxHeight="320px"
        onChange={setText}
        aria-label="Document JSON"
      />
      <div className="flex items-center gap-2 px-2 pb-1.5">
        <span className="text-destructive min-w-0 flex-1 truncate" role="status">
          {problem ?? ""}
        </span>
        <Button variant="ghost" size="xs" onClick={onCancel}>
          {cancelLabel}
        </Button>
        <Button size="xs" disabled={problem !== null} onClick={save}>
          {saveLabel}
        </Button>
      </div>
    </div>
  );
}
