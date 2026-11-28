import { ChevronDown, ChevronRight, Copy } from "lucide-react";
import { createContext, useContext, useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/ipc";
import type { JsonValue } from "@/types/ipc";

import {
  documentKey,
  entriesOf,
  isContainer,
  isExpanded,
  kindOf,
  nodeId,
  scalarText,
  summarize,
  toggleNode,
} from "./jsonTree";

interface TreeState {
  toggled: ReadonlySet<string>;
  toggle: (id: string) => void;
}

const TreeContext = createContext<TreeState>({ toggled: new Set(), toggle: () => undefined });

const SCALAR_CLASS: Record<string, string> = {
  string: "text-emerald-400",
  number: "text-sky-400",
  boolean: "text-amber-400",
  null: "text-muted-foreground",
};

interface NodeProps {
  name: string | null;
  value: JsonValue;
  path: string;
  depth: number;
  documentIndex: number;
}

function TreeNode({ name, value, path, depth, documentIndex }: NodeProps) {
  const { toggled, toggle } = useContext(TreeContext);
  const label = name === null ? null : <span className="text-foreground">{`${name}: `}</span>;
  if (!isContainer(value)) {
    return (
      <div className="pl-4 whitespace-pre-wrap">
        {label}
        <span className={SCALAR_CLASS[kindOf(value)]}>{scalarText(value)}</span>
      </div>
    );
  }
  const open = isExpanded(toggled, documentIndex, depth, path);
  const Icon = open ? ChevronDown : ChevronRight;
  return (
    <div>
      <button
        type="button"
        className="hover:bg-accent/50 flex items-center gap-0.5 rounded-sm text-left"
        aria-expanded={open}
        onClick={() => {
          toggle(nodeId(documentIndex, path));
        }}
      >
        <Icon className="size-3.5 shrink-0" />
        {label}
        <span className="text-muted-foreground">{summarize(value)}</span>
      </button>
      {open && (
        <div className="border-border ml-1.5 border-l pl-1">
          {entriesOf(value, path).map((entry) => (
            <TreeNode
              key={entry.path}
              name={entry.key}
              value={entry.value}
              path={entry.path}
              depth={depth + 1}
              documentIndex={documentIndex}
            />
          ))}
        </div>
      )}
    </div>
  );
}

function copyDocument(document: JsonValue) {
  navigator.clipboard
    .writeText(JSON.stringify(document, null, 2))
    .then(() => {
      toast.success("Document copied");
    })
    .catch((error: unknown) => {
      toast.error(`Copy failed: ${errorMessage(error)}`);
    });
}

export function JsonView({ documents }: { documents: JsonValue[] }) {
  const [toggled, setToggled] = useState<ReadonlySet<string>>(new Set());
  const state: TreeState = {
    toggled,
    toggle: (id) => {
      setToggled((current) => toggleNode(current, id));
    },
  };
  return (
    <TreeContext value={state}>
      <div className="h-full overflow-auto p-2 font-mono text-xs" data-testid="json-view">
        {documents.map((document, index) => (
          <div
            key={documentKey(document, index)}
            className="border-border group relative border-b py-1"
          >
            <Button
              variant="ghost"
              size="icon"
              className="absolute top-1 right-1 size-6 opacity-0 group-hover:opacity-100"
              aria-label="Copy document"
              onClick={() => {
                copyDocument(document);
              }}
            >
              <Copy className="size-3" />
            </Button>
            <TreeNode name={null} value={document} path="" depth={0} documentIndex={index} />
          </div>
        ))}
      </div>
    </TreeContext>
  );
}
