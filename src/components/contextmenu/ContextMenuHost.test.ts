import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it } from "vitest";
import ContextMenuHost from "./ContextMenuHost.vue";
import { closeContextMenu, openContextMenu } from "../../composables/useContextMenu";

describe("ContextMenuHost", () => {
  const app = createApp(ContextMenuHost);
  const root = document.createElement("div");
  document.body.appendChild(root);
  app.mount(root);

  afterEach(() => closeContextMenu(false));

  it("renders a project menu with disabled and danger items", async () => {
    openContextMenu(
      [
        { label: "复制" },
        { label: "不可用", disabled: true },
        { kind: "separator" },
        { label: "删除", danger: true },
      ],
      20,
      30,
    );
    await nextTick();

    const menu = document.querySelector('[role="menu"]');
    expect(menu).not.toBeNull();
    expect(menu?.textContent).toContain("复制");
    expect(menu?.querySelector(".danger")?.textContent).toContain("删除");
    expect(menu?.querySelector<HTMLButtonElement>("button:disabled")?.textContent).toContain(
      "不可用",
    );
  });

  it("stops Escape keydown from bubbling to window", async () => {
    let windowEscaped = false;
    const onWindowKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") windowEscaped = true;
    };
    window.addEventListener("keydown", onWindowKey);
    try {
      openContextMenu([{ label: "复制" }], 20, 30);
      await nextTick();
      const menu = document.querySelector<HTMLElement>('[role="menu"]');
      expect(menu).not.toBeNull();
      menu?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      );
      await nextTick();
      expect(windowEscaped).toBe(false);
    } finally {
      window.removeEventListener("keydown", onWindowKey);
    }
  });
});
