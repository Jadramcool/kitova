import { describe, expect, it, vi } from "vitest";
import type { PackageJobPoll } from "../types";
import { waitForPackageResult } from "./useFlutterPackaging";

function running(): PackageJobPoll {
  return {
    packageId: "package-1",
    state: "running",
    running: true,
    result: null,
    error: null,
    elapsedMs: 0,
    command: null,
    exitCode: null,
    lines: [],
    nextCursor: 0,
    droppedBefore: 0,
  };
}

describe("waitForPackageResult", () => {
  it("returns a completed package result", async () => {
    const poll = vi
      .fn<() => Promise<PackageJobPoll>>()
      .mockResolvedValueOnce(running())
      .mockResolvedValueOnce({
        ...running(),
        state: "succeeded",
        running: false,
        result: {
          releaseDir: "D:\\work\\demo\\build\\windows",
          exePath: "D:\\work\\demo\\build\\windows\\demo.exe",
          installers: [],
          newest: null,
        },
      });

    await expect(
      waitForPackageResult({
        poll,
        intervalMs: 1,
        sleep: async () => undefined,
      }),
    ).resolves.toMatchObject({
      releaseDir: "D:\\work\\demo\\build\\windows",
    });
  });

  it("fails instead of polling forever", async () => {
    let now = 0;
    const cancel = vi.fn<() => Promise<void>>().mockResolvedValue(undefined);
    await expect(
      waitForPackageResult({
        poll: async () => running(),
        cancel,
        timeoutMs: 1000,
        intervalMs: 400,
        now: () => now,
        sleep: async (ms) => {
          now += ms;
        },
      }),
    ).rejects.toThrow("等待安装包生成超时");
    expect(cancel).toHaveBeenCalledOnce();
  });

  it("stops when the caller aborts", async () => {
    const controller = new AbortController();
    controller.abort();
    await expect(
      waitForPackageResult({
        poll: async () => running(),
        signal: controller.signal,
      }),
    ).rejects.toThrow("已停止等待安装包任务");
  });

  it("rejects a completed job that has no result or error", async () => {
    await expect(
      waitForPackageResult({
        poll: async () => ({ ...running(), running: false, state: "failed" }),
      }),
    ).rejects.toThrow("没有返回安装包结果");
  });
});
