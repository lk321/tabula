import type { Dispatch } from "react";

import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

import { ColorPicker } from "./ColorPicker";
import {
  ENGINE_OPTIONS,
  isEngine,
  type ConnectionFormAction,
  type ConnectionFormState,
} from "./connectionForm";
import { Field } from "./Field";
import { FileSection } from "./FileSection";
import { MongoFields } from "./MongoFields";
import { SecuritySection } from "./SecuritySection";
import { ServerFields } from "./ServerFields";

interface GeneralTabProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
  editing: boolean;
}

export function GeneralTab({ form, dispatch, editing }: GeneralTabProps) {
  return (
    <div className="grid gap-3">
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
      {form.engine === "sqlite" && <FileSection form={form} dispatch={dispatch} />}
      {form.engine === "mongo" && <MongoFields form={form} dispatch={dispatch} editing={editing} />}
      {form.engine !== "sqlite" && form.engine !== "mongo" && (
        <ServerFields form={form} dispatch={dispatch} editing={editing} />
      )}
      <div className="grid gap-1">
        <span className="text-xs font-medium">Colour</span>
        <ColorPicker
          value={form.color}
          onChange={(color) => {
            dispatch({ type: "setColor", color });
          }}
        />
      </div>
      <SecuritySection form={form} dispatch={dispatch} />
    </div>
  );
}
