import { describe, expect, it } from "vitest";

import {
  filterRuntimeStatuses,
  runtimeFilterCounts,
  runtimeMemoryShare,
  runtimeState,
  runtimeStateLabel,
  runtimeStateTag,
  runtimeWindowLabel,
  sortRuntimeStatuses,
  summarizeRuntime,
} from "./runtimeMonitor";
import type { PluginRuntimeStatus } from "../types";

function plugin(overrides: Partial<PluginRuntimeStatus>): PluginRuntimeStatus {
  return {
    id: "demo",
    name: "示例",
    visible: false,
    background: false,
    running: false,
    windows: [],
    sidecarPid: null,
    memoryBytes: 0,
    cpuPercent: 0,
    processCount: 0,
    ...overrides,
  };
}

const visible = plugin({
  id: "visible",
  name: "可见插件",
  visible: true,
  running: true,
  memoryBytes: 100 * 1024 ** 2,
  cpuPercent: 1.5,
  processCount: 3,
  windows: [{ label: "plugin-visible", kind: "visible", visible: true }],
});
const background = plugin({
  id: "background",
  name: "后台插件",
  background: true,
  running: true,
  memoryBytes: 200 * 1024 ** 2,
  cpuPercent: 2.5,
  processCount: 4,
  sidecarPid: 4321,
  windows: [{ label: "plugin-background:dynamic", kind: "dynamic", visible: false }],
});
const idle = plugin({ id: "idle", name: "空闲插件" });

describe("资源监控纯逻辑", () => {
  it("区分运行中 / 后台运行 / 未运行并给出标签", () => {
    expect(runtimeState(visible)).toBe("visible");
    expect(runtimeState(background)).toBe("background");
    expect(runtimeState(idle)).toBe("idle");
    expect(runtimeStateLabel("visible")).toBe("运行中");
    expect(runtimeStateLabel("background")).toBe("后台运行");
    expect(runtimeStateLabel("idle")).toBe("未运行");
    expect(runtimeStateTag("visible")).toBe("ok");
    expect(runtimeStateTag("background")).toBe("on");
    expect(runtimeStateTag("idle")).toBe("");
    expect(runtimeWindowLabel("dynamic")).toBe("动态后台页");
  });

  it("计数、筛选与排序保持一致", () => {
    const list = [idle, background, visible];
    expect(runtimeFilterCounts(list)).toEqual({ all: 3, visible: 1, background: 1, idle: 1 });
    expect(filterRuntimeStatuses(list, "background").map((item) => item.id)).toEqual([
      "background",
    ]);
    expect(filterRuntimeStatuses(list, "all")).toHaveLength(3);
    expect(sortRuntimeStatuses(list).map((item) => item.id)).toEqual([
      "background",
      "visible",
      "idle",
    ]);
  });

  it("汇总只统计运行中的资源占用", () => {
    const summary = summarizeRuntime([visible, background, idle]);
    expect(summary.visible).toBe(1);
    expect(summary.background).toBe(1);
    expect(summary.active).toBe(2);
    expect(summary.memoryBytes).toBe(300 * 1024 ** 2);
    expect(summary.cpuPercent).toBeCloseTo(4);
    expect(summary.processCount).toBe(7);
    expect(runtimeMemoryShare(background, 200 * 1024 ** 2)).toBe(100);
    expect(runtimeMemoryShare(visible, 200 * 1024 ** 2)).toBe(50);
    expect(runtimeMemoryShare(idle, 200 * 1024 ** 2)).toBe(0);
  });
});
