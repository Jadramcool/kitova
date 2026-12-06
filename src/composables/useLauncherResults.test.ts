import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import type { LauncherQueryResponse, LauncherResult } from "../types/launcher";
import { useLauncherResults } from "./useLauncherResults";

vi.mock("../api", () => ({
  api: {
    launcherQuery: vi.fn(),
    launcherActivateResult: vi.fn(),
    launcherClear: vi.fn(),
  },
}));

const first: LauncherResult = {
  key: "weather:beijing",
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  title: "北京天气",
  subtitle: "晴，18°C",
};

const second: LauncherResult = {
  key: "notes:recent",
  pluginId: "notes",
  pluginName: "笔记插件",
  title: "最近笔记",
};

const providerError = {
  pluginId: "weather",
  pluginName: "天气插件",
  providerName: "天气 provider",
  message: "provider 超时",
};

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks() {
  for (let index = 0; index < 4; index += 1) await Promise.resolve();
}

async function advanceDebounce() {
  await vi.advanceTimersByTimeAsync(150);
  await flushMicrotasks();
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.resetAllMocks();
  vi.mocked(api.launcherClear).mockResolvedValue(undefined);
  vi.mocked(api.launcherActivateResult).mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useLauncherResults 实时查询", () => {
  it("对原始 query 做 150ms debounce，并把 provider 返回结果写入状态", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [first], errors: [] });
    const controller = useLauncherResults();

    controller.query(" 微信 ");

    expect(api.launcherQuery).not.toHaveBeenCalled();
    expect(controller.loading.value).toBe(true);

    await vi.advanceTimersByTimeAsync(149);
    expect(api.launcherQuery).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    await flushMicrotasks();

    expect(api.launcherQuery).toHaveBeenCalledWith(" 微信 ", expect.any(AbortSignal));
    expect(controller.results.value).toEqual([first]);
    expect(controller.errors.value).toEqual([]);
    expect(controller.loading.value).toBe(false);
    expect(controller.stale.value).toBe(false);
    expect(controller.activeQuery.value).toBe(" 微信 ");
  });

  it("空 query 不请求 provider，并清空本地结果", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [first], errors: [] });
    const controller = useLauncherResults();
    controller.query("微信");
    await advanceDebounce();

    controller.query("   ");

    expect(api.launcherQuery).toHaveBeenCalledTimes(1);
    expect(api.launcherClear).toHaveBeenCalledTimes(1);
    expect(controller.results.value).toEqual([]);
    expect(controller.errors.value).toEqual([]);
    expect(controller.loading.value).toBe(false);
    expect(controller.stale.value).toBe(false);
  });

  it("新 query 会中止旧请求，旧响应不能覆盖新结果", async () => {
    const firstRequest = deferred<LauncherQueryResponse>();
    const secondRequest = deferred<LauncherQueryResponse>();
    let firstSignal: AbortSignal | undefined;

    vi.mocked(api.launcherQuery).mockImplementation((query, signal) => {
      if (query === "first") {
        firstSignal = signal;
        return firstRequest.promise;
      }
      return secondRequest.promise;
    });

    const controller = useLauncherResults();
    controller.query("first");
    await advanceDebounce();

    controller.query("second");
    expect(firstSignal?.aborted).toBe(true);
    await advanceDebounce();

    secondRequest.resolve({ results: [second], errors: [] });
    await flushMicrotasks();
    firstRequest.resolve({ results: [first], errors: [] });
    await flushMicrotasks();

    expect(controller.results.value).toEqual([second]);
    expect(controller.loading.value).toBe(false);
    expect(controller.stale.value).toBe(false);
  });

  it("provider 错误单独暴露，传输错误保留旧结果并标记 stale", async () => {
    vi.mocked(api.launcherQuery)
      .mockResolvedValueOnce({ results: [first], errors: [providerError] })
      .mockRejectedValueOnce(new Error("宿主暂不可用"));
    const controller = useLauncherResults();

    controller.query("天气");
    await advanceDebounce();
    expect(controller.errors.value).toEqual([providerError]);

    controller.query("天气 2");
    await advanceDebounce();

    expect(controller.results.value).toEqual([first]);
    expect(controller.error.value).toContain("宿主暂不可用");
    expect(controller.stale.value).toBe(true);
    expect(controller.loading.value).toBe(false);
  });

  it("只激活当前结果，成功文案只表示已交给插件", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [first], errors: [] });
    const controller = useLauncherResults();
    controller.query("天气");
    await advanceDebounce();

    const action = await controller.activate(first);

    expect(action).toEqual({ ok: true, message: "已交给插件处理：北京天气" });
    expect(api.launcherActivateResult).toHaveBeenCalledWith("weather:beijing");
    expect(controller.activatingKey.value).toBe("");
  });

  it("查询中拒绝激活旧结果", async () => {
    vi.mocked(api.launcherQuery).mockResolvedValue({ results: [first], errors: [] });
    const controller = useLauncherResults();
    controller.query("天气");
    await advanceDebounce();

    controller.query("天气 2");
    const action = await controller.activate(first);

    expect(action.ok).toBe(false);
    expect(action.message).toContain("正在更新");
    expect(api.launcherActivateResult).not.toHaveBeenCalled();
  });

  it("clear 会中止在途查询并清空宿主结果", async () => {
    const pending = deferred<LauncherQueryResponse>();
    let signal: AbortSignal | undefined;
    vi.mocked(api.launcherQuery).mockImplementation((_query, nextSignal) => {
      signal = nextSignal;
      return pending.promise;
    });
    const controller = useLauncherResults();
    controller.query("pending");
    await advanceDebounce();

    await controller.clear();

    expect(signal?.aborted).toBe(true);
    expect(api.launcherClear).toHaveBeenCalledTimes(1);
    expect(controller.results.value).toEqual([]);
    expect(controller.loading.value).toBe(false);
  });
});
