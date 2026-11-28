import { describe, expect, it } from "vitest";

import type { ConnectionConfig } from "@/types/ipc";

import {
  connectionFormReducer,
  initialFormState,
  toConnectionInput,
  validateForm,
} from "./connectionForm";

const base = { ...initialFormState(null), name: "db", username: "app", host: "db.internal" };

const tunnelled: ConnectionConfig = {
  id: "c1",
  name: "tunnelled",
  engine: "postgres",
  host: "db.internal",
  port: 5432,
  username: "app",
  database: null,
  sslMode: "required",
  trustServerCertificate: false,
  production: false,
  color: "teal",
  ssh: { host: "bastion", port: 2200, username: "ops", auth: "key", keyPath: "/k" },
  ssl: { caPath: "/ca.pem", certPath: "/c.pem", keyPath: "/k.pem" },
};

describe("ssh form", () => {
  it("ignores ssh fields while the tunnel is disabled", () => {
    const form = { ...base, sshHost: "", sshUsername: "" };
    expect(validateForm(form)).toBeNull();
    const input = toConnectionInput(form, null);
    expect(input.ssh).toBeNull();
    expect(input.sshSecret).toBeNull();
  });

  it("validates host, username, port and key file when enabled", () => {
    const enabled = connectionFormReducer(base, { type: "setSshEnabled", value: true });
    expect(validateForm(enabled)).toBe("SSH host is required");
    const withHost = { ...enabled, sshHost: "bastion" };
    expect(validateForm(withHost)).toBe("SSH username is required");
    const withUser = { ...withHost, sshUsername: "ops" };
    expect(validateForm(withUser)).toBeNull();
    expect(validateForm({ ...withUser, sshPort: "0" })).toBe("SSH port must be 1-65535");
    const key = connectionFormReducer(withUser, { type: "setSshAuth", auth: "key" });
    expect(validateForm(key)).toBe("SSH private key file is required");
    expect(validateForm({ ...key, sshKeyPath: "/k" })).toBeNull();
  });

  it("builds the ssh payload and keeps the secret out of agent auth", () => {
    const form = {
      ...base,
      sshEnabled: true,
      sshHost: " bastion ",
      sshUsername: "ops",
      sshPort: "2200",
      sshAuth: "key" as const,
      sshKeyPath: " /k ",
      sshSecret: "phrase",
    };
    const input = toConnectionInput(form, null);
    expect(input.ssh).toEqual({
      host: "bastion",
      port: 2200,
      username: "ops",
      auth: "key",
      keyPath: "/k",
    });
    expect(input.sshSecret).toBe("phrase");
    const agent = toConnectionInput({ ...form, sshAuth: "agent" }, null);
    expect(agent.ssh?.keyPath).toBeNull();
    expect(agent.sshSecret).toBeNull();
  });

  it("keeps the stored secret when editing with an empty field", () => {
    const form = initialFormState({
      ...tunnelled,
      ssh: { host: "bastion", port: 22, username: "ops", auth: "password", keyPath: null },
    });
    expect(toConnectionInput(form, tunnelled).sshSecret).toBeNull();
    expect(toConnectionInput({ ...form, sshSecret: "new" }, tunnelled).sshSecret).toBe("new");
  });

  it("clears the secret when auth changes", () => {
    const form = { ...base, sshEnabled: true, sshSecret: "old" };
    expect(connectionFormReducer(form, { type: "setSshAuth", auth: "key" }).sshSecret).toBe("");
  });
});

describe("ssl and colour form", () => {
  it("loads ssh, ssl and colour from an existing connection", () => {
    const form = initialFormState(tunnelled);
    expect(form).toMatchObject({
      sshEnabled: true,
      sshHost: "bastion",
      sshPort: "2200",
      sshAuth: "key",
      sshKeyPath: "/k",
      caPath: "/ca.pem",
      certPath: "/c.pem",
      keyPath: "/k.pem",
      color: "teal",
    });
  });

  it("requires the client certificate and key together", () => {
    expect(validateForm({ ...base, certPath: "/c.pem" })).toBe(
      "Client certificate and key must be set together",
    );
    expect(validateForm({ ...base, certPath: "/c.pem", keyPath: "/k.pem" })).toBeNull();
    expect(validateForm({ ...base, caPath: "/ca.pem" })).toBeNull();
  });

  it("omits ssl when no file is chosen", () => {
    expect(toConnectionInput(base, null).ssl).toBeNull();
    expect(toConnectionInput({ ...base, caPath: " /ca.pem " }, null).ssl).toEqual({
      caPath: "/ca.pem",
      certPath: null,
      keyPath: null,
    });
  });

  it("round-trips colour, including clearing it", () => {
    const blue = connectionFormReducer(base, { type: "setColor", color: "blue" });
    expect(toConnectionInput(blue, null).color).toBe("blue");
    const none = connectionFormReducer(blue, { type: "setColor", color: null });
    expect(toConnectionInput(none, null).color).toBeNull();
  });

  it("keeps the colour but drops ssh and ssl for sqlite", () => {
    const form = {
      ...base,
      engine: "sqlite" as const,
      filePath: "/tmp/a.db",
      color: "pink" as const,
      sshEnabled: true,
      caPath: "/ca.pem",
    };
    const input = toConnectionInput(form, null);
    expect(input.color).toBe("pink");
    expect(input.ssh).toBeNull();
    expect(input.ssl).toBeNull();
  });
});
