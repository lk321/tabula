import { describe, expect, it } from "vitest";

import { detectMac } from "@/features/commands/platform";
import {
  formatShortcut,
  matchShortcut,
  toAccelerator,
  type KeyEventLike,
} from "@/features/commands/shortcut";

function event(key: string, mods: Partial<KeyEventLike> = {}): KeyEventLike {
  return { key, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...mods };
}

describe("matchShortcut", () => {
  it("maps mod to meta on mac and ctrl elsewhere", () => {
    const shortcut = { key: "t", mod: true };
    expect(matchShortcut(event("t", { metaKey: true }), shortcut, true)).toBe(true);
    expect(matchShortcut(event("t", { ctrlKey: true }), shortcut, true)).toBe(false);
    expect(matchShortcut(event("t", { ctrlKey: true }), shortcut, false)).toBe(true);
    expect(matchShortcut(event("t", { metaKey: true }), shortcut, false)).toBe(false);
  });

  it("ignores key case and requires exact modifiers", () => {
    const shortcut = { key: "p", mod: true, shift: true };
    expect(matchShortcut(event("P", { metaKey: true, shiftKey: true }), shortcut, true)).toBe(true);
    expect(matchShortcut(event("p", { metaKey: true }), shortcut, true)).toBe(false);
    expect(
      matchShortcut(event("p", { metaKey: true, shiftKey: true, altKey: true }), shortcut, true),
    ).toBe(false);
  });

  it("matches a literal ctrl shortcut on mac", () => {
    const shortcut = { key: "Tab", ctrl: true };
    expect(matchShortcut(event("Tab", { ctrlKey: true }), shortcut, true)).toBe(true);
    expect(matchShortcut(event("Tab", { metaKey: true }), shortcut, true)).toBe(false);
  });
});

describe("formatShortcut", () => {
  it("uses symbols on mac", () => {
    expect(formatShortcut({ key: "p", mod: true, shift: true }, true)).toBe("⌘⇧P");
    expect(formatShortcut({ key: "Enter", mod: true }, true)).toBe("⌘↵");
    expect(formatShortcut({ key: "Tab", ctrl: true, shift: true }, true)).toBe("⌃⇧⇥");
    expect(formatShortcut({ key: ".", mod: true }, true)).toBe("⌘.");
  });

  it("uses words elsewhere", () => {
    expect(formatShortcut({ key: "p", mod: true, shift: true }, false)).toBe("Ctrl+Shift+P");
    expect(formatShortcut({ key: "Enter", mod: true }, false)).toBe("Ctrl+Enter");
    expect(formatShortcut({ key: "Tab", ctrl: true }, false)).toBe("Ctrl+Tab");
  });
});

describe("toAccelerator", () => {
  it("builds a tauri accelerator", () => {
    expect(toAccelerator({ key: "p", mod: true, shift: true })).toBe("CmdOrCtrl+Shift+P");
    expect(toAccelerator({ key: "Tab", ctrl: true })).toBe("Ctrl+Tab");
  });
});

describe("detectMac", () => {
  it("detects macOS from platform or user agent", () => {
    expect(detectMac({ platform: "MacIntel", userAgent: "" })).toBe(true);
    expect(detectMac({ platform: "", userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X)" })).toBe(
      true,
    );
    expect(detectMac({ platform: "Win32", userAgent: "Windows NT" })).toBe(false);
    expect(detectMac({ platform: "Linux x86_64", userAgent: "X11; Linux" })).toBe(false);
  });
});
