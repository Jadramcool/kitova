import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createApp, h, nextTick, reactive } from "vue";
import type { App } from "vue";

import ConfirmDialog from "./ConfirmDialog.vue";

const mounted: App[] = [];

beforeAll(() => {
  Object.defineProperty(HTMLDialogElement.prototype, "showModal", {
    configurable: true,
    value() {
      this.open = true;
    },
  });
  Object.defineProperty(HTMLDialogElement.prototype, "close", {
    configurable: true,
    value() {
      this.open = false;
    },
  });
});

afterEach(() => {
  for (const app of mounted) app.unmount();
  mounted.length = 0;
  document.body.innerHTML = "";
});

function mount(options: { showDataOption?: boolean; keepData?: boolean } = {}) {
  const state = reactive({ open: false });
  const onConfirm = vi.fn();
  const onCancel = vi.fn();
  const onUpdateKeepData = vi.fn();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const app = createApp({
    render: () =>
      h(ConfirmDialog, {
        open: state.open,
        title: "卸载「示例插件」？",
        message: "插件会被关闭并从本机删除。",
        confirmLabel: "卸载",
        showDataOption: options.showDataOption,
        keepData: options.keepData,
        onConfirm,
        onCancel,
        "onUpdate:keepData": onUpdateKeepData,
      }),
  });
  app.mount(host);
  mounted.push(app);
  return { state, onConfirm, onCancel, onUpdateKeepData };
}

async function settle() {
  await nextTick();
  await nextTick();
}

describe("ConfirmDialog", () => {
  it("打开后使用模态层，并默认聚焦取消按钮", async () => {
    const { state } = mount();
    state.open = true;
    await settle();

    const dialog = document.querySelector<HTMLDialogElement>("dialog");
    expect(dialog?.open).toBe(true);
    expect(document.activeElement?.textContent).toContain("取消");
  });

  it("确认按钮只发出 confirm 事件", async () => {
    const { state, onConfirm, onCancel } = mount();
    state.open = true;
    await settle();

    document.querySelector<HTMLButtonElement>(".confirm-submit")?.click();
    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("取消按钮关闭确认流程", async () => {
    const { state, onConfirm, onCancel } = mount();
    state.open = true;
    await settle();

    [...document.querySelectorAll<HTMLButtonElement>(".confirm-actions .btn")][0]?.click();
    expect(onCancel).toHaveBeenCalledTimes(1);
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("卸载时可选择是否保留插件数据", async () => {
    const { state, onUpdateKeepData } = mount({
      showDataOption: true,
      keepData: true,
    });
    state.open = true;
    await settle();

    const checkbox = document.querySelector<HTMLInputElement>(".confirm-option input");
    expect(checkbox?.checked).toBe(true);
    expect(document.body.textContent).toContain("重新安装后可恢复");

    checkbox?.click();
    expect(onUpdateKeepData).toHaveBeenCalledWith(false);
  });

  it("普通确认流程不显示数据选项", async () => {
    const { state } = mount();
    state.open = true;
    await settle();

    expect(document.querySelector(".confirm-option")).toBeNull();
  });
});
