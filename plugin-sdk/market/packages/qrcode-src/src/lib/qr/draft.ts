import type { QrDraft, QrLogo, QrPayloadType, QrStyle, QrTab } from "../../types/qrcode";
import { QR_DRAFT_VERSION } from "../../types/qrcode";
import { isValidHexColor } from "./capacity";
import { isPayloadType, normalizeFields } from "./payload";
import { LOGO_DATA_URL_RE } from "./render";

/**
 * 草稿持久化：localStorage `kt.qrcode.draft.v1`。
 *
 * 三条不能让步的规则（docs/modules/qrcode.md）：
 * 1. **坏草稿不阻塞窗口**：解析 / 迁移失败一律回默认值，只留一句提示；
 * 2. **Logo > 512KB 不持久化**：base64 撑爆 5MB 配额，整份草稿会一起写失败；
 * 3. **写失败静默降级**：`QuotaExceededError` 不该让用户正在做的事中断。
 */

export const QR_DRAFT_KEY = "kt.qrcode.draft.v1";

/** Logo 持久化上限：超过就不写进草稿，只保留当前会话 */
export const LOGO_PERSIST_LIMIT = 512 * 1024;

const TABS: QrTab[] = ["generate", "decode", "history"];
const DEFAULT_FG = "#000000";
const DEFAULT_BG = "#FFFFFF";

/** 只依赖三个方法的存储接口（测试可注入） */
export interface DraftStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

/** 一次读取的结果 */
export interface LoadedDraft {
  draft: QrDraft;
  /** 降级 / 迁移说明（展示一次后即可丢弃） */
  notices: string[];
  /** 是否真的读到了一份草稿 */
  found: boolean;
}

/** 样式默认值（与 设计文档的默认一致） */
export function defaultStyle(): QrStyle {
  return { fg: DEFAULT_FG, bg: DEFAULT_BG, dot: "square", eye: "square", margin: 4, size: 1024 };
}

/** 新建草稿 */
export function defaultDraft(): QrDraft {
  return {
    version: QR_DRAFT_VERSION,
    tab: "generate",
    type: "text",
    fields: normalizeFields("text", null),
    style: defaultStyle(),
    logo: null,
  };
}

function clampNumber(value: unknown, min: number, max: number, fallback: number): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.min(Math.max(value, min), max);
}

/** data URL 的字节数估算（base64 → 原始字节） */
export function dataUrlBytes(dataUrl: string): number {
  const comma = dataUrl.indexOf(",");
  if (comma < 0) return 0;
  const payload = dataUrl.slice(comma + 1).replace(/\s+/g, "");
  const padding = payload.endsWith("==") ? 2 : payload.endsWith("=") ? 1 : 0;
  return Math.max(0, Math.floor((payload.length * 3) / 4) - padding);
}

function sanitizeStyle(value: unknown): QrStyle {
  const base = defaultStyle();
  if (!value || typeof value !== "object") return base;
  const raw = value as Record<string, unknown>;
  const dot = raw.dot === "rounded" || raw.dot === "dot" ? raw.dot : "square";
  const eye = raw.eye === "rounded" ? "rounded" : "square";
  return {
    fg: typeof raw.fg === "string" && isValidHexColor(raw.fg) ? raw.fg : base.fg,
    bg: typeof raw.bg === "string" && isValidHexColor(raw.bg) ? raw.bg : base.bg,
    dot,
    eye,
    margin: Math.round(clampNumber(raw.margin, 0, 8, base.margin)),
    size: Math.round(clampNumber(raw.size, 128, 4096, base.size)),
  };
}

function sanitizeLogo(value: unknown): { logo: QrLogo | null; notices: string[] } {
  if (!value || typeof value !== "object") return { logo: null, notices: [] };
  const raw = value as Record<string, unknown>;
  const dataUrl = typeof raw.dataUrl === "string" ? raw.dataUrl : "";
  if (!dataUrl) return { logo: null, notices: [] };
  if (!LOGO_DATA_URL_RE.test(dataUrl)) {
    return { logo: null, notices: ["草稿里的 Logo 格式不支持，已丢弃"] };
  }
  if (dataUrlBytes(dataUrl) > LOGO_PERSIST_LIMIT) {
    return { logo: null, notices: ["Logo 超过 512KB，未随草稿保存（重开窗口后需重新上传）"] };
  }
  const ratio = Math.round(clampNumber(raw.ratio, 5, 25, 15));
  const name = typeof raw.name === "string" && raw.name ? raw.name : "logo";
  return { logo: { dataUrl, name, ratio }, notices: [] };
}

/**
 * 校验并迁移一份草稿。
 *
 * 未知 `version`（未来版本 / 旧版本 / 手改坏了）一律回默认 —— 宁可从空白开始，
 * 也不要让一份读不懂的数据卡住整个窗口。
 */
export function sanitizeDraft(value: unknown): { draft: QrDraft; notices: string[] } {
  const notices: string[] = [];
  const fallback = defaultDraft();
  if (!value || typeof value !== "object") {
    return { draft: fallback, notices: ["草稿内容为空，已使用默认值"] };
  }
  const raw = value as Record<string, unknown>;
  if (raw.version !== QR_DRAFT_VERSION) {
    return { draft: fallback, notices: ["草稿版本不兼容，已重置"] };
  }

  const tab = TABS.includes(raw.tab as QrTab) ? (raw.tab as QrTab) : "generate";
  const type: QrPayloadType =
    typeof raw.type === "string" && isPayloadType(raw.type) ? raw.type : "text";
  if (typeof raw.type === "string" && !isPayloadType(raw.type)) {
    notices.push("草稿里的内容类型无法识别，已降级为文本");
  }

  const fields = normalizeFields(type, (raw.fields as Record<string, unknown> | null) ?? null);
  const style = sanitizeStyle(raw.style);
  const logoResult = sanitizeLogo(raw.logo);
  notices.push(...logoResult.notices);

  return {
    draft: { version: QR_DRAFT_VERSION, tab, type, fields, style, logo: logoResult.logo },
    notices,
  };
}

/** 序列化（Logo 超限时按规则剔除；结果永远可被 `sanitizeDraft` 读回） */
export function serializeDraft(draft: QrDraft): string {
  return JSON.stringify(sanitizeDraft(draft).draft);
}

/** 当前浏览器的 localStorage；不可用返回 null（隐私模式 / 被禁用） */
export function draftStorage(): DraftStorage | null {
  try {
    if (typeof window === "undefined" || !window.localStorage) return null;
    const storage = window.localStorage;
    if (typeof storage.getItem !== "function" || typeof storage.setItem !== "function") return null;
    return storage;
  } catch {
    return null;
  }
}

/** 读取草稿；任何异常都回默认值，不抛 */
export function loadDraft(storage: DraftStorage | null = draftStorage()): LoadedDraft {
  if (!storage) return { draft: defaultDraft(), notices: [], found: false };
  let raw: string | null = null;
  try {
    raw = storage.getItem(QR_DRAFT_KEY);
  } catch {
    return { draft: defaultDraft(), notices: ["草稿读取失败，已使用默认值"], found: false };
  }
  if (!raw) return { draft: defaultDraft(), notices: [], found: false };

  let parsed: unknown;
  try {
    parsed = JSON.parse(raw) as unknown;
  } catch {
    return { draft: defaultDraft(), notices: ["草稿内容损坏，已重置"], found: false };
  }
  const { draft, notices } = sanitizeDraft(parsed);
  return { draft, notices, found: true };
}

/** 保存草稿；配额异常 / 无存储时返回失败但不抛 */
export function saveDraft(
  draft: QrDraft,
  storage: DraftStorage | null = draftStorage(),
): { ok: boolean; notices: string[] } {
  const { draft: clean, notices } = sanitizeDraft(draft);
  if (!storage) {
    return { ok: false, notices: [...notices, "当前环境无法保存草稿"] };
  }
  try {
    storage.setItem(QR_DRAFT_KEY, JSON.stringify(clean));
    return { ok: true, notices };
  } catch {
    return { ok: false, notices: [...notices, "草稿保存失败（存储已满或被禁用）"] };
  }
}

/** 删除草稿（保存为坏数据时用不到，留给「重置」入口） */
export function clearDraft(storage: DraftStorage | null = draftStorage()): void {
  if (!storage) return;
  try {
    storage.removeItem(QR_DRAFT_KEY);
  } catch {
    /* 删不掉也不影响使用：下次读到的仍是旧草稿，用户可继续输入覆盖 */
  }
}
