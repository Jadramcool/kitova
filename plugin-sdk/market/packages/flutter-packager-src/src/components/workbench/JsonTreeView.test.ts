// @vitest-environment happy-dom

import { createApp, nextTick } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import JsonTreeView from "./JsonTreeView.vue";
import { collectJsonContainerPaths } from "../../lib/networkFormatting";

const mountedRoots: HTMLElement[] = [];
const mountedApps: Array<ReturnType<typeof createApp>> = [];

afterEach(() => {
  for (const app of mountedApps.splice(0)) app.unmount();
  for (const root of mountedRoots.splice(0)) root.remove();
  document.body.innerHTML = "";
});

function mountTree(
  value: unknown,
  expandedPaths: ReadonlySet<string> = new Set(["$", "$/data"]),
) {
  const root = document.createElement("div");
  document.body.append(root);
  const onCopyText = vi.fn();
  const onExpandSubtree = vi.fn();
  const onCollapseSubtree = vi.fn();
  const app = createApp(JsonTreeView, {
    value,
    expandedPaths,
    onCopyText,
    onExpandSubtree,
    onCollapseSubtree,
  });
  app.mount(root);
  mountedRoots.push(root);
  mountedApps.push(app);
  return { root, onCopyText, onExpandSubtree, onCollapseSubtree };
}

function rowForKey(root: HTMLElement, key: string): HTMLElement {
  const keyElement = [...root.querySelectorAll<HTMLElement>(".json-key")].find(
    (element) => element.textContent?.trim() === key,
  );
  const row = keyElement?.closest<HTMLElement>(".json-row");
  if (!row) throw new Error(`Missing JSON row for key ${key}`);
  return row;
}

function rowFor(root: HTMLElement, text: string): HTMLElement {
  const row = [...root.querySelectorAll<HTMLElement>(".json-row")].find((element) =>
    element.textContent?.includes(text),
  );
  if (!row) throw new Error(`Missing JSON row containing ${text}`);
  return row;
}

function menuButton(label: string): HTMLButtonElement {
  const button = [...document.querySelectorAll<HTMLButtonElement>(".json-context-menu button")].find(
    (element) => element.textContent?.trim() === label,
  );
  if (!button) throw new Error(`Missing context menu item ${label}`);
  return button;
}

describe("JsonTreeView context menu", () => {
  it("copies a parent subtree independently from the visible node limit", async () => {
    const value = { code: 200, data: { corp: { id: 1, name: "测试" } } };
    const { root, onCopyText } = mountTree(value);

    rowFor(root, "data").dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 30,
        clientY: 40,
      }),
    );
    await nextTick();

    expect([...document.querySelectorAll(".json-context-menu button")].map((button) => button.textContent?.trim())).toEqual([
      "复制格式化子树",
      "复制紧凑子树",
      "复制键名",
      "复制 JSON 路径",
      "展开当前子树",
      "折叠当前子树",
    ]);

    menuButton("复制格式化子树").click();
    await nextTick();
    expect(onCopyText).toHaveBeenCalledWith(
      JSON.stringify(value.data, null, 2),
      "已复制格式化子树",
    );
  });

  it("copies JSONPath and emits subtree expansion from a keyboard-opened menu", async () => {
    const { root, onExpandSubtree, onCopyText } = mountTree({
      data: { corp: { id: 1 } },
    });
    const dataRow = rowFor(root, "data");

    dataRow.dispatchEvent(
      new KeyboardEvent("keydown", {
        bubbles: true,
        cancelable: true,
        key: "F10",
        shiftKey: true,
      }),
    );
    await nextTick();
    menuButton("复制 JSON 路径").click();
    await nextTick();
    expect(onCopyText).toHaveBeenCalledWith("$.data", "已复制 JSON 路径");

    dataRow.dispatchEvent(
      new MouseEvent("contextmenu", {
        bubbles: true,
        cancelable: true,
        clientX: 30,
        clientY: 40,
      }),
    );
    await nextTick();
    menuButton("展开当前子树").click();
    expect(onExpandSubtree).toHaveBeenCalledWith("$/data");
  });
});

describe("JsonTreeView hierarchy", () => {
  it("keeps increasing indentation after the third nesting level", () => {
    const value = { application: { goods: { category: { halt: { cancel: 1 } } } } };
    const { root } = mountTree(value, new Set(collectJsonContainerPaths(value)));

    const indents = ["application", "goods", "category", "halt", "cancel"].map((key) =>
      Number.parseFloat(rowForKey(root, key).style.paddingLeft),
    );

    expect(indents).toEqual([14, 28, 42, 56, 70]);
  });
});
