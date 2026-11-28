import { useReducer } from "react";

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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import type { ConnectionConfig } from "@/types/ipc";

import {
  connectionFormReducer,
  ENGINE_OPTIONS,
  initialFormState,
  isEngine,
  toConnectionInput,
  validateForm,
} from "./connectionForm";
import { Field } from "./Field";
import { FileSection } from "./FileSection";
import { SecuritySection } from "./SecuritySection";
import { ServerFields } from "./ServerFields";
import { useSaveConnection, useTestConnection } from "./useConnectionMutations";

interface ConnectionDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  connection: ConnectionConfig | null;
}

function ConnectionForm({
  connection,
  onClose,
}: {
  connection: ConnectionConfig | null;
  onClose: () => void;
}) {
  const [form, dispatch] = useReducer(connectionFormReducer, connection, initialFormState);
  const save = useSaveConnection(onClose);
  const test = useTestConnection();
  const editing = connection !== null;
  const error = validateForm(form);
  const busy = save.isPending || test.isPending;

  return (
    <form
      className="grid gap-3"
      onSubmit={(event) => {
        event.preventDefault();
        if (error === null) save.mutate(toConnectionInput(form, connection));
      }}
    >
      <Field label="Name" id="conn-name">
        <Input
          id="conn-name"
          value={form.name}
          onChange={(e) => {
            dispatch({ type: "set", field: "name", value: e.target.value });
          }}
        />
      </Field>
      <Field label="Engine" id="conn-engine">
        <Select
          value={form.engine}
          onValueChange={(value) => {
            if (isEngine(value)) dispatch({ type: "setEngine", engine: value });
          }}
        >
          <SelectTrigger id="conn-engine" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {ENGINE_OPTIONS.map((option) => (
              <SelectItem key={option.value} value={option.value}>
                {option.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      {form.engine === "sqlite" ? (
        <FileSection form={form} dispatch={dispatch} />
      ) : (
        <ServerFields form={form} dispatch={dispatch} editing={editing} />
      )}
      <SecuritySection form={form} dispatch={dispatch} />
      <div className="text-destructive h-4 text-xs">{error}</div>
      <DialogFooter>
        <Button
          type="button"
          variant="outline"
          disabled={busy || error !== null}
          onClick={() => {
            test.mutate(toConnectionInput(form, connection));
          }}
        >
          Test
        </Button>
        <Button type="button" variant="ghost" onClick={onClose}>
          Cancel
        </Button>
        <Button type="submit" disabled={busy || error !== null}>
          Save
        </Button>
      </DialogFooter>
    </form>
  );
}

export function ConnectionDialog({ open, onOpenChange, connection }: ConnectionDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{connection ? "Edit connection" : "New connection"}</DialogTitle>
          <DialogDescription>Configure access to a database server.</DialogDescription>
        </DialogHeader>
        <ConnectionForm
          connection={connection}
          onClose={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}
