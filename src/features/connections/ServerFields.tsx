import type { Dispatch } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

import { Field } from "./Field";
import type { ConnectionFormAction, ConnectionFormState } from "./connectionForm";

interface ServerFieldsProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
  editing: boolean;
}

export function ServerFields({ form, dispatch, editing }: ServerFieldsProps) {
  return (
    <>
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
    </>
  );
}
