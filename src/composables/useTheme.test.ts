import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  importCustomTheme,
  initTheme,
  normalizeIncomingAppearanceSnapshot,
  onThemeChange,
  readInitialHostThemeSnapshot,
  useTheme,
} from "./useTheme";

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
    delete document.documentElement.dataset.skin;
    delete document.documentElement.dataset.skinId;
    delete document.documentElement.dataset.standaloneBackdrop;
    document.documentElement.removeAttribute("style");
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

  it("切换皮肤立即写入 data-skin 并持久化", () => {
    initTheme();
    expect(document.documentElement.dataset.skin).toBe("default");
    useTheme().setSkin("acrylic");
    expect(document.documentElement.dataset.skin).toBe("acrylic");
    expect(localStorage.getItem("kitova.skin")).toBe("acrylic");
    useTheme().setSkin("liquid-glass");
    expect(document.documentElement.dataset.skin).toBe("liquid-glass");
  });

  it("导入自定义主题会应用安全的 --kt-* 令牌并持久化", () => {
    initTheme();
    const theme = importCustomTheme(
      JSON.stringify({
        schemaVersion: 1,
        id: "ocean",
        name: "海洋",
        tokens: { "--kt-accent": "#123456", "--kt-bg": "rgba(1, 2, 3, 0.5)" },
        dark: { "--kt-accent": "#abcdef" },
      }),
    );
    expect(theme.id).toBe("ocean");
    expect(document.documentElement.dataset.skin).toBe("custom");
    expect(document.documentElement.style.getPropertyValue("--kt-accent")).toBe("#123456");
    expect(localStorage.getItem("kitova.skin")).toBe("ocean");
    useTheme().setMode("dark");
    expect(document.documentElement.style.getPropertyValue("--kt-accent")).toBe("#abcdef");
  });

  it("拒绝非法主题 JSON 并过滤危险令牌", () => {
    initTheme();
    expect(() => importCustomTheme("{")).toThrow();
    expect(() =>
      importCustomTheme(JSON.stringify({ schemaVersion: 1, id: "default", name: "bad" })),
    ).toThrow();
    const theme = importCustomTheme(
      JSON.stringify({
        schemaVersion: 1,
        id: "safe",
        name: "Safe",
        tokens: {
          "--kt-accent": "#fff; background:url(x)",
          background: "red",
          "--kt-ok": "#ffffff",
        },
      }),
    );
    expect(theme.tokens).toEqual({ "--kt-ok": "#ffffff" });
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

  it("独立透明窗口默认开启皮肤底面且不透明度为 100%", () => {
    initTheme();
    expect(useTheme().standaloneBackdrop.value).toBe(true);
    expect(document.documentElement.dataset.standaloneBackdrop).toBe("on");
    expect(useTheme().standaloneOpacity.value).toBe(100);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("1");
  });

  it("切换独立透明窗口底面开关会写入 DOM 与 localStorage", () => {
    initTheme();
    useTheme().setStandaloneBackdrop(false);
    expect(useTheme().standaloneBackdrop.value).toBe(false);
    expect(document.documentElement.dataset.standaloneBackdrop).toBe("off");
    expect(localStorage.getItem("kitova.standaloneBackdrop")).toBe("0");

    useTheme().setStandaloneBackdrop(true);
    expect(useTheme().standaloneBackdrop.value).toBe(true);
    expect(document.documentElement.dataset.standaloneBackdrop).toBe("on");
    expect(localStorage.getItem("kitova.standaloneBackdrop")).toBe("1");
  });

  it("设置独立透明窗口不透明度会做边界裁剪并同步 CSS 变量", () => {
    initTheme();
    useTheme().setStandaloneOpacity(10);
    expect(useTheme().standaloneOpacity.value).toBe(35);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("0.35");

    useTheme().setStandaloneOpacity(150);
    expect(useTheme().standaloneOpacity.value).toBe(100);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("1");

    useTheme().setStandaloneOpacity(72.6);
    expect(useTheme().standaloneOpacity.value).toBe(73);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("0.73");

    useTheme().setStandaloneOpacity(Number.NaN);
    expect(useTheme().standaloneOpacity.value).toBe(100);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("1");
  });

  it("别的窗口修改独立透明窗口底面或透明度时同步生效", () => {
    initTheme();
    fireStorage("kitova.standaloneBackdrop", "0");
    expect(useTheme().standaloneBackdrop.value).toBe(false);
    expect(document.documentElement.dataset.standaloneBackdrop).toBe("off");

    fireStorage("kitova.standaloneOpacity", "68");
    expect(useTheme().standaloneOpacity.value).toBe(68);
    expect(document.documentElement.style.getPropertyValue("--kt-standalone-opacity")).toBe("0.68");
  });

  it("解析宿主注入的初始主题快照并过滤非法令牌与异常字段", () => {
    window.__KITOVA_INITIAL_THEME__ = {
      theme: "dark",
      skin: "CUSTOM",
      skinId: "Ocean-1",
      backdrop: false,
      opacity: 10,
      tokens: {
        "--kt-accent": "#22c55e",
        "--kt-bad": "red;background:url(x)",
        background: "#000",
      },
    };
    const snapshot = readInitialHostThemeSnapshot();
    expect(snapshot).toEqual({
      theme: "dark",
      skin: "custom",
      skinId: "ocean-1",
      backdrop: false,
      opacity: 35,
      tokens: { "--kt-accent": "#22c55e" },
    });
    delete window.__KITOVA_INITIAL_THEME__;

    expect(normalizeIncomingAppearanceSnapshot({ theme: "invalid" })).toBeNull();
    expect(normalizeIncomingAppearanceSnapshot({ theme: "light", skinId: "../bad" })).toEqual({
      theme: "light",
    });
  });
});
