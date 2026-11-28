import { beforeEach, describe, expect, it } from "vitest";

import { initDensity, useDensity } from "./useDensity";

const STORAGE_KEY = "kitova.density";

const rootDensity = () => document.documentElement.dataset.density;

/** happy-dom 没有 StorageEvent 构造器，手搓一个够用的 */
function fireStorage(key: string, newValue: string | null) {
  const e = new Event("storage") as Event & { key: string; newValue: string | null };
  e.key = key;
  e.newValue = newValue;
  window.dispatchEvent(e);
}

describe("useDensity", () => {
  beforeEach(() => {
    localStorage.clear();
    delete document.documentElement.dataset.density;
  });

  it("没有存档时用 comfortable", () => {
    initDensity();
    expect(rootDensity()).toBe("comfortable");
    expect(useDensity().density.value).toBe("comfortable");
  });

  it("存档里的值会被恢复", () => {
    localStorage.setItem(STORAGE_KEY, "compact");
    initDensity();
    expect(rootDensity()).toBe("compact");
    expect(useDensity().density.value).toBe("compact");
  });

  it("存档是非法值时回退", () => {
    localStorage.setItem(STORAGE_KEY, "超密");
    initDensity();
    expect(rootDensity()).toBe("comfortable");
  });

  it("setDensity 同时改 data-density 与存档", () => {
    initDensity();
    useDensity().setDensity("compact");
    expect(rootDensity()).toBe("compact");
    expect(localStorage.getItem(STORAGE_KEY)).toBe("compact");
  });

  it("别的窗口改了密度时跟着变", () => {
    initDensity();
    fireStorage(STORAGE_KEY, "compact");
    expect(rootDensity()).toBe("compact");
    expect(useDensity().density.value).toBe("compact");
  });

  it("别的 key 不理会", () => {
    initDensity();
    fireStorage("kitova.fontScale", "large");
    expect(rootDensity()).toBe("comfortable");
  });

  it("密度与字号互不干扰：各自只改自己的属性", () => {
    initDensity();
    document.documentElement.style.fontSize = "115%";
    useDensity().setDensity("compact");
    // 改密度不该动字号
    expect(document.documentElement.style.fontSize).toBe("115%");
    expect(rootDensity()).toBe("compact");
  });
});
