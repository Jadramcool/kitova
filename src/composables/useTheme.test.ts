import { beforeEach, describe, expect, it, vi } from "vitest";

import { initTheme, onThemeChange, useTheme } from "./useTheme";

const STORAGE_KEY = "kitova.theme";

/** 测试里可控的"系统是否偏好深色" */
let prefersDark = false;

/** happy-dom 没有 StorageEvent 构造器，手搓一个够用的 */
function fireStorage(key: string, newValue: string | null) {
  const e = new Event("storage") as Event & { key: string; newValue: string | null };
  e.key = key;
  e.newValue = newValue;
  window.dispatchEvent(e);
}

const rootTheme = () => document.documentElement.dataset.theme;

describe("useTheme", () => {
  beforeEach(() => {
    localStorage.clear();
    delete document.documentElement.dataset.theme;
    prefersDark = false;
    // 系统偏好由测试决定 —— 否则结果跟着跑测试那台机器的设置走
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: query.includes("dark") ? prefersDark : false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    }));
  });

  it("没有存档时跟随系统（系统是浅色 → light）", () => {
    initTheme();
    expect(rootTheme()).toBe("light");
    expect(useTheme().mode.value).toBe("system");
    expect(useTheme().isDark.value).toBe(false);
  });

  it("跟随系统且系统偏好深色 → dark", () => {
    prefersDark = true;
    initTheme();
    expect(rootTheme()).toBe("dark");
    expect(useTheme().isDark.value).toBe(true);
  });

  it("显式选深色时无视系统偏好", () => {
    localStorage.setItem(STORAGE_KEY, "dark");
    initTheme();
    expect(rootTheme()).toBe("dark");
    expect(useTheme().isDark.value).toBe(true);
  });

  it("显式选浅色时无视系统偏好（系统明明是深色也要服从用户）", () => {
    prefersDark = true;
    localStorage.setItem(STORAGE_KEY, "light");
    initTheme();
    expect(rootTheme()).toBe("light");
    expect(useTheme().isDark.value).toBe(false);
  });

  it("存档是非法值时回退到跟随系统", () => {
    prefersDark = true;
    localStorage.setItem(STORAGE_KEY, "midnight");
    initTheme();
    expect(useTheme().mode.value).toBe("system");
    expect(rootTheme()).toBe("dark");
  });

  it("setMode 同时改 data-theme 与存档", () => {
    initTheme();
    useTheme().setMode("dark");
    expect(rootTheme()).toBe("dark");
    expect(localStorage.getItem(STORAGE_KEY)).toBe("dark");
    expect(useTheme().mode.value).toBe("dark");
  });

  it("切回浅色能恢复", () => {
    initTheme();
    useTheme().setMode("dark");
    useTheme().setMode("light");
    expect(rootTheme()).toBe("light");
    expect(useTheme().isDark.value).toBe(false);
  });

  it("别的窗口改了主题时跟着变", () => {
    initTheme();
    fireStorage(STORAGE_KEY, "dark");
    expect(rootTheme()).toBe("dark");
    expect(useTheme().mode.value).toBe("dark");
  });

  it("主题应用后通知宿主同步插件窗口", () => {
    const seen: boolean[] = [];
    const stop = onThemeChange((dark) => seen.push(dark));

    initTheme();
    useTheme().setMode("dark");
    stop();
    useTheme().setMode("light");

    expect(seen).toEqual([false, true]);
  });
});
