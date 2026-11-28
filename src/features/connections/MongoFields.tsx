import type { Dispatch } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";

import { isMongoMode, type ConnectionFormAction, type ConnectionFormState } from "./connectionForm";
import { Field } from "./Field";
import { ServerFields } from "./ServerFields";

interface MongoFieldsProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
  editing: boolean;
}

function PasswordField({ form, dispatch, editing }: MongoFieldsProps) {
  return (
    <Field label="Password (if not in the string)" id="conn-password">
      <Input
        id="conn-password"
        type="password"
        autoComplete="new-password"
        placeholder={editing ? "Leave empty to keep current" : ""}
        value={form.password}
        onChange={(e) => {
          dispatch({ type: "set", field: "password", value: e.target.value });
        }}
      />
    </Field>
  );
}

function TextInput({
  form,
  dispatch,
  field,
  label,
  placeholder,
}: Pick<MongoFieldsProps, "form" | "dispatch"> & {
  field: "connectionString" | "authSource" | "replicaSet" | "database";
  label: string;
  placeholder?: string;
}) {
  const id = `conn-${field}`;
  return (
    <Field label={label} id={id}>
      <Input
        id={id}
        placeholder={placeholder}
        value={form[field]}
        onChange={(e) => {
          dispatch({ type: "set", field, value: e.target.value });
        }}
      />
    </Field>
  );
}

export function MongoFields({ form, dispatch, editing }: MongoFieldsProps) {
  return (
    <>
      <Tabs
        value={form.mongoMode}
        onValueChange={(value) => {
          if (isMongoMode(value)) dispatch({ type: "setMongoMode", mode: value });
        }}
      >
        <TabsList className="w-full">
          <TabsTrigger value="string">Connection string</TabsTrigger>
          <TabsTrigger value="fields">Fields</TabsTrigger>
        </TabsList>
      </Tabs>
      {form.mongoMode === "string" ? (
        <>
          <TextInput
            form={form}
            dispatch={dispatch}
            field="connectionString"
            label="Connection string"
            placeholder="mongodb://user@host:27017/?replicaSet=rs0"
          />
          <PasswordField form={form} dispatch={dispatch} editing={editing} />
          <TextInput
            form={form}
            dispatch={dispatch}
            field="database"
            label="Default database (optional)"
          />
        </>
      ) : (
        <>
          <ServerFields form={form} dispatch={dispatch} editing={editing} />
          <div className="grid grid-cols-2 gap-3">
            <TextInput form={form} dispatch={dispatch} field="authSource" label="Auth source" />
            <TextInput form={form} dispatch={dispatch} field="replicaSet" label="Replica set" />
          </div>
          <div className="flex items-center gap-2">
            <Checkbox
              id="conn-direct"
              checked={form.directConnection}
              onCheckedChange={(checked) => {
                dispatch({ type: "setDirectConnection", value: checked === true });
              }}
            />
            <Label htmlFor="conn-direct" className="text-xs">
              Direct connection
            </Label>
          </div>
        </>
      )}
    </>
  );
}
