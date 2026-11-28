import type { Dispatch } from "react";

import type { ConnectionFormAction, ConnectionFormState } from "./connectionForm";
import { FilePicker } from "./FilePicker";

interface SslSectionProps {
  form: ConnectionFormState;
  dispatch: Dispatch<ConnectionFormAction>;
}

export function SslSection({ form, dispatch }: SslSectionProps) {
  return (
    <div className="grid gap-3">
      <FilePicker
        id="conn-ssl-ca"
        label="CA certificate (PEM)"
        value={form.caPath}
        onChange={(value) => {
          dispatch({ type: "set", field: "caPath", value });
        }}
      />
      {form.engine === "mongo" && (
        <FilePicker
          id="conn-ssl-cert"
          label="Client certificate and key (single PEM)"
          value={form.certPath}
          onChange={(value) => {
            dispatch({ type: "set", field: "certPath", value });
          }}
        />
      )}
      {form.engine !== "mssql" && form.engine !== "mongo" && (
        <>
          <FilePicker
            id="conn-ssl-cert"
            label="Client certificate (PEM)"
            value={form.certPath}
            onChange={(value) => {
              dispatch({ type: "set", field: "certPath", value });
            }}
          />
          <FilePicker
            id="conn-ssl-key"
            label="Client key (PEM)"
            value={form.keyPath}
            onChange={(value) => {
              dispatch({ type: "set", field: "keyPath", value });
            }}
          />
        </>
      )}
      <p className="text-muted-foreground text-xs">
        Files are used when SSL mode is Preferred or Required.
        {form.engine === "mssql" && " SQL Server supports a CA certificate only."}
        {form.engine === "mongo" &&
          " MongoDB needs the client certificate and key in one PEM file."}
      </p>
    </div>
  );
}
