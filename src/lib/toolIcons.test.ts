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
    expect(resolveToolPictogram({ pluginId: "image-toolkit" })).toBe("imageworkspace");
  });

  it("为图片工具箱的每个功能使用独立图标", () => {
    expect(
      ["workspace", "convert-images", "resize-images", "crop-images", "watermark-images"].map(
        (featureId) => resolveToolPictogram({ pluginId: "image-toolkit", featureId }),
      ),
    ).toEqual(["imageworkspace", "imageconvert", "imageresize", "imagecrop", "imagewatermark"]);
  });

  it("具体功能映射优先于插件默认图标", () => {
    expect(
      resolveToolPictogram({ pluginId: "system", featureId: "script-runner", name: "系统信息" }),
    ).toBe("terminal");
  });

  it("未知插件返回 null，保留清单里的自定义字体图标", () => {
    expect(resolveToolPictogram({ pluginId: "third-party", name: "未知工具" })).toBeNull();
  });

  it("每个图标都有 SVG，若同时提供 PNG 则必须是另一份资源", () => {
    for (const asset of Object.values(TOOL_ICON_ASSETS)) {
      expect(asset.svg).toBeTruthy();
      if (asset.png) expect(asset.png).not.toBe(asset.svg);
    }
  });
});
