import { createApp, nextTick } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";

const clipboard = vi.hoisted(() => ({
  writeClipboard: vi.fn<(text: string) => Promise<void>>(),
}));

vi.mock("../api", () => clipboard);

import { useTextKit } from "./useTextKit";

function mountKit() {
  let kit!: ReturnType<typeof useTextKit>;
  const host = document.createElement("div");
  const app = createApp({
    setup() {
      kit = useTextKit();
      return () => null;
    },
  });
  app.mount(host);
  return { app, kit };
}

describe("TextKit actions", () => {
  beforeEach(() => {
    clipboard.writeClipboard.mockReset();
    clipboard.writeClipboard.mockResolvedValue();
  });

  it("opens the selected action without reading the clipboard", async () => {
    const { app, kit } = mountKit();

    await kit.runAction("base64-decode");
    await nextTick();

    expect(kit.activeTransform.value.id).toBe("base64-decode");
    expect(kit.input.value).toBe("");
    expect(kit.error.value).toBe("");
    expect(kit.status.value).toBe("请输入或粘贴文本后转换");
    app.unmount();
  });

  it("keeps the action page empty until the user provides input", async () => {
    const { app, kit } = mountKit();

    await kit.runAction("jwt-decode");
    await nextTick();

    expect(kit.activeTransform.value.id).toBe("jwt-decode");
    expect(kit.error.value).toBe("");
    expect(kit.output.value).toBe("");
    expect(clipboard.writeClipboard).not.toHaveBeenCalled();
    app.unmount();
  });

  it("generates and copies UUID without reading the clipboard", async () => {
    const { app, kit } = mountKit();

    await kit.runAction("generate-uuid");
    await nextTick();

    expect(kit.output.value).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
    expect(clipboard.writeClipboard).toHaveBeenCalledWith(kit.output.value);
    expect(kit.error.value).toBe("");
    app.unmount();
  });

  it("exposes naming formats independently for per-item copying", async () => {
    const { app, kit } = mountKit();
    kit.select("naming");
    kit.input.value = "User profile_name";
    await nextTick();

    expect(kit.namingResults.value.map((variant) => variant.label)).toEqual([
      "小驼峰 camelCase",
      "大驼峰 PascalCase",
      "下划线 snake_case",
      "短横线 kebab-case",
      "全大写常量 CONSTANT_CASE",
    ]);

    const pascal = kit.namingResults.value.find((variant) => variant.id === "pascal");
    expect(pascal?.value).toBe("UserProfileName");
    await kit.copyText(pascal?.value ?? "", pascal?.label);
    expect(clipboard.writeClipboard).toHaveBeenCalledWith("UserProfileName");
    expect(clipboard.writeClipboard).not.toHaveBeenCalledWith(kit.output.value);
    app.unmount();
  });
});
