import { describe, expect, it } from "vitest";

import { DIALECTS, dialectFor } from "@/features/sql-editor/dialects";
import { quoteStyleFor } from "@/features/export/formats";

import {
  connectionFormReducer,
  DEFAULT_PORTS,
  engineLabel,
  ENGINE_OPTIONS,
  initialFormState,
  isEngine,
  SSH_NEEDS_FIELDS,
  toConnectionInput,
  validateForm,
  type ConnectionFormState,
} from "./connectionForm";

function mongoForm(overrides: Partial<ConnectionFormState> = {}): ConnectionFormState {
  const base = connectionFormReducer(
    { ...initialFormState(null), name: "m" },
    { type: "setEngine", engine: "mongo" },
  );
  return { ...base, ...overrides };
}

describe("mongo engine records", () => {
  it("is registered with label and port", () => {
    expect(isEngine("mongo")).toBe(true);
    expect(engineLabel("mongo")).toBe("MongoDB");
    expect(DEFAULT_PORTS.mongo).toBe(27017);
    expect(ENGINE_OPTIONS.map((o) => o.value)).toContain("mongo");
    expect(mongoForm().port).toBe("27017");
  });

  it("has no SQL dialect but falls back safely", () => {
    expect(DIALECTS.mongo).toBeUndefined();
    expect(dialectFor("mongo")).toBe(dialectFor(undefined));
    expect(quoteStyleFor("mongo")).toBe("double");
  });
});

describe("mongo form validation", () => {
  it("requires a mongodb connection string in string mode", () => {
    expect(validateForm(mongoForm())).toBe("Connection string is required");
    expect(validateForm(mongoForm({ connectionString: "http://x" }))).toBe(
      "Connection string must start with mongodb:// or mongodb+srv://",
    );
    expect(validateForm(mongoForm({ connectionString: "mongodb://h:27017" }))).toBeNull();
  });

  it("requires fields mode for ssh", () => {
    const form = mongoForm({
      connectionString: "mongodb+srv://c.example.net",
      sshEnabled: true,
      sshHost: "bastion",
      sshUsername: "me",
    });
    expect(validateForm(form)).toBe(SSH_NEEDS_FIELDS);
    expect(validateForm({ ...form, sshEnabled: false })).toBeNull();
  });

  it("needs host and port but not a username in fields mode", () => {
    const fields = mongoForm({ mongoMode: "fields", host: "", username: "" });
    expect(validateForm(fields)).toBe("Host is required");
    expect(validateForm({ ...fields, host: "db", port: "0" })).toBe("Port must be 1-65535");
    expect(validateForm({ ...fields, host: "db" })).toBeNull();
  });

  it("does not require a cert/key pair because one PEM holds both", () => {
    const form = mongoForm({ connectionString: "mongodb://h", certPath: "/c.pem" });
    expect(validateForm(form)).toBeNull();
  });
});

describe("mongo connection input", () => {
  it("sends the string and no field settings in string mode", () => {
    const input = toConnectionInput(
      mongoForm({ connectionString: " mongodb://u@h/?authSource=admin ", password: "pw" }),
      null,
    );
    expect(input).toMatchObject({
      engine: "mongo",
      connectionString: "mongodb://u@h/?authSource=admin",
      authSource: null,
      replicaSet: null,
      directConnection: false,
      host: "",
      username: "",
      password: "pw",
    });
  });

  it("sends field settings and no string in fields mode", () => {
    const input = toConnectionInput(
      mongoForm({
        mongoMode: "fields",
        host: " db ",
        username: "root",
        authSource: "admin",
        replicaSet: " rs0 ",
        directConnection: true,
        database: "app",
      }),
      null,
    );
    expect(input).toMatchObject({
      engine: "mongo",
      connectionString: null,
      host: "db",
      port: 27017,
      username: "root",
      authSource: "admin",
      replicaSet: "rs0",
      directConnection: true,
      database: "app",
    });
  });

  it("uses the combined PEM for both certificate and key", () => {
    const input = toConnectionInput(
      mongoForm({ connectionString: "mongodb://h", caPath: "/ca.pem", certPath: "/both.pem" }),
      null,
    );
    expect(input.ssl).toEqual({ caPath: "/ca.pem", certPath: "/both.pem", keyPath: "/both.pem" });
  });

  it("restores string mode from a saved connection", () => {
    const saved = toConnectionInput(mongoForm({ connectionString: "mongodb://h" }), null);
    expect(initialFormState(saved).mongoMode).toBe("string");
    const fields = toConnectionInput(mongoForm({ mongoMode: "fields", host: "h" }), null);
    expect(initialFormState(fields).mongoMode).toBe("fields");
  });
});
