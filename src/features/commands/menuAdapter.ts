import { Menu, MenuItem, PredefinedMenuItem, Submenu } from "@tauri-apps/api/menu";

import type { MenuEntry, SubmenuSpec } from "./menu";
import { runCommand } from "./runtime";

function toItem(entry: MenuEntry): Promise<MenuItem | PredefinedMenuItem> {
  switch (entry.kind) {
    case "separator":
      return PredefinedMenuItem.new({ item: "Separator" });
    case "predefined":
      return PredefinedMenuItem.new({
        item: entry.item === "About" ? { About: null } : entry.item,
      });
    case "command":
      return MenuItem.new({
        id: entry.id,
        text: entry.text,
        accelerator: entry.accelerator ?? undefined,
        action: () => {
          runCommand(entry.id);
        },
      });
  }
}

export async function installAppMenu(spec: readonly SubmenuSpec[]): Promise<boolean> {
  try {
    const submenus = await Promise.all(
      spec.map(async (submenu) =>
        Submenu.new({ text: submenu.text, items: await Promise.all(submenu.entries.map(toItem)) }),
      ),
    );
    const menu = await Menu.new({ items: submenus });
    await menu.setAsAppMenu();
    return true;
  } catch {
    return false;
  }
}
