import { useReducer, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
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
  isSslMode,
  SSL_OPTIONS,
  toConnectionInput,
  validateForm,
} from "./connectionForm";
import { useSaveConnection, useTestConnection } from "./useConnectionMutations";

interface ConnectionDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  connection: ConnectionConfig | null;
}

function Field({ label, id, children }: { label: string; id: string; children: ReactNode }) {
  return (
    <div className="grid gap-1">
      <Label htmlFor={id} className="text-xs">
        {label}
      </Label>
      {children}
    </div>
  );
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
      <div className="grid grid-cols-[1fr_6rem] gap-3">
        <Field label="Host" id="conn-host">
          <Input
            id="conn-host"
            value={form.host}
            onChange={(e) => {
              dispatch({ type: "set", field: "host", value: e.target.value });
            }}
          />
        </Field>
        <Field label="Port" id="conn-port">
          <Input
            id="conn-port"
            inputMode="numeric"
            value={form.port}
            onChange={(e) => {
              dispatch({ type: "set", field: "port", value: e.target.value });
            }}
          />
        </Field>
      </div>
      <div className="grid grid-cols-2 gap-3">
        <Field label="Username" id="conn-username">
          <Input
            id="conn-username"
            autoComplete="off"
            value={form.username}
            onChange={(e) => {
              dispatch({ type: "set", field: "username", value: e.target.value });
            }}
          />
        </Field>
        <Field label="Password" id="conn-password">
          <Input
            id="conn-password"
            type="password"
            autoComplete="new-password"
            disabled={form.clearPassword}
            placeholder={editing ? "Leave empty to keep current" : ""}
            value={form.password}
            onChange={(e) => {
              dispatch({ type: "set", field: "password", value: e.target.value });
            }}
          />
        </Field>
      </div>
      {editing && (
        <div className="flex items-center gap-2">
          <Checkbox
            id="conn-clear-password"
            checked={form.clearPassword}
            onCheckedChange={(checked) => {
              dispatch({ type: "setClearPassword", value: checked === true });
            }}
          />
          <Label htmlFor="conn-clear-password" className="text-xs">
            Clear saved password
          </Label>
        </div>
      )}
      <Field label="Database (optional)" id="conn-database">
        <Input
          id="conn-database"
          value={form.database}
          onChange={(e) => {
            dispatch({ type: "set", field: "database", value: e.target.value });
          }}
        />
      </Field>
      <Field label="SSL mode" id="conn-ssl">
        <Select
          value={form.sslMode}
          onValueChange={(value) => {
            if (isSslMode(value)) dispatch({ type: "setSslMode", sslMode: value });
          }}
        >
          <SelectTrigger id="conn-ssl" className="w-full">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {SSL_OPTIONS.map((option) => (
              <SelectItem key={option.value} value={option.value}>
                {option.label}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </Field>
      <div className="flex items-center gap-2">
        <Checkbox
          id="conn-trust"
          checked={form.trustServerCertificate}
          onCheckedChange={(checked) => {
            dispatch({ type: "setTrustCertificate", value: checked === true });
          }}
        />
        <Label htmlFor="conn-trust" className="text-xs">
          Trust server certificate
        </Label>
      </div>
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
