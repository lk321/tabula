export interface Shortcut {
  key: string;
  mod?: boolean;
  ctrl?: boolean;
  shift?: boolean;
  alt?: boolean;
}

export interface KeyEventLike {
  key: string;
  metaKey: boolean;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
}

export function matchShortcut(event: KeyEventLike, shortcut: Shortcut, isMac: boolean): boolean {
  if (event.key.toLowerCase() !== shortcut.key.toLowerCase()) return false;
  const wantMeta = shortcut.mod === true && isMac;
  const wantCtrl = (shortcut.mod === true && !isMac) || shortcut.ctrl === true;
  return (
    event.metaKey === wantMeta &&
    event.ctrlKey === wantCtrl &&
    event.shiftKey === (shortcut.shift === true) &&
    event.altKey === (shortcut.alt === true)
  );
}

const MAC_KEYS: Record<string, string> = { enter: "↵", tab: "⇥", escape: "⎋" };
const OTHER_KEYS: Record<string, string> = { enter: "Enter", tab: "Tab", escape: "Esc" };

export function shortcutKeys(shortcut: Shortcut, isMac: boolean): string[] {
  const lower = shortcut.key.toLowerCase();
  const keys: string[] = [];
  if (isMac) {
    if (shortcut.ctrl === true) keys.push("⌃");
    if (shortcut.alt === true) keys.push("⌥");
    if (shortcut.mod === true) keys.push("⌘");
    if (shortcut.shift === true) keys.push("⇧");
    keys.push(MAC_KEYS[lower] ?? shortcut.key.toUpperCase());
    return keys;
  }
  if (shortcut.mod === true || shortcut.ctrl === true) keys.push("Ctrl");
  if (shortcut.alt === true) keys.push("Alt");
  if (shortcut.shift === true) keys.push("Shift");
  keys.push(OTHER_KEYS[lower] ?? shortcut.key.toUpperCase());
  return keys;
}

export function formatShortcut(shortcut: Shortcut, isMac: boolean): string {
  return shortcutKeys(shortcut, isMac).join(isMac ? "" : "+");
}

export function toAccelerator(shortcut: Shortcut): string {
  const lower = shortcut.key.toLowerCase();
  const key = lower === "enter" ? "Enter" : lower === "tab" ? "Tab" : shortcut.key.toUpperCase();
  const parts: string[] = [];
  if (shortcut.mod === true) parts.push("CmdOrCtrl");
  if (shortcut.ctrl === true) parts.push("Ctrl");
  if (shortcut.alt === true) parts.push("Alt");
  if (shortcut.shift === true) parts.push("Shift");
  parts.push(key);
  return parts.join("+");
}
