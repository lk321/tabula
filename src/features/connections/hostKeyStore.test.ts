import { afterEach, describe, expect, it, vi } from "vitest";

import { hostKeyIssue } from "@/lib/ipc";

import { dismissHostKeyPrompt, promptHostKey } from "./hostKeyStore";

describe("hostKeyIssue", () => {
  it("reads the structured payload of unknown and changed keys", () => {
    const unknown = {
      kind: "hostKeyUnknown",
      message: "unknown SSH host key for h:22",
      host: "h",
      port: 22,
      fingerprint: "SHA256:abc",
    };
    expect(hostKeyIssue(unknown)).toEqual({
      kind: "hostKeyUnknown",
      host: "h",
      port: 22,
      fingerprint: "SHA256:abc",
    });
    expect(hostKeyIssue({ ...unknown, kind: "hostKeyChanged" })?.kind).toBe("hostKeyChanged");
  });

  it("ignores other errors and incomplete payloads", () => {
    expect(hostKeyIssue({ kind: "connection", message: "boom" })).toBeNull();
    expect(hostKeyIssue({ kind: "hostKeyUnknown", message: "x" })).toBeNull();
    expect(hostKeyIssue(new Error("x"))).toBeNull();
    expect(hostKeyIssue(null)).toBeNull();
  });
});

describe("host key prompt store", () => {
  afterEach(() => {
    dismissHostKeyPrompt();
  });

  it("keeps the first request while one is open", () => {
    const first = { kind: "hostKeyUnknown", host: "a", port: 22, fingerprint: "f1" } as const;
    const second = { kind: "hostKeyUnknown", host: "b", port: 22, fingerprint: "f2" } as const;
    const onTrusted = vi.fn();
    promptHostKey({ issue: first, onTrusted });
    promptHostKey({ issue: second });
    dismissHostKeyPrompt();
    expect(onTrusted).not.toHaveBeenCalled();
  });
});
