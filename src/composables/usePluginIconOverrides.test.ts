import { beforeEach, describe, expect, it } from "vitest";

import {
  clearPluginIconOverride,
  getPluginIconOverride,
  pluginIconOverrides,
  setPluginIconOverride,
} from "./usePluginIconOverrides";

const PNG = "data:image/png;base64,iVBORw0KGgo=";

describe("plugin icon overrides", () => {
  beforeEach(() => {
    window.localStorage.clear();
    pluginIconOverrides.value = {};
  });

  it("保存、读取并清除插件图标覆盖", () => {
    setPluginIconOverride("demo", PNG);
    expect(getPluginIconOverride("demo")).toBe(PNG);
    expect(JSON.parse(window.localStorage.getItem("kitova.pluginIcons.v1") || "{}")).toEqual({
      demo: PNG,
    });
    clearPluginIconOverride("demo");
    expect(getPluginIconOverride("demo")).toBeNull();
  });

  it("拒绝危险类型与超大图标", () => {
    expect(() => setPluginIconOverride("demo", "data:text/html;base64,abc")).toThrow();
    expect(() => setPluginIconOverride("demo", PNG + "a".repeat(400_000))).toThrow();
  });
});
