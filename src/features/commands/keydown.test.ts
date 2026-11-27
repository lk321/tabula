import { describe, expect, it } from "vitest";

import { findKeydownCommand, keydownOwns } from "@/features/commands/keydown";
import { findStaticCommand, staticCommands, type Command } from "@/features/commands/registry";
import type { KeyEventLike } from "@/features/commands/shortcut";

function command(id: string): Command {
  const found = findStaticCommand(id);
  if (!found) throw new Error(`missing command ${id}`);
  return found;
}

function event(key: string, mods: Partial<KeyEventLike> = {}): KeyEventLike {
  return { key, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, ...mods };
}

const macWithMenu = { isMac: true, menuInstalled: true };
const macMenuFailed = { isMac: true, menuInstalled: false };
const other = { isMac: false, menuInstalled: false };

describe("keydownOwns", () => {
  it("skips menu-owned shortcuts on mac with the menu installed", () => {
    expect(keydownOwns(command("file.newQuery"), macWithMenu)).toBe(false);
    expect(keydownOwns(command("file.closeTab"), macWithMenu)).toBe(false);
  });

  it("handles menu shortcuts on mac when the menu failed", () => {
    expect(keydownOwns(command("file.newQuery"), macMenuFailed)).toBe(true);
    expect(keydownOwns(command("file.closeTab"), macMenuFailed)).toBe(true);
  });

  it("handles every shortcut on non-mac", () => {
    for (const candidate of staticCommands) {
      const expected = candidate.shortcut !== undefined && candidate.editorScoped !== true;
      expect(keydownOwns(candidate, other)).toBe(expected);
    }
  });

  it("always handles mod+1..9 by keydown", () => {
    for (let n = 1; n <= 9; n++) {
      const goTo = command(`window.goToTab${String(n)}`);
      expect(keydownOwns(goTo, macWithMenu)).toBe(true);
      expect(keydownOwns(goTo, macMenuFailed)).toBe(true);
      expect(keydownOwns(goTo, other)).toBe(true);
    }
  });

  it("never owns editor-scoped shortcuts", () => {
    expect(keydownOwns(command("query.run"), other)).toBe(false);
    expect(keydownOwns(command("query.stop"), macMenuFailed)).toBe(false);
  });

  it("never handles mod+Q", () => {
    const quit: Command = {
      id: "app.quit",
      title: "Quit",
      group: "App",
      shortcut: { key: "q", mod: true },
      enabled: () => true,
      run: () => undefined,
    };
    expect(keydownOwns(quit, macMenuFailed)).toBe(false);
    expect(keydownOwns(quit, other)).toBe(false);
    expect(
      findKeydownCommand([quit], event("q", { metaKey: true }), macMenuFailed),
    ).toBeUndefined();
  });
});

describe("findKeydownCommand", () => {
  it("finds commands by shortcut and skips menu-owned ones", () => {
    const press = event("t", { metaKey: true });
    expect(findKeydownCommand(staticCommands, press, macMenuFailed)?.id).toBe("file.newQuery");
    expect(findKeydownCommand(staticCommands, press, macWithMenu)).toBeUndefined();
  });

  it("opens search with mod+K even when the menu owns mod+P", () => {
    const press = event("k", { metaKey: true });
    expect(findKeydownCommand(staticCommands, press, macWithMenu)?.id).toBe("view.search");
  });

  it("resolves mod+9 to Go to Tab 9", () => {
    const press = event("9", { metaKey: true });
    expect(findKeydownCommand(staticCommands, press, macWithMenu)?.id).toBe("window.goToTab9");
  });

  it("distinguishes ctrl+Tab from ctrl+shift+Tab", () => {
    expect(findKeydownCommand(staticCommands, event("Tab", { ctrlKey: true }), other)?.id).toBe(
      "window.nextTab",
    );
    expect(
      findKeydownCommand(staticCommands, event("Tab", { ctrlKey: true, shiftKey: true }), other)
        ?.id,
    ).toBe("window.prevTab");
  });

  it("does not handle editor-scoped keys", () => {
    const press = event("Enter", { metaKey: true });
    expect(findKeydownCommand(staticCommands, press, macMenuFailed)).toBeUndefined();
  });
});
