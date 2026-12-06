import { afterEach, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick } from "vue";
import type { App } from "vue";

import ToolCardActions from "./ToolCardActions.vue";

/**
 * 卡片动作菜单的交互契约：动作只发事件、危险动作在分隔线后、菜单能被 Esc /
 * 点击外部收起。这里不 mock 宿主命令 —— 组件本来就不该碰宿主。
 */
interface Emits {
  onCopyId?: (key: string) => void;
  onNavigatePlugins?: (target: { pluginId: string; featureId: string }) => void;
  onRemove?: () => void;
}

const mounted: App[] = [];

function mount(props: { disabled?: boolean } = {}, emits: Emits = {}) {
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () =>
      h(ToolCardActions, {
        name: "文本工具",
        featureKey: "plugin:text-kit:encode",
        pluginId: "text-kit",
        featureId: "encode",
        disabled: props.disabled ?? false,
        ...emits,
      }),
  });
  app.mount(host);
  mounted.push(app);
  return host;
}

/** 展开菜单后组件会 await nextTick 再把焦点交给第一项 */
async function settle() {
  await nextTick();
  await nextTick();
}

afterEach(() => {
  for (const app of mounted) app.unmount();
  mounted.length = 0;
  document.body.innerHTML = "";
});

describe("ToolCardActions", () => {
  it("只渲染 ⋯ 一个图标按钮，aria 状态正确", () => {
    const host = mount();
    const kebab = host.querySelector<HTMLButtonElement>(".tc-act.kebab");

    expect(host.querySelectorAll(".tc-act")).toHaveLength(1);
    expect(kebab?.getAttribute("aria-haspopup")).toBe("menu");
    expect(kebab?.getAttribute("aria-expanded")).toBe("false");
    expect(host.querySelector(".tc-menu")).toBeNull();
  });

  it("⋯ 展开菜单并把焦点交给第一项", async () => {
    const host = mount();
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    const menu = host.querySelector(".tc-menu");
    expect(menu).not.toBeNull();
    expect(menu?.querySelectorAll(".mi")).toHaveLength(3);
    expect(document.activeElement).toBe(menu?.querySelector(".mi"));
    expect(host.querySelector(".tc-act.kebab")?.getAttribute("aria-expanded")).toBe("true");
  });

  it("已展开时再次点击 ⋯ 会收起菜单", async () => {
    const host = mount();
    const kebab = host.querySelector<HTMLButtonElement>(".tc-act.kebab");
    kebab?.click();
    await settle();

    kebab?.focus();
    await nextTick();
    kebab?.click();
    await settle();

    expect(host.querySelector(".tc-menu")).toBeNull();
    expect(kebab?.getAttribute("aria-expanded")).toBe("false");
  });

  it("复制功能标识只发 copy-id", async () => {
    const onCopyId = vi.fn();
    const host = mount({}, { onCopyId });
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    host.querySelector<HTMLButtonElement>(".mi")?.click();
    await nextTick();
    expect(onCopyId).toHaveBeenCalledWith("plugin:text-kit:encode");
    expect(host.querySelector(".tc-menu")).toBeNull();
  });

  it("在插件页查看携带稳定插件与功能身份", async () => {
    const onNavigatePlugins = vi.fn();
    const host = mount({}, { onNavigatePlugins });
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    const goto = host.querySelectorAll<HTMLButtonElement>(".mi")[1];
    goto.click();
    await nextTick();

    expect(onNavigatePlugins).toHaveBeenCalledWith({
      pluginId: "text-kit",
      featureId: "encode",
    });
  });

  it("移出工具箱在分隔线之后、带 danger 标记，点击只发 remove", async () => {
    const onRemove = vi.fn();
    const host = mount({}, { onRemove });
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    const danger = host.querySelector<HTMLButtonElement>(".mi.danger");
    expect(danger?.textContent).toContain("移出工具箱");
    expect(danger?.previousElementSibling?.classList.contains("mi-sep")).toBe(true);

    danger?.click();
    await nextTick();
    expect(onRemove).toHaveBeenCalledTimes(1);
    expect(host.querySelector(".tc-menu")).toBeNull();
  });

  it("Escape 关菜单并把焦点还给 ⋯", async () => {
    const host = mount();
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    host
      .querySelector(".mi")
      ?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
      );
    await nextTick();

    expect(host.querySelector(".tc-menu")).toBeNull();
    expect(document.activeElement).toBe(host.querySelector(".tc-act.kebab"));
  });

  it("点击卡片外部关闭菜单", async () => {
    const host = mount();
    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();
    await settle();

    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    await nextTick();

    expect(host.querySelector(".tc-menu")).toBeNull();
  });

  it("禁用时菜单打不开", () => {
    const host = mount({ disabled: true });

    host.querySelector<HTMLButtonElement>(".tc-act.kebab")?.click();

    expect(host.querySelector(".tc-menu")).toBeNull();
  });
});
