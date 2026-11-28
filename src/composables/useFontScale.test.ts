import { beforeEach, describe, expect, it } from "vitest";

import { initFontScale, useFontScale } from "./useFontScale";

const STORAGE_KEY = "kitova.fontScale";

/** 根字号就是"界面字号"的全部实现 —— 断言它等于断言用户看到的效果 */
const rootFontSize = () => document.documentElement.style.fontSize;

/** happy-dom 没有 StorageEvent 构造器，手搓一个够用的 */
function fireStorage(key: string, newValue: string | null) {
  const e = new Event("storage") as Event & { key: string; newValue: string | null };
  e.key = key;
  e.newValue = newValue;
  window.dispatchEvent(e);
}

describe("useFontScale", () => {
  beforeEach(() => {
    localStorage.clear();
    document.documentElement.style.fontSize = "";
  });

  it("没有存档时用 normal", () => {
    initFontScale();
    expect(rootFontSize()).toBe("100%");
    expect(useFontScale().scale.value).toBe("normal");
  });

  it("存档里的值会被恢复", () => {
    localStorage.setItem(STORAGE_KEY, "large");
    initFontScale();
    expect(rootFontSize()).toBe("115%");
    expect(useFontScale().scale.value).toBe("large");
  });

  it("存档是非法值时回退到 normal，而不是把脏值写进样式", () => {
    localStorage.setItem(STORAGE_KEY, "巨大");
    initFontScale();
    expect(rootFontSize()).toBe("100%");
    expect(useFontScale().scale.value).toBe("normal");
  });

  it("setScale 同时改根字号与存档", () => {
    initFontScale();
    useFontScale().setScale("small");
    expect(rootFontSize()).toBe("90%");
    expect(localStorage.getItem(STORAGE_KEY)).toBe("small");
  });

  it("别的窗口改了字号时跟着变（storage 事件）", () => {
    initFontScale();
    fireStorage(STORAGE_KEY, "large");
    expect(rootFontSize()).toBe("115%");
    expect(useFontScale().scale.value).toBe("large");
  });

  it("别人的 key 不理会", () => {
    initFontScale();
    useFontScale().setScale("small");
    fireStorage("kitova.theme", "dark");
    expect(rootFontSize()).toBe("90%");
  });

  it("别的窗口清掉了存档 → 回到 normal", () => {
    initFontScale();
    useFontScale().setScale("large");
    fireStorage(STORAGE_KEY, null);
    expect(rootFontSize()).toBe("100%");
  });
});
