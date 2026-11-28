import { StandardSQL, sql } from "@codemirror/lang-sql";
import CodeMirror from "@uiw/react-codemirror";
import { Copy } from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/ipc";
import { useConnection } from "@/lib/queries";

import { DIALECTS } from "@/features/sql-editor/dialects";
import { Section } from "./Section";

export function DdlSection({ connectionId, ddl }: { connectionId: string; ddl: string }) {
  const engine = useConnection(connectionId).data?.engine;
  const dialect = engine ? DIALECTS[engine] : StandardSQL;

  function copy() {
    navigator.clipboard
      .writeText(ddl)
      .then(() => {
        toast.success("DDL copied");
      })
      .catch((error: unknown) => {
        toast.error(`Copy failed: ${errorMessage(error)}`);
      });
  }

  return (
    <Section
      title="DDL"
      action={
        <Button variant="ghost" size="sm" className="h-6 gap-1.5 px-2 text-xs" onClick={copy}>
          <Copy className="size-3" />
          Copy
        </Button>
      }
    >
      <CodeMirror
        value={ddl}
        theme="dark"
        editable={false}
        className="border-border overflow-hidden rounded-md border text-sm"
        extensions={[sql({ dialect })]}
        basicSetup={{ foldGutter: false, highlightActiveLine: false }}
      />
    </Section>
  );
}
