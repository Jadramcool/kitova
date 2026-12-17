import { nextTick, readonly, shallowRef } from "vue";
import { clampMenuPosition, isEditableTarget, isMenuSeparator } from "../lib/contextMenu";
import type { ContextMenuItem, ContextMenuPosition } from "../types/contextMenu";

const isOpen = shallowRef(false);
const items = shallowRef<ContextMenuItem[]>([]);
const position = shallowRef<ContextMenuPosition>({ x: 0, y: 0 });
let previousFocus: HTMLElement | null = null;
let installed = false;

function selectedText(target: HTMLElement | null) {
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    const start = target.selectionStart ?? 0;
    const end = target.selectionEnd ?? start;
    return target.value.slice(start, end);
  }
  return window.getSelection()?.toString() ?? "";
}

function currentRange() {
  const selection = window.getSelection();
  return selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : null;
}

function restoreRange(range: Range | null) {
  if (!range) return false;
  const selection = window.getSelection();
  if (!selection) return false;
  selection.removeAllRanges();
  selection.addRange(range);
  return true;
}

function dispatchInput(target: HTMLElement) {
  target.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText" }));
}

function legacyCopy(text: string) {
  const field = document.createElement("textarea");
  field.value = text;
  field.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0";
  document.body.appendChild(field);
  field.select();
  const copied = document.execCommand("copy");
  field.remove();
  return copied;
}

async function writeClipboard(text: string) {
  if (!text) return false;
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return legacyCopy(text);
  }
}

async function pasteInto(target: HTMLElement | null) {
  if (!target) return;
  let text = "";
  try {
    text = await navigator.clipboard.readText();
  } catch {
    return;
  }
  if (!text) return;
  target.focus({ preventScroll: true });
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    const start = target.selectionStart ?? target.value.length;
    const end = target.selectionEnd ?? start;
    target.setRangeText(text, start, end, "end");
    dispatchInput(target);
    return;
  }
  document.execCommand("insertText", false, text);
}

function selectAll(target: HTMLElement | null) {
  if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
    target.focus({ preventScroll: true });
    target.select();
    return;
  }
  const selection = window.getSelection();
  if (!selection) return;
  selection.removeAllRanges();
  const range = document.createRange();
  if (target) {
    range.selectNodeContents(target);
  } else {
    range.selectNodeContents(document.body);
  }
  selection.addRange(range);
}

function defaultHostMenu(target: HTMLElement | null): ContextMenuItem[] {
  const editable = isEditableTarget(target);
  const selectionText = selectedText(target);
  const savedRange = currentRange();
  const inputStart =
    target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement
      ? (target.selectionStart ?? 0)
      : 0;
  const inputEnd =
    target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement
      ? (target.selectionEnd ?? inputStart)
      : 0;
  const hasSelection = Boolean(selectionText);
  const menu: ContextMenuItem[] = [];

  if (editable) {
    menu.push(
      {
        id: "undo",
        label: "撤销",
        shortcut: "Ctrl+Z",
        action: () => {
          target?.focus({ preventScroll: true });
          document.execCommand("undo");
        },
      },
      {
        id: "redo",
        label: "重做",
        shortcut: "Ctrl+Y",
        action: () => {
          target?.focus({ preventScroll: true });
          document.execCommand("redo");
        },
      },
      { kind: "separator" },
    );
  }

  menu.push(
    {
      id: "cut",
      label: "剪切",
      shortcut: "Ctrl+X",
      disabled: !editable || !hasSelection,
      action: async () => {
        if (!(await writeClipboard(selectionText)) || !target) return;
        target.focus({ preventScroll: true });
        if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) {
          target.setRangeText("", inputStart, inputEnd, "end");
          dispatchInput(target);
        } else if (restoreRange(savedRange)) {
          document.execCommand("delete");
        }
      },
    },
    {
      id: "copy",
      label: "复制",
      shortcut: "Ctrl+C",
      disabled: !hasSelection,
      action: () => void writeClipboard(selectionText),
    },
    {
      id: "paste",
      label: "粘贴",
      shortcut: "Ctrl+V",
      disabled: !editable,
      action: () => void pasteInto(target),
    },
    { kind: "separator" },
    {
      id: "select-all",
      label: "全选",
      shortcut: "Ctrl+A",
      action: () => selectAll(target),
    },
  );

  return menu;
}

function installGlobalHandler() {
  if (installed || typeof window === "undefined") return;
  installed = true;

  window.addEventListener("contextmenu", (event) => {
    if (event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    const target = event.target instanceof HTMLElement ? event.target : null;
    openContextMenu(defaultHostMenu(target), event.clientX, event.clientY);
  });

  window.addEventListener("pointerdown", (event) => {
    if (!isOpen.value) return;
    const target = event.target;
    if (target instanceof Element && target.closest(".kt-context-menu")) return;
    closeContextMenu(false);
  });
  window.addEventListener("blur", () => closeContextMenu(false));
  window.addEventListener("resize", () => closeContextMenu(false));
  document.addEventListener(
    "scroll",
    (event) => {
      if (!isOpen.value) return;
      const target = event.target;
      const element =
        target instanceof Element ? target : target instanceof Node ? target.parentElement : null;
      if (element?.closest(".kt-context-menu")) return;
      closeContextMenu(false);
    },
    true,
  );
}

function normalizeItems(next: ContextMenuItem[]) {
  return next.filter((item, index, list) => {
    if (!isMenuSeparator(item)) return Boolean(item.label);
    return (
      index > 0 &&
      index < list.length - 1 &&
      !isMenuSeparator(list[index - 1]) &&
      !isMenuSeparator(list[index + 1])
    );
  });
}

export function openContextMenu(nextItems: ContextMenuItem[], x: number, y: number) {
  const normalized = normalizeItems(nextItems);
  if (!normalized.length) return;
  if (isOpen.value) closeContextMenu(false);
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  items.value = normalized;
  position.value = clampMenuPosition(
    x,
    y,
    220,
    Math.max(44, normalized.length * 31),
    window.innerWidth,
    window.innerHeight,
  );
  isOpen.value = true;
}

export function closeContextMenu(restoreFocus = true) {
  if (!isOpen.value) return;
  const target = previousFocus;
  previousFocus = null;
  isOpen.value = false;
  items.value = [];
  if (restoreFocus) {
    void nextTick(() => target?.focus({ preventScroll: true }));
  }
}

export function installContextMenu() {
  installGlobalHandler();
}

export function useContextMenu() {
  installContextMenu();
  return {
    isOpen: readonly(isOpen),
    items: readonly(items),
    position: readonly(position),
    openContextMenu,
    closeContextMenu,
  };
}
