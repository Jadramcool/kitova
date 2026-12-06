import { describe, expect, it } from "vitest";
import type { LauncherQueryError, LauncherResult } from "../types/launcher";
import {
  launcherErrorSource,
  launcherResultSource,
  launcherResultSourceDetail,
} from "./launcherResults";

const providerError: LauncherQueryError = {
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  message: "provider 超时",
};

const results: LauncherResult[] = [
  {
    key: "weather:beijing",
    pluginId: "weather",
    pluginName: "天气插件",
    providerName: "天气 provider",
    title: "北京天气",
    subtitle: "晴，18°C",
  },
  {
    key: "notes:recent",
    pluginId: "notes",
    pluginName: "笔记插件",
    title: "最近笔记",
    subtitle: null,
  },
];

describe("插件实时结果来源", () => {
  it("优先展示 provider，缺失时回退到插件名和 ID", () => {
    expect(launcherResultSource(results[0])).toBe("天气 provider");
    expect(launcherResultSource(results[1])).toBe("笔记插件");
    expect(launcherResultSource({ ...results[1], pluginName: "  " })).toBe("notes");
    expect(launcherResultSource({ ...results[1], pluginName: "", pluginId: "" })).toBe("未知插件");
  });

  it("来源详情同时保留 provider 与插件名", () => {
    expect(launcherResultSourceDetail(results[0])).toBe("天气 provider · 天气插件");
    expect(launcherResultSourceDetail(results[1])).toBe("笔记插件");
  });

  it("错误来源同时显示 provider 与插件，且相同值不重复", () => {
    expect(launcherErrorSource(providerError)).toBe("天气 provider · 天气插件");
    expect(launcherErrorSource({ ...providerError, providerName: "天气插件" })).toBe("天气插件");
    expect(launcherErrorSource({ ...providerError, providerName: null })).toBe("天气插件");
  });
});
