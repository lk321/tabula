import { Copy, Lock, Plus, Trash2, Undo2 } from "lucide-react";
import { useState, type ReactNode } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipProvider, TooltipTrigger } from "@/components/ui/tooltip";
import { Kbd } from "@/components/Kbd";

import type { ChangeSet } from "@/types/ipc";

import { ApplyDialog } from "./ApplyDialog";
import { changesLabel, summarize } from "./pending";
import type { Editing } from "./useEditing";

interface TipButtonProps {
  label: string;
  keys?: readonly string[];
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}

function TipButton({ label, keys, disabled, onClick, children }: TipButtonProps) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="sm"
          className="h-7 gap-1.5"
          disabled={disabled}
          onClick={onClick}
        >
          {children}
        </Button>
      </TooltipTrigger>
      <TooltipContent className="flex items-center gap-2">
        {label}
        {keys && <Kbd keys={keys} />}
      </TooltipContent>
    </Tooltip>
  );
}

export function ReadOnlyBadge({ reason }: { reason: string }) {
  return (
    <TooltipProvider delayDuration={400}>
      <Tooltip>
        <TooltipTrigger asChild>
          <Badge variant="outline" className="text-muted-foreground shrink-0 gap-1 font-normal">
            <Lock className="size-3" />
            Read-only
          </Badge>
        </TooltipTrigger>
        <TooltipContent>{reason}</TooltipContent>
      </Tooltip>
    </TooltipProvider>
  );
}

interface EditToolbarProps {
  editing: Editing;
  connectionId: string;
  production: boolean;
  onSettled?: () => void;
  onApplied?: () => void;
}

export function EditToolbar({
  editing,
  connectionId,
  production,
  onSettled,
  onApplied,
}: EditToolbarProps) {
  const [reviewing, setReviewing] = useState<ChangeSet | null>(null);
  const { editability, isMongo } = editing;
  if (editability.status === "readonly") return <ReadOnlyBadge reason={editability.reason} />;
  if (editability.status === "pending") return null;
  return (
    <TooltipProvider delayDuration={400}>
      <div className="flex shrink-0 items-center gap-0.5">
        <TipButton
          label={isMongo ? "Insert a new document" : "Add a row"}
          keys={["Alt", "N"]}
          disabled={!editing.canAdd}
          onClick={isMongo ? editing.addDocument : editing.addRow}
        >
          <Plus className="size-3.5" />
          {isMongo ? "Document" : "Row"}
        </TipButton>
        {!isMongo && (
          <>
            <TipButton
              label="Duplicate selected rows"
              disabled={!editing.hasSelection}
              onClick={editing.duplicateSelected}
            >
              <Copy className="size-3.5" />
              Duplicate
            </TipButton>
            <TipButton
              label="Delete selected rows"
              keys={["Del"]}
              disabled={!editing.hasSelection}
              onClick={editing.deleteSelected}
            >
              <Trash2 className="size-3.5" />
              Delete
            </TipButton>
          </>
        )}
        {editing.count > 0 && (
          <div className="border-border ml-1 flex shrink-0 items-center gap-1.5 border-l pl-2">
            <span className="font-medium whitespace-nowrap text-amber-500 tabular-nums">
              {changesLabel(editing.count)}
            </span>
            <Button variant="ghost" size="sm" className="h-7 gap-1" onClick={editing.discard}>
              <Undo2 className="size-3.5" />
              Discard
            </Button>
            <Button
              size="sm"
              className="h-7"
              onClick={() => {
                setReviewing(editing.buildChangeSet());
              }}
            >
              Apply…
            </Button>
          </div>
        )}
      </div>
      <ApplyDialog
        connectionId={connectionId}
        changeSet={reviewing}
        summary={summarize(editing.state)}
        production={production}
        mongo={isMongo}
        onClose={() => {
          setReviewing(null);
        }}
        onApplied={() => {
          editing.discard();
          setReviewing(null);
          onApplied?.();
        }}
        onSettled={() => {
          onSettled?.();
        }}
      />
    </TooltipProvider>
  );
}
