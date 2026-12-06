import { createApp, nextTick } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  takeQuickInput: vi.fn<(id: string) => Promise<KitovaQuickInputPayload>>(),
  writeClipboard: vi.fn<(text: string) => Promise<void>>(),
}));

vi.mock("../api", () => api);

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

function quickInputPayload(
  text: string | null,
  json: unknown = null,
): KitovaQuickInputPayload {
  return {
    id: "qi-test",
    types: ["text", "json"],
    text,
    json,
    files: [],
  };
}

describe("TextKit actions", () => {
  beforeEach(() => {
    api.takeQuickInput.mockReset();
    api.writeClipboard.mockReset();
    api.writeClipboard.mockResolvedValue();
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
    expect(api.writeClipboard).not.toHaveBeenCalled();
    app.unmount();
  });

  it("generates and copies UUID without reading the clipboard", async () => {
    const { app, kit } = mountKit();

    await kit.runAction("generate-uuid");
    await nextTick();

    expect(kit.output.value).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
    expect(api.writeClipboard).toHaveBeenCalledWith(kit.output.value);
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
    expect(api.writeClipboard).toHaveBeenCalledWith("UserProfileName");
    expect(api.writeClipboard).not.toHaveBeenCalledWith(kit.output.value);
    app.unmount();
  });
});

describe("TextKit quick input", () => {
  beforeEach(() => {
    api.takeQuickInput.mockReset();
    api.writeClipboard.mockReset();
    api.writeClipboard.mockResolvedValue();
  });

  it("loads text and runs the active transform", async () => {
    api.takeQuickInput.mockResolvedValue(quickInputPayload("SGVsbG8="));
    const { app, kit } = mountKit();

    const loaded = await kit.loadQuickInput("qi-text");
    await nextTick();

    expect(loaded).toBe(true);
    expect(api.takeQuickInput).toHaveBeenCalledWith("qi-text");
    expect(kit.input.value).toBe("SGVsbG8=");
    expect(kit.output.value).toBe("Hello");
    expect(kit.status.value).toBe("已载入快捷面板内容并完成转换");
    expect(kit.notice.value).toBe("已载入快捷面板内容");
    app.unmount();
  });

  it("falls back to formatted JSON when text is empty", async () => {
    const json = { name: "<Kitova>", ready: true };
    api.takeQuickInput.mockResolvedValue(quickInputPayload(null, json));
    const { app, kit } = mountKit();
    kit.select("html-escape");

    const loaded = await kit.loadQuickInput("qi-json");
    await nextTick();

    expect(loaded).toBe(true);
    expect(kit.input.value).toBe(JSON.stringify(json, null, 2));
    expect(kit.output.value).toContain("&quot;name&quot;: &quot;&lt;Kitova&gt;&quot;");
    app.unmount();
  });

  it("reports an empty quick input without running a transform", async () => {
    api.takeQuickInput.mockResolvedValue(quickInputPayload("", null));
    const { app, kit } = mountKit();

    const loaded = await kit.loadQuickInput("qi-empty");
    await nextTick();

    expect(loaded).toBe(false);
    expect(kit.input.value).toBe("");
    expect(kit.output.value).toBe("");
    expect(kit.error.value).toBe("");
    expect(kit.status.value).toBe("快捷面板中没有可载入的文本");
    expect(kit.notice.value).toBe("快捷面板中没有可载入的文本");
    expect(kit.noticeType.value).toBe("err");
    app.unmount();
  });

  it("reports quick input read failures", async () => {
    api.takeQuickInput.mockRejectedValue(new Error("快捷面板输入已过期"));
    const { app, kit } = mountKit();

    const loaded = await kit.loadQuickInput("qi-expired");
    await nextTick();

    expect(loaded).toBe(false);
    expect(kit.error.value).toBe("快捷面板输入已过期");
    expect(kit.status.value).toBe("读取快捷面板内容失败");
    expect(kit.notice.value).toContain("快捷面板输入已过期");
    expect(kit.noticeType.value).toBe("err");
    app.unmount();
  });
});
