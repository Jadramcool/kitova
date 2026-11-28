import type { ContextMenuItem } from "../types/contextMenu";

export function isMenuSeparator(item: ContextMenuItem) {
  return item.kind === "separator" || item.separator === true;
}

export function isMenuActionable(item: ContextMenuItem) {
  return !isMenuSeparator(item) && !item.disabled && Boolean(item.label);
}

export function nextMenuIndex(items: readonly ContextMenuItem[], current: number, step: 1 | -1) {
  if (!items.some(isMenuActionable)) return -1;
  let index = current;
  for (let attempt = 0; attempt < items.length; attempt += 1) {
    index = (index + step + items.length) % items.length;
    if (isMenuActionable(items[index])) return index;
  }
  return -1;
}

export function edgeMenuIndex(items: readonly ContextMenuItem[], edge: "first" | "last") {
  if (edge === "first") return items.findIndex(isMenuActionable);
  for (let index = items.length - 1; index >= 0; index -= 1) {
    if (isMenuActionable(items[index])) return index;
  }
  return -1;
}

export function clampMenuPosition(
  x: number,
  y: number,
  width: number,
  height: number,
  viewportWidth: number,
  viewportHeight: number,
  padding = 8,
) {
  const maxX = Math.max(padding, viewportWidth - width - padding);
  const maxY = Math.max(padding, viewportHeight - height - padding);
  return {
    x: Math.round(Math.min(Math.max(padding, x), maxX)),
    y: Math.round(Math.min(Math.max(padding, y), maxY)),
  };
}

export function isEditableTarget(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement) return !target.disabled && !target.readOnly;
  return (
    target instanceof HTMLInputElement &&
    !target.disabled &&
    !target.readOnly &&
    ![
      "button",
      "checkbox",
      "color",
      "file",
      "hidden",
      "radio",
      "range",
      "reset",
      "submit",
    ].includes(target.type)
  );
}
