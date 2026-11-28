import { describe, expect, it } from "vitest";

import { menuSpec, type MenuEntry } from "@/features/commands/menu";
import { staticCommands } from "@/features/commands/registry";

function commandIds(entries: MenuEntry[]): string[] {
  return entries.flatMap((entry) => (entry.kind === "command" ? [entry.id] : []));
}

function predefinedItems(entries: MenuEntry[]): string[] {
  return entries.flatMap((entry) => (entry.kind === "predefined" ? [entry.item] : []));
}

describe("menuSpec", () => {
  const spec = menuSpec(staticCommands);
  const byId = (id: string) => {
    const submenu = spec.find((candidate) => candidate.id === id);
    if (!submenu) throw new Error(`missing submenu ${id}`);
    return submenu;
  };

  it("lists the submenus in order", () => {
    expect(spec.map((submenu) => submenu.text)).toEqual([
      "Tabula",
      "File",
      "Edit",
      "View",
      "Query",
      "Window",
    ]);
  });

  it("uses predefined items for the app, edit and window menus", () => {
    expect(predefinedItems(byId("app").entries)).toEqual([
      "About",
      "Hide",
      "HideOthers",
      "ShowAll",
      "Quit",
    ]);
    expect(predefinedItems(byId("edit").entries)).toEqual([
      "Undo",
      "Redo",
      "Cut",
      "Copy",
      "Paste",
      "SelectAll",
    ]);
    expect(predefinedItems(byId("window").entries)).toEqual(["Minimize", "Fullscreen"]);
  });

  it("places check for updates in the app menu after about", () => {
    const entries = byId("app").entries;
    expect(entries[0]).toEqual({ kind: "predefined", item: "About" });
    expect(entries[1]).toEqual({
      kind: "command",
      id: "app.checkForUpdates",
      text: "Check for Updates…",
      accelerator: null,
    });
  });

  it("places commands in order with accelerators", () => {
    expect(commandIds(byId("file").entries)).toEqual([
      "file.newQuery",
      "file.newConnection",
      "file.saveQuery",
      "file.saveQueryAs",
      "file.closeTab",
    ]);
    const saveAs = byId("file").entries.find(
      (entry) => entry.kind === "command" && entry.id === "file.saveQueryAs",
    );
    expect(saveAs).toEqual({
      kind: "command",
      id: "file.saveQueryAs",
      text: "Save Query As…",
      accelerator: "CmdOrCtrl+Shift+S",
    });
    const newQuery = byId("file").entries.find(
      (entry) => entry.kind === "command" && entry.id === "file.newQuery",
    );
    expect(newQuery).toEqual({
      kind: "command",
      id: "file.newQuery",
      text: "New Query",
      accelerator: "CmdOrCtrl+T",
    });
  });

  it("shows only one search entry and no close window item", () => {
    const all = spec.flatMap((submenu) => submenu.entries);
    expect(commandIds(all).filter((id) => id === "view.search")).toHaveLength(1);
    expect(predefinedItems(all)).not.toContain("CloseWindow");
  });

  it("gives editor-scoped query commands no accelerator", () => {
    const run = byId("query").entries.find(
      (entry) => entry.kind === "command" && entry.id === "query.run",
    );
    expect(run).toMatchObject({ accelerator: null });
  });

  it("keeps go-to-tab commands out of the menu and adds next and previous tab", () => {
    const all = spec.flatMap((submenu) => commandIds(submenu.entries));
    expect(all.some((id) => id.startsWith("window.goToTab"))).toBe(false);
    expect(commandIds(byId("window").entries)).toEqual(["window.nextTab", "window.prevTab"]);
  });
});
