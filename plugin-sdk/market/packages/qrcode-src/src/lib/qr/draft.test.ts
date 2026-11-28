import { describe, expect, it } from "vitest";
import type { QrDraft } from "../../types/qrcode";
import {
  LOGO_PERSIST_LIMIT,
  QR_DRAFT_KEY,
  clearDraft,
  dataUrlBytes,
  defaultDraft,
  defaultStyle,
  loadDraft,
  sanitizeDraft,
  saveDraft,
  serializeDraft,
  type DraftStorage,
} from "./draft";

/** 可注入的假存储：能模拟读失败 / 配额失败，并记录写入内容 */
class MemoryStorage implements DraftStorage {
  data = new Map<string, string>();
  failRead = false;
  failWrite = false;

  getItem(key: string): string | null {
    if (this.failRead) throw new Error("storage blocked");
    return this.data.get(key) ?? null;
  }

  setItem(key: string, value: string): void {
    if (this.failWrite) throw new Error("QuotaExceededError");
    this.data.set(key, value);
  }

  removeItem(key: string): void {
    this.data.delete(key);
  }
}

const LOGO = { dataUrl: "data:image/png;base64,AAAA", name: "logo.png", ratio: 15 };

function draftWith(patch: Partial<QrDraft> = {}): QrDraft {
  return { ...defaultDraft(), ...patch };
}

describe("默认草稿", () => {
  it("默认是文本 / 1024px / 4 模块边距", () => {
    const draft = defaultDraft();
    expect(draft.version).toBe(1);
    expect(draft.tab).toBe("generate");
    expect(draft.type).toBe("text");
    expect(draft.fields).toEqual({ content: "" });
    expect(draft.style).toEqual(defaultStyle());
    expect(draft.logo).toBeNull();
  });
});

describe("读取", () => {
  it("没有存储 / 没有数据时返回默认值且不标 found", () => {
    expect(loadDraft(null).found).toBe(false);
    expect(loadDraft(new MemoryStorage()).found).toBe(false);
    expect(loadDraft(new MemoryStorage()).notices).toEqual([]);
  });

  it("坏 JSON 不阻塞：回默认值并提示", () => {
    const storage = new MemoryStorage();
    storage.data.set(QR_DRAFT_KEY, "{not json");
    const loaded = loadDraft(storage);
    expect(loaded.found).toBe(false);
    expect(loaded.draft).toEqual(defaultDraft());
    expect(loaded.notices.join("")).toContain("损坏");
  });

  it("读存储抛错时同样回默认值", () => {
    const storage = new MemoryStorage();
    storage.failRead = true;
    const loaded = loadDraft(storage);
    expect(loaded.found).toBe(false);
    expect(loaded.notices.join("")).toContain("读取失败");
  });

  it("版本不兼容时重置", () => {
    const storage = new MemoryStorage();
    storage.data.set(QR_DRAFT_KEY, JSON.stringify({ version: 0, type: "wifi" }));
    const loaded = loadDraft(storage);
    expect(loaded.found).toBe(true);
    expect(loaded.draft).toEqual(defaultDraft());
    expect(loaded.notices.join("")).toContain("版本不兼容");
  });
});

describe("迁移与校验", () => {
  it("未知类型降级为文本，保留合法字段", () => {
    const { draft, notices } = sanitizeDraft({
      version: 1,
      tab: "generate",
      type: "otp",
      fields: { content: "hi", secret: "x" },
      style: defaultStyle(),
      logo: null,
    });
    expect(draft.type).toBe("text");
    expect(draft.fields).toEqual({ content: "hi" });
    expect(notices.join("")).toContain("类型无法识别");
  });

  it("样式越界被夹回合法区间", () => {
    const { draft } = sanitizeDraft({
      version: 1,
      type: "text",
      fields: { content: "" },
      style: { fg: "red", bg: "#fff", dot: "weird", eye: "weird", margin: 99, size: 10 },
      logo: null,
    });
    expect(draft.style).toEqual({
      fg: "#000000",
      bg: "#FFFFFF",
      dot: "square",
      eye: "square",
      margin: 8,
      size: 128,
    });
  });

  it("字段白名单：丢掉多出来的键，补齐缺失的键", () => {
    const { draft } = sanitizeDraft({
      version: 1,
      type: "wifi",
      fields: { ssid: "Office", security: "bogus", extra: "x" },
      style: defaultStyle(),
      logo: null,
    });
    expect(draft.fields.ssid).toBe("Office");
    expect(draft.fields.security).toBe("WPA");
    expect(draft.fields).not.toHaveProperty("extra");
    expect(draft.fields.password).toBe("");
  });

  it("Logo 比例夹到 5–25", () => {
    const low = sanitizeDraft({ ...draftWith(), logo: { ...LOGO, ratio: 1 } }).draft;
    const high = sanitizeDraft({ ...draftWith(), logo: { ...LOGO, ratio: 99 } }).draft;
    expect(low.logo?.ratio).toBe(5);
    expect(high.logo?.ratio).toBe(25);
  });

  it("不支持格式 / 超 512KB 的 Logo 被丢弃并提示", () => {
    const svgLogo = sanitizeDraft({
      ...draftWith(),
      logo: { dataUrl: "data:image/svg+xml;base64,AAAA", name: "x", ratio: 15 },
    });
    expect(svgLogo.draft.logo).toBeNull();
    expect(svgLogo.notices.join("")).toContain("格式不支持");

    // 720k 个 base64 字符 ≈ 540KB 原始字节，超过 512KB 上限
    const big = `data:image/png;base64,${"A".repeat(720_000)}`;
    expect(dataUrlBytes(big)).toBeGreaterThan(LOGO_PERSIST_LIMIT);
    const bigResult = sanitizeDraft({
      ...draftWith(),
      logo: { dataUrl: big, name: "big", ratio: 15 },
    });
    expect(bigResult.draft.logo).toBeNull();
    expect(bigResult.notices.join("")).toContain("512KB");
    expect(
      serializeDraft({ ...draftWith(), logo: { dataUrl: big, name: "big", ratio: 15 } }).length,
    ).toBeLessThan(10_000);
  });
});

describe("保存", () => {
  it("保存后能读回（含 Logo）", () => {
    const storage = new MemoryStorage();
    const draft = draftWith({
      type: "wifi",
      fields: { ssid: "Office", security: "WPA", password: "12345678", hidden: true },
      logo: LOGO,
    });
    const saved = saveDraft(draft, storage);
    expect(saved.ok).toBe(true);
    const loaded = loadDraft(storage);
    expect(loaded.found).toBe(true);
    expect(loaded.draft.type).toBe("wifi");
    expect(loaded.draft.fields).toEqual(draft.fields);
    expect(loaded.draft.logo).toEqual(LOGO);
    expect(loaded.notices).toEqual([]);
  });

  it("超过 512KB 的 Logo 不落盘，但其余字段仍保存", () => {
    const storage = new MemoryStorage();
    const big = `data:image/png;base64,${"A".repeat(720_000)}`;
    const saved = saveDraft(draftWith({ logo: { dataUrl: big, name: "big", ratio: 15 } }), storage);
    expect(saved.ok).toBe(true);
    expect(saved.notices.join("")).toContain("512KB");
    const stored = storage.data.get(QR_DRAFT_KEY) ?? "";
    expect(stored).not.toContain(big);
    expect(loadDraft(storage).draft.logo).toBeNull();
  });

  it("配额失败返回 ok=false，不抛", () => {
    const storage = new MemoryStorage();
    storage.failWrite = true;
    const saved = saveDraft(draftWith(), storage);
    expect(saved.ok).toBe(false);
    expect(saved.notices.join("")).toContain("保存失败");
  });

  it("无存储时返回失败", () => {
    expect(saveDraft(draftWith(), null).ok).toBe(false);
  });

  it("clearDraft 删除键", () => {
    const storage = new MemoryStorage();
    saveDraft(draftWith(), storage);
    expect(storage.data.has(QR_DRAFT_KEY)).toBe(true);
    clearDraft(storage);
    expect(storage.data.has(QR_DRAFT_KEY)).toBe(false);
  });
});

describe("dataUrlBytes", () => {
  it("估算 base64 原始字节数", () => {
    expect(dataUrlBytes("data:image/png;base64,AAAA")).toBe(3);
    expect(dataUrlBytes("data:image/png;base64,AAA=")).toBe(2);
    expect(dataUrlBytes("data:image/png;base64,AA==")).toBe(1);
    expect(dataUrlBytes("not-a-data-url")).toBe(0);
  });
});
