import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());

vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { api } from "./index";

beforeEach(() => {
  vi.resetAllMocks();
});

describe("launcher API 契约", () => {
  it("launcherQuery 原样发送 query，并透传返回对象", async () => {
    const response = {
      results: [
        {
          key: "weather:beijing",
          pluginId: "weather",
          pluginName: "天气插件",
          providerName: "天气 provider",
          title: "北京天气",
        },
      ],
      errors: [
        {
          pluginId: "weather",
          pluginName: "天气插件",
          providerName: "天气 provider",
          message: "provider 超时",
        },
      ],
    };
    invoke.mockResolvedValue(response);

    await expect(api.launcherQuery(" 微信 ")).resolves.toEqual(response);
    expect(invoke).toHaveBeenCalledWith("launcher_query", { query: " 微信 " });
  });

  it("launcherQuery 支持 AbortSignal 丢弃旧 Promise", async () => {
    invoke.mockReturnValue(new Promise(() => {}));
    const controller = new AbortController();
    const request = api.launcherQuery("旧 query", controller.signal);

    controller.abort();

    await expect(request).rejects.toMatchObject({ name: "AbortError" });
    expect(invoke).toHaveBeenCalledWith("launcher_query", { query: "旧 query" });
  });

  it("launcherActivateResult 和 launcherClear 使用最终命令名", async () => {
    invoke.mockResolvedValue(undefined);

    await api.launcherActivateResult("weather:beijing");
    await api.launcherClear();

    expect(invoke).toHaveBeenNthCalledWith(1, "launcher_activate_result", {
      key: "weather:beijing",
    });
    expect(invoke).toHaveBeenNthCalledWith(2, "launcher_clear");
  });
});
