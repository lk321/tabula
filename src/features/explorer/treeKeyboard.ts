import type { KeyboardEvent } from "react";

function levelOf(row: HTMLElement): number {
  return Number(row.dataset.level);
}

function focusRow(row: HTMLElement | undefined) {
  row?.focus();
  row?.scrollIntoView({ block: "nearest" });
}

export function firstTreeRow(container: HTMLElement | null) {
  focusRow(container?.querySelector<HTMLElement>("[data-tree-row]") ?? undefined);
}

export function handleTreeKeyDown(event: KeyboardEvent<HTMLElement>) {
  const target = event.target;
  if (!(target instanceof HTMLElement) || !target.hasAttribute("data-tree-row")) return;
  const rows = Array.from(event.currentTarget.querySelectorAll<HTMLElement>("[data-tree-row]"));
  const index = rows.indexOf(target);
  if (index === -1) return;

  switch (event.key) {
    case "ArrowDown":
      event.preventDefault();
      focusRow(rows.at(index + 1));
      break;
    case "ArrowUp":
      event.preventDefault();
      focusRow(index > 0 ? rows.at(index - 1) : undefined);
      break;
    case "Home":
      event.preventDefault();
      focusRow(rows.at(0));
      break;
    case "End":
      event.preventDefault();
      focusRow(rows.at(-1));
      break;
    case "ArrowRight": {
      event.preventDefault();
      if (target.getAttribute("aria-expanded") === "false") {
        target.click();
        break;
      }
      const next = rows.at(index + 1);
      if (next && levelOf(next) > levelOf(target)) focusRow(next);
      break;
    }
    case "ArrowLeft": {
      event.preventDefault();
      if (target.getAttribute("aria-expanded") === "true") {
        target.click();
        break;
      }
      const level = levelOf(target);
      let parent: HTMLElement | undefined;
      for (let i = index - 1; i >= 0 && parent === undefined; i -= 1) {
        const candidate = rows.at(i);
        if (candidate && levelOf(candidate) < level) parent = candidate;
      }
      focusRow(parent);
      break;
    }
    case "Enter":
      if (target.hasAttribute("data-openable")) {
        event.preventDefault();
        target.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
      }
      break;
  }
}
