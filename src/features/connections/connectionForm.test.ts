import { describe, expect, it } from "vitest";

import {
  connectionFormReducer,
  engineLabel,
  initialFormState,
  isEngine,
  toConnectionInput,
  validateForm,
} from "./connectionForm";

describe("connection form engines", () => {
  it("knows the new engines and labels them", () => {
    expect(isEngine("postgres")).toBe(true);
    expect(isEngine("sqlite")).toBe(true);
    expect(isEngine("oracle")).toBe(false);
    expect(engineLabel("postgres")).toBe("PostgreSQL");
    expect(engineLabel("sqlite")).toBe("SQLite");
  });

  it("switches the default port when the engine changes", () => {
    const start = initialFormState(null);
    const postgres = connectionFormReducer(start, { type: "setEngine", engine: "postgres" });
    expect(postgres.port).toBe("5432");
    const custom = connectionFormReducer(
      { ...start, port: "4000" },
      { type: "setEngine", engine: "postgres" },
    );
    expect(custom.port).toBe("4000");
  });

  it("requires a file path for sqlite and ignores server fields", () => {
    const sqlite = connectionFormReducer(
      { ...initialFormState(null), name: "local", host: "", username: "" },
      { type: "setEngine", engine: "sqlite" },
    );
    expect(validateForm(sqlite)).toBe("Database file is required");
    const filled = { ...sqlite, filePath: " /tmp/app.db " };
    expect(validateForm(filled)).toBeNull();
    const input = toConnectionInput(filled, null);
    expect(input).toMatchObject({
      engine: "sqlite",
      filePath: "/tmp/app.db",
      host: "",
      port: 0,
      password: null,
      sslMode: "disabled",
    });
  });

  it("keeps server validation for network engines", () => {
    const form = { ...initialFormState(null), name: "pg", engine: "postgres" as const };
    expect(validateForm(form)).toBe("Username is required");
    expect(validateForm({ ...form, username: "postgres" })).toBeNull();
    expect(toConnectionInput({ ...form, username: "postgres" }, null).filePath).toBeNull();
  });
});
