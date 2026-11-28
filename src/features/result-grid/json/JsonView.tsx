import { ChevronDown, ChevronRight, Copy, Pencil, Trash2, Undo2 } from "lucide-react";
import { createContext, useContext, useState } from "react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { DocumentEditor } from "@/features/editing/DocumentEditor";
import { DocumentLoader } from "@/features/editing/DocumentLoader";
import type { DisplayDocument } from "@/features/editing/display";
import { hasSafeDocumentId } from "@/features/editing/pending";
import { errorMessage } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import type { JsonValue, ObjectRef } from "@/types/ipc";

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

function copyText(text: string) {
  navigator.clipboard
    .writeText(text)
    .then(() => {
      toast.success("Document copied");
    })
    .catch((error: unknown) => {
      toast.error(`Copy failed: ${errorMessage(error)}`);
    });
}

export interface DocumentEditing {
  connectionId: string;
  object: ObjectRef;
  documents: DisplayDocument[];
  onReplace: (doc: DisplayDocument, text: string, original: string) => void;
  onEditNew: (id: string, text: string) => void;
  onToggleDelete: (doc: DisplayDocument) => void;
  onRemoveNew: (id: string) => void;
}

const CARD_STATUS = {
  clean: "",
  edited: "bg-amber-500/10",
  new: "bg-emerald-500/10",
  deleted: "bg-red-500/10 line-through opacity-70",
} as const;

function cardsOf(documents: JsonValue[], editing?: DocumentEditing): DisplayDocument[] {
  if (editing) return editing.documents;
  return documents.map((document, index) => ({
    id: documentKey(document, index),
    status: "clean",
    document,
    text: null,
    original: null,
  }));
}

export function JsonView({
  documents,
  editing,
  startEditingId = null,
}: {
  documents: JsonValue[];
  editing?: DocumentEditing;
  startEditingId?: string | null;
}) {
  const [toggled, setToggled] = useState<ReadonlySet<string>>(new Set());
  const [editingId, setEditingId] = useState<string | null>(startEditingId);
  const state: TreeState = {
    toggled,
    toggle: (id) => {
      setToggled((current) => toggleNode(current, id));
    },
  };
  return (
    <TreeContext value={state}>
      <div className="h-full overflow-auto p-2 font-mono text-xs" data-testid="json-view">
        {cardsOf(documents, editing).map((card, index) => (
          <div
            key={card.id}
            className={cn("border-border group relative border-b py-1", CARD_STATUS[card.status])}
          >
            <div className="absolute top-1 right-1 z-10 flex gap-0.5 opacity-0 group-hover:opacity-100">
              <Button
                variant="ghost"
                size="icon"
                className="size-6"
                aria-label="Copy document"
                onClick={() => {
                  copyText(card.text ?? JSON.stringify(card.document, null, 2));
                }}
              >
                <Copy className="size-3" />
              </Button>
              {editing &&
                hasSafeDocumentId(card.document) &&
                card.status !== "deleted" &&
                card.status !== "new" && (
                  <Button
                    variant="ghost"
                    size="icon"
                    className="size-6"
                    aria-label="Edit document"
                    onClick={() => {
                      setEditingId(card.id);
                    }}
                  >
                    <Pencil className="size-3" />
                  </Button>
                )}
              {editing && hasSafeDocumentId(card.document) && card.status !== "new" && (
                <Button
                  variant="ghost"
                  size="icon"
                  className="size-6"
                  aria-label={card.status === "deleted" ? "Restore document" : "Delete document"}
                  onClick={() => {
                    editing.onToggleDelete(card);
                  }}
                >
                  {card.status === "deleted" ? (
                    <Undo2 className="size-3" />
                  ) : (
                    <Trash2 className="size-3" />
                  )}
                </Button>
              )}
            </div>
            {editing && card.status === "new" ? (
              <DocumentEditor
                initialText={card.text ?? "{}"}
                saveLabel="Save"
                cancelLabel="Remove"
                onSave={(text) => {
                  editing.onEditNew(card.id, text);
                }}
                onCancel={() => {
                  editing.onRemoveNew(card.id);
                }}
              />
            ) : editing && editingId === card.id ? (
              <DocumentLoader
                connectionId={editing.connectionId}
                object={editing.object}
                idJson={card.id}
                pendingText={card.text}
                pendingOriginal={card.original}
                onSave={(text, original) => {
                  editing.onReplace(card, text, original);
                  setEditingId(null);
                }}
                onCancel={() => {
                  setEditingId(null);
                }}
              />
            ) : card.text !== null ? (
              <pre className="px-2 whitespace-pre-wrap">{card.text}</pre>
            ) : (
              <TreeNode name={null} value={card.document} path="" depth={0} documentIndex={index} />
            )}
          </div>
        ))}
      </div>
    </TreeContext>
  );
}
