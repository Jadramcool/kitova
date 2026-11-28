import { afterEach, describe, expect, it } from "vitest";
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
});
