import { describe, expect, it } from "vitest";
import { TOOL_ICON_ASSETS, resolveToolPictogram } from "./toolIcons";

describe("tool pictograms", () => {
  it("为全部宿主工具提供独立图标", () => {
    expect(
      [
        "pin-window",
        "hide-window",
        "restore-window",
        "clipboard-history",
        "script-runner",
        "quick-note",
        "timer",
        "sysinfo",
      ].map((featureId) => resolveToolPictogram({ pluginId: "system", featureId })),
    ).toEqual(["pin", "hide", "restore", "clipboard", "terminal", "note", "timer", "activity"]);
  });

  it("按插件 ID 覆盖没有 features 的独立插件", () => {
    expect(resolveToolPictogram({ pluginId: "json-formatter" })).toBe("json");
    expect(resolveToolPictogram({ pluginId: "qrcode" })).toBe("qr");
    expect(resolveToolPictogram({ pluginId: "password-gen" })).toBe("password");
    expect(resolveToolPictogram({ pluginId: "note" })).toBe("note");
    expect(resolveToolPictogram({ pluginId: "hello" })).toBe("hello");
    expect(resolveToolPictogram({ pluginId: "text-kit" })).toBe("textkit");
    expect(resolveToolPictogram({ pluginId: "image-toolkit" })).toBe("image");
    expect(resolveToolPictogram({ pluginId: "file-toolkit" })).toBe("file");
    expect(resolveToolPictogram({ pluginId: "network-toolbox" })).toBe("network");
    expect(resolveToolPictogram({ pluginId: "api-workbench" })).toBe("api");
    expect(resolveToolPictogram({ pluginId: "local-search" })).toBe("search");
    expect(resolveToolPictogram({ pluginId: "flutter-packager" })).toBe("flutter");
    expect(resolveToolPictogram({ pluginId: "sys-ai-monitor" })).toBe("monitor");
    expect(resolveToolPictogram({ pluginId: "scene-switcher" })).toBe("scene");
  });

  it("为图片工具箱的每个功能使用独立图标", () => {
    expect(
      ["workspace", "convert-images", "resize-images", "crop-images", "watermark-images"].map(
        (featureId) => resolveToolPictogram({ pluginId: "image-toolkit", featureId }),
      ),
    ).toEqual(["image", "image-convert", "image-resize", "image-crop", "image-watermark"]);
  });

  it("为文件 / 网络 / API / 场景切换功能提供独立图标", () => {
    expect(resolveToolPictogram({ pluginId: "file-toolkit", featureId: "batch-rename" })).toBe(
      "file-rename",
    );
    expect(resolveToolPictogram({ pluginId: "network-toolbox", featureId: "block-network" })).toBe(
      "network-block",
    );
    expect(resolveToolPictogram({ pluginId: "api-workbench", featureId: "import-curl" })).toBe(
      "api-curl",
    );
    expect(resolveToolPictogram({ pluginId: "scene-switcher", featureId: "run-scene" })).toBe(
      "scene-run",
    );
  });

  it("具体功能映射优先于插件默认图标", () => {
    expect(
      resolveToolPictogram({ pluginId: "system", featureId: "script-runner", name: "系统信息" }),
    ).toBe("terminal");
  });

  it("未知插件返回 null，保留清单里的自定义字体图标", () => {
    expect(resolveToolPictogram({ pluginId: "third-party", name: "未知工具" })).toBeNull();
  });

  it("每个图标都有独立的浅色与深色 SVG", () => {
    const assets = Object.values(TOOL_ICON_ASSETS);
    expect(assets.length).toBeGreaterThan(30);
    for (const asset of assets) {
      expect(asset.light).toBeTruthy();
      expect(asset.dark).toBeTruthy();
      expect(asset.dark).not.toBe(asset.light);
    }
  });
});
