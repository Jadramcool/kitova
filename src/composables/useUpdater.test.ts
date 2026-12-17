import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { api } from "../api";
import type { UpdateStatus } from "../types/updater";
import { useUpdater } from "./useUpdater";

vi.mock("../api", () => ({
  api: {
    updaterCheck: vi.fn(),
    updaterDownload: vi.fn(),
    updaterStatus: vi.fn(),
    updaterCancel: vi.fn(),
    updaterInstall: vi.fn(),
  },
}));

function status(overrides: Partial<UpdateStatus> = {}): UpdateStatus {
  return {
    stage: "idle",
    currentVersion: "0.2.0-beta.1",
    version: null,
    date: null,
    notes: null,
    downloadedBytes: 0,
    contentLength: null,
    error: null,
    ...overrides,
  };
}

describe("useUpdater", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.mocked(api.updaterCheck).mockReset();
    vi.mocked(api.updaterDownload).mockReset();
    vi.mocked(api.updaterStatus).mockReset();
    vi.mocked(api.updaterCancel).mockReset();
    vi.mocked(api.updaterInstall).mockReset();
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("检查到新版本时保留版本和更新说明", async () => {
    vi.mocked(api.updaterCheck).mockResolvedValue(
      status({
        stage: "available",
        version: "0.2.0-beta.2",
        notes: "修复若干问题",
      }),
    );
    const updater = useUpdater("0.2.0-beta.1");

    await updater.check();

    expect(api.updaterCheck).toHaveBeenCalledOnce();
    expect(updater.status.value.stage).toBe("available");
    expect(updater.status.value.version).toBe("0.2.0-beta.2");
    expect(updater.status.value.notes).toBe("修复若干问题");
  });

  it("下载期间轮询进度并在完成后停止轮询", async () => {
    vi.mocked(api.updaterDownload).mockResolvedValue(status({ stage: "downloading" }));
    vi.mocked(api.updaterStatus).mockResolvedValue(
      status({
        stage: "downloaded",
        version: "0.2.0-beta.2",
        downloadedBytes: 100,
        contentLength: 100,
      }),
    );
    const updater = useUpdater("0.2.0-beta.1");

    await updater.download();
    await vi.advanceTimersByTimeAsync(260);

    expect(api.updaterStatus).toHaveBeenCalledOnce();
    expect(updater.status.value.stage).toBe("downloaded");
    expect(updater.progressPercent.value).toBe(100);
  });

  it("取消下载会关闭轮询并回到可重试状态", async () => {
    vi.mocked(api.updaterDownload).mockResolvedValue(status({ stage: "downloading" }));
    vi.mocked(api.updaterCancel).mockResolvedValue(status({ stage: "available" }));
    const updater = useUpdater("0.2.0-beta.1");

    await updater.download();
    await updater.cancel();
    await vi.advanceTimersByTimeAsync(500);

    expect(api.updaterCancel).toHaveBeenCalledOnce();
    expect(api.updaterStatus).not.toHaveBeenCalled();
    expect(updater.status.value.stage).toBe("available");
  });

  it("重新挂载刷新状态时恢复进行中的下载轮询", async () => {
    vi.mocked(api.updaterStatus)
      .mockResolvedValueOnce(status({ stage: "downloading", version: "0.2.0-beta.2" }))
      .mockResolvedValueOnce(
        status({
          stage: "downloaded",
          version: "0.2.0-beta.2",
          downloadedBytes: 50,
          contentLength: 50,
        }),
      );
    const updater = useUpdater("0.2.0-beta.1");

    await updater.refreshStatus();
    await vi.advanceTimersByTimeAsync(260);

    expect(api.updaterStatus).toHaveBeenCalledTimes(2);
    expect(updater.status.value.stage).toBe("downloaded");
  });

  it("稍后再检查会关闭轮询并重置提示状态", async () => {
    vi.mocked(api.updaterCheck).mockResolvedValue(
      status({ stage: "available", version: "0.2.0-beta.2" }),
    );
    const updater = useUpdater("0.2.0-beta.1");
    await updater.check();

    updater.deferCheck();

    expect(updater.status.value.stage).toBe("idle");
    expect(updater.status.value.version).toBeNull();
  });

  it("安装后失败会呈现可操作错误", async () => {
    vi.mocked(api.updaterInstall).mockRejectedValue(new Error("安装器无响应"));
    const updater = useUpdater("0.2.0-beta.1");

    await updater.install();

    expect(updater.status.value.stage).toBe("error");
    expect(updater.status.value.error).toBe("安装器无响应");
  });

  it("组件卸载后进行中的刷新或下载不再启动轮询", async () => {
    let resolveStatus!: (value: UpdateStatus) => void;
    vi.mocked(api.updaterStatus).mockImplementation(
      () =>
        new Promise((resolve) => {
          resolveStatus = resolve;
        }),
    );

    const { createApp, defineComponent, h } = await import("vue");
    const host = document.createElement("div");
    let updater!: ReturnType<typeof useUpdater>;
    const Comp = defineComponent({
      setup() {
        updater = useUpdater("0.2.0-beta.1");
        return () => h("div");
      },
    });
    const app = createApp(Comp);
    app.mount(host);

    const pending = updater.refreshStatus();
    app.unmount();
    resolveStatus(status({ stage: "downloading", version: "0.2.0-beta.2" }));
    await pending;
    await vi.advanceTimersByTimeAsync(600);

    expect(api.updaterStatus).toHaveBeenCalledOnce();
  });

  it("取消操作不会被进行中的旧轮询覆盖", async () => {
    let resolvePoll!: (value: UpdateStatus) => void;
    vi.mocked(api.updaterStatus).mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          resolvePoll = resolve;
        }),
    );
    vi.mocked(api.updaterCancel).mockResolvedValue(status({ stage: "available" }));

    const updater = useUpdater("0.2.0-beta.1");
    const poll = updater.refreshStatus();
    await updater.cancel();
    resolvePoll(status({ stage: "downloading" }));
    await poll;
    await vi.advanceTimersByTimeAsync(500);

    expect(updater.status.value.stage).toBe("available");
    expect(api.updaterStatus).toHaveBeenCalledOnce();
  });
});
