import type { Dispatch } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

import {
  SSH_NEEDS_FIELDS,
  isSshAuth,
  SSH_AUTH_OPTIONS,
  type ConnectionFormAction,
  type ConnectionFormState,
  type FormTextField,
} from "./connectionForm";
import { Field } from "./Field";
import { FilePicker } from "./FilePicker";
import { KnownHostsList } from "./KnownHostsList";

interface SshSectionProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
  editing: boolean;
}

interface TextFieldProps extends SshSectionProps {
  id: string;
  label: string;
  field: FormTextField;
  type?: string;
  placeholder?: string;
}

function TextField({ id, label, field, form, dispatch, type, placeholder }: TextFieldProps) {
  return (
    <Field label={label} id={id}>
      <Input
        id={id}
        type={type}
        placeholder={placeholder}
        autoComplete="off"
        value={form[field]}
        onChange={(event) => {
          dispatch({ type: "set", field, value: event.target.value });
        }}
      />
    </Field>
  );
}

function secretLabel(auth: ConnectionFormState["sshAuth"]): string {
  return auth === "key" ? "Key passphrase" : "SSH password";
}

export function SshSection({ form, dispatch, editing }: SshSectionProps) {
  const shared = { form, dispatch, editing };
  return (
    <div className="grid gap-3">
      <div className="flex items-center gap-2">
        <Checkbox
          id="conn-ssh-enabled"
          checked={form.sshEnabled}
          onCheckedChange={(checked) => {
            dispatch({ type: "setSshEnabled", value: checked === true });
          }}
        />
        <Label htmlFor="conn-ssh-enabled" className="text-xs">
          Connect through an SSH tunnel
        </Label>
      </div>
      {form.sshEnabled && form.engine === "mongo" && form.mongoMode === "string" && (
        <p className="text-destructive text-xs">{SSH_NEEDS_FIELDS}</p>
      )}
      {form.sshEnabled && (
        <>
          <div className="grid grid-cols-[1fr_6rem] gap-2">
            <TextField {...shared} id="conn-ssh-host" label="SSH host" field="sshHost" />
            <TextField {...shared} id="conn-ssh-port" label="Port" field="sshPort" />
          </div>
          <TextField {...shared} id="conn-ssh-user" label="SSH username" field="sshUsername" />
          <Field label="Authentication" id="conn-ssh-auth">
            <Select
              value={form.sshAuth}
              onValueChange={(value) => {
                if (isSshAuth(value)) dispatch({ type: "setSshAuth", auth: value });
              }}
            >
              <SelectTrigger id="conn-ssh-auth" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {SSH_AUTH_OPTIONS.map((option) => (
                  <SelectItem key={option.value} value={option.value}>
                    {option.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>
          {form.sshAuth === "key" && (
            <FilePicker
              id="conn-ssh-key"
              label="Private key file"
              value={form.sshKeyPath}
              onChange={(value) => {
                dispatch({ type: "set", field: "sshKeyPath", value });
              }}
            />
          )}
          {form.sshAuth !== "agent" && (
            <TextField
              {...shared}
              id="conn-ssh-secret"
              label={secretLabel(form.sshAuth)}
              field="sshSecret"
              type="password"
              placeholder={editing ? "Leave empty to keep the stored secret" : undefined}
            />
          )}
        </>
      )}
      <KnownHostsList />
    </div>
  );
}
