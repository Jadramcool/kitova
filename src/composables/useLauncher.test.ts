import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { useLauncher } from "./useLauncher";
import type { LauncherAppsResponse } from "../types/launcher";

vi.mock("../api", () => ({ api: { launcherApps: vi.fn(), toolboxCatalog: vi.fn() } }));

const snapshot: LauncherAppsResponse = {
  apps: [],
  revision: 1,
  scannedAt: 100,
  fromCache: true,
  warning: null,
};

beforeEach(() => {
  window.localStorage.clear();
  vi.resetAllMocks();
  vi.mocked(api.toolboxCatalog).mockResolvedValue([]);
});

describe("快速启动索引", () => {
  it("复用已知版本和空目录，强制刷新仍会更新两类数据", async () => {
    vi.mocked(api.launcherApps)
      .mockResolvedValueOnce(snapshot)
      .mockResolvedValueOnce(null)
      .mockResolvedValueOnce({ ...snapshot, revision: 2, scannedAt: 200 });
    const panel = useLauncher();
    await panel.refresh();
    const previous = panel.apps.value;
    await panel.refresh();
    expect(api.launcherApps).toHaveBeenLastCalledWith(false, 1);
    expect(panel.apps.value).toBe(previous);
    expect(api.toolboxCatalog).toHaveBeenCalledTimes(1);
    await panel.refresh(true);
    expect(api.launcherApps).toHaveBeenLastCalledWith(true, 1);
    expect(api.toolboxCatalog).toHaveBeenCalledTimes(2);
    expect(panel.scannedAt.value).toBe(200);
  });

  it("首帧从缓存恢复应用索引并保持非加载态，且不跨会话复用旧 revision", async () => {
    window.localStorage.setItem(
      "kitova.launcher.cache.v1",
      JSON.stringify({
        version: 1,
        apps: [
          {
            id: "app-1",
            name: "示例应用",
            path: "C:/demo/app.exe",
            source: "start-menu",
            keywords: [],
            icon: null,
            pinned: false,
            lastUsedAt: null,
            useCount: 0,
          },
        ],
        features: [],
        pinnedIds: [],
        revision: 7,
        scannedAt: 100,
        warning: "",
      }),
    );
    vi.mocked(api.launcherApps)
      .mockResolvedValueOnce({ ...snapshot, revision: 12 })
      .mockResolvedValueOnce(null);
    const panel = useLauncher();

    expect(panel.apps.value).toHaveLength(1);
    expect(panel.loading.value).toBe(false);
    expect(panel.iconEpoch.value).toBe(0);

    await panel.refresh();

    expect(api.launcherApps).toHaveBeenCalledWith(false, null);
    expect(panel.loading.value).toBe(false);
    expect(panel.iconEpoch.value).toBe(1);

    await panel.refresh();

    expect(api.launcherApps).toHaveBeenLastCalledWith(false, 12);
    expect(panel.iconEpoch.value).toBe(1);
  });

  it("工具目录变更只更新工具，失败后在下次唤起重试", async () => {
    vi.mocked(api.launcherApps).mockResolvedValueOnce(snapshot).mockResolvedValueOnce(null);
    const panel = useLauncher();
    await panel.refresh();
    vi.mocked(api.toolboxCatalog).mockRejectedValueOnce(new Error("目录暂不可用"));
    await panel.refreshFeatures();
    expect(panel.error.value).toContain("目录暂不可用");
    expect(api.launcherApps).toHaveBeenCalledTimes(1);
    await panel.refresh();
    expect(panel.error.value).toBe("");
    expect(api.toolboxCatalog).toHaveBeenCalledTimes(3);
  });
});
