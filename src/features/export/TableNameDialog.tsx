import { useState } from "react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";

interface TableNameDialogProps {
  defaultName: string;
  onConfirm: (name: string) => void;
  onCancel: () => void;
}

export function TableNameDialog({ defaultName, onConfirm, onCancel }: TableNameDialogProps) {
  const [name, setName] = useState(defaultName);
  const trimmed = name.trim();

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onCancel();
      }}
    >
      <DialogContent className="sm:max-w-sm">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (trimmed) onConfirm(trimmed);
          }}
          className="grid gap-4"
        >
          <DialogHeader>
            <DialogTitle>SQL INSERT export</DialogTitle>
            <DialogDescription>
              Table name for the INSERT statements. Use schema.table for a qualified name.
            </DialogDescription>
          </DialogHeader>
          <Input
            autoFocus
            aria-label="Table name"
            value={name}
            onChange={(event) => {
              setName(event.target.value);
            }}
          />
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onCancel}>
              Cancel
            </Button>
            <Button type="submit" disabled={!trimmed}>
              Export
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
