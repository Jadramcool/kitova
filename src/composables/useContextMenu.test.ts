import { afterEach, describe, expect, it, vi } from "vitest";
import { closeContextMenu, installContextMenu, useContextMenu } from "./useContextMenu";

describe("host context menu", () => {
  afterEach(() => closeContextMenu(false));

  it("takes over the browser context menu for editable controls", () => {
    installContextMenu();
    const menu = useContextMenu();
    const field = document.createElement("textarea");
    field.value = "hello";
    document.body.appendChild(field);
    field.setSelectionRange(0, 5);

    const event = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 20,
      clientY: 30,
    });
    field.dispatchEvent(event);

    expect(event.defaultPrevented).toBe(true);
    expect(menu.isOpen.value).toBe(true);
    expect(menu.items.value.map((item) => item.label).filter(Boolean)).toEqual([
      "撤销",
      "重做",
      "剪切",
      "复制",
      "粘贴",
      "全选",
    ]);
  });

  it("restores focus before undo, redo, and contentEditable cut commands", async () => {
    installContextMenu();
    const menu = useContextMenu();
    const execCommand = vi.fn(() => true);
    const originalExecCommand = Object.getOwnPropertyDescriptor(document, "execCommand");
    Object.defineProperty(document, "execCommand", { configurable: true, value: execCommand });

    const field = document.createElement("div");
    field.contentEditable = "true";
    field.textContent = "hello";
    document.body.appendChild(field);
    field.focus();
    const range = document.createRange();
    range.selectNodeContents(field);
    const selection = window.getSelection();
    selection?.removeAllRanges();
    selection?.addRange(range);

    field.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 20,
        clientY: 30,
      }),
    );

    const outside = document.createElement("button");
    document.body.appendChild(outside);
    const item = (id: string) => menu.items.value.find((entry) => entry.id === id);

    outside.focus();
    item("undo")?.action?.();
    expect(document.activeElement).toBe(field);
    expect(execCommand).toHaveBeenLastCalledWith("undo");

    outside.focus();
    item("redo")?.action?.();
    expect(document.activeElement).toBe(field);
    expect(execCommand).toHaveBeenLastCalledWith("redo");

    outside.focus();
    await item("cut")?.action?.();
    expect(document.activeElement).toBe(field);
    expect(execCommand).toHaveBeenLastCalledWith("delete");

    if (originalExecCommand) Object.defineProperty(document, "execCommand", originalExecCommand);
    else Reflect.deleteProperty(document, "execCommand");
  });

  it("restores focus on close and ignores scroll events inside the menu", async () => {
    installContextMenu();
    const menu = useContextMenu();
    const trigger = document.createElement("button");
    document.body.appendChild(trigger);
    trigger.focus();
    trigger.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 10,
        clientY: 10,
      }),
    );
    expect(menu.isOpen.value).toBe(true);

    const menuEl = document.createElement("div");
    menuEl.className = "kt-context-menu";
    document.body.appendChild(menuEl);
    menuEl.dispatchEvent(new Event("scroll", { bubbles: false }));
    expect(menu.isOpen.value).toBe(true);

    trigger.blur();
    closeContextMenu(true);
    const { nextTick } = await import("vue");
    await nextTick();
    expect(document.activeElement).toBe(trigger);
  });
});
