import type { QrPayloadType } from "../../types/qrcode";

/**
 * 生成侧纯逻辑：字段定义、校验、载荷拼装。
 *
 * 为什么载荷在**前端**拼：字段校验与字符串格式是产品逻辑，TS 里写一遍就能单测；
 * 宿主只把最终字符串当不透明字节编码（见 docs/modules/qrcode.md）。
 *
 * 本文件不依赖 Vue / Tauri / DOM，唯一的外部依赖是 `TextEncoder`（算 UTF-8 字节数）。
 * 所有格式严格照 docs/modules/qrcode.md，测试逐字断言。
 */

/** 表单字段的控件类型 */
export type QrFieldKind = "text" | "textarea" | "password" | "number" | "switch" | "select";

/** 一个表单字段的声明（`QrGeneratorForm` 按它渲染，不写死每类表单） */
export interface QrFieldSpec {
  key: string;
  label: string;
  kind: QrFieldKind;
  placeholder?: string;
  hint?: string;
  options?: { value: string; label: string }[];
  /** 多行文本的行数 */
  rows?: number;
  /** 数字输入的上下限（仅 UI 提示，真正校验在 buildPayload） */
  min?: number;
  max?: number;
  step?: number;
}

/** 类型 tab 的元信息（tab 用文字，不造图标 —— 见 docs/modules/qrcode.md） */
export const PAYLOAD_TYPES: { value: QrPayloadType; label: string; hint: string }[] = [
  { value: "text", label: "文本", hint: "任意 UTF-8 文本，扫码后原样显示" },
  { value: "url", label: "网址", hint: "必须带 http:// 或 https://，生成后不可修改" },
  { value: "wifi", label: "WiFi", hint: "手机相机扫码即可连网，密码不会显示在码面上" },
  { value: "vcard", label: "名片", hint: "通用 vCard 3.0，iOS / Android 扫码均可存联系人" },
  { value: "email", label: "邮件", hint: "扫码后唤起邮件应用，主题与正文可预填" },
  { value: "sms", label: "短信", hint: "Android 支持最好；iOS 相机可能只识别号码" },
  { value: "tel", label: "电话", hint: "扫码后显示号码，由用户决定是否拨号" },
  { value: "geo", label: "位置", hint: "WGS84 坐标，扫码后在地图中定位" },
];

/** 类型 → 中文标签（历史、结果卡片、错误文案共用） */
export const PAYLOAD_LABEL: Record<QrPayloadType, string> = {
  text: "文本",
  url: "网址",
  wifi: "WiFi",
  vcard: "名片",
  email: "邮件",
  sms: "短信",
  tel: "电话",
  geo: "位置",
};

/**
 * 含敏感内容的类型：历史列表要打「含敏感信息」标记。
 *
 * WiFi（密码）与名片（手机 / 邮箱）属于「码面看不出来、但明文落在本机」的内容；
 * 内容不做加密，仅在历史列表中提示风险。
 */
const SENSITIVE_TYPES: QrPayloadType[] = ["wifi", "vcard"];

export function isSensitivePayload(type: string): boolean {
  return (SENSITIVE_TYPES as string[]).includes(type);
}

/** 类型是否合法（历史里的 `payloadType` 是宿主透传的自由字符串） */
export function isPayloadType(value: string): value is QrPayloadType {
  return Object.prototype.hasOwnProperty.call(PAYLOAD_LABEL, value);
}

/** 每类内容的字段声明 */
export const PAYLOAD_FIELDS: Record<QrPayloadType, QrFieldSpec[]> = {
  text: [
    {
      key: "content",
      label: "内容",
      kind: "textarea",
      rows: 5,
      placeholder: "任意文本，支持中文与 emoji",
    },
  ],
  url: [
    {
      key: "url",
      label: "网址",
      kind: "text",
      placeholder: "https://example.com/path",
      hint: "必须以 http:// 或 https:// 开头",
    },
    { key: "title", label: "标题", kind: "text", placeholder: "仅用于历史展示，不写进码里" },
  ],
  wifi: [
    {
      key: "ssid",
      label: "网络名称（SSID）",
      kind: "text",
      placeholder: "Office-5G",
      hint: "最多 32 字节",
    },
    {
      key: "security",
      label: "安全类型",
      kind: "select",
      options: [
        { value: "WPA", label: "WPA / WPA2 / WPA3" },
        { value: "WEP", label: "WEP" },
        { value: "nopass", label: "开放网络（无密码）" },
      ],
    },
    { key: "password", label: "密码", kind: "password", placeholder: "8–63 个字符" },
    { key: "hidden", label: "隐藏网络", kind: "switch" },
  ],
  vcard: [
    {
      key: "name",
      label: "姓名",
      kind: "text",
      placeholder: "必填",
      hint: "扫码后作为联系人显示名",
    },
    { key: "company", label: "公司", kind: "text" },
    { key: "title", label: "职位", kind: "text" },
    { key: "phone", label: "手机", kind: "text", placeholder: "+86 138 0000 0000" },
    { key: "tel", label: "电话", kind: "text" },
    { key: "email", label: "邮箱", kind: "text" },
    { key: "url", label: "网址", kind: "text" },
    { key: "address", label: "地址", kind: "text" },
    { key: "note", label: "备注", kind: "textarea", rows: 2 },
  ],
  email: [
    { key: "to", label: "收件人", kind: "text", placeholder: "someone@example.com" },
    { key: "subject", label: "主题", kind: "text" },
    { key: "body", label: "正文", kind: "textarea", rows: 3 },
  ],
  sms: [
    {
      key: "number",
      label: "号码",
      kind: "text",
      placeholder: "+8613800000000",
      hint: "iOS 相机可能只识别号码、不预填正文",
    },
    { key: "body", label: "内容", kind: "textarea", rows: 3 },
  ],
  tel: [
    {
      key: "number",
      label: "号码",
      kind: "text",
      placeholder: "+8613800000000",
      hint: "可含 +、空格与 -",
    },
  ],
  geo: [
    {
      key: "lat",
      label: "纬度",
      kind: "number",
      placeholder: "39.9042",
      min: -90,
      max: 90,
      step: 0.000001,
    },
    {
      key: "lng",
      label: "经度",
      kind: "number",
      placeholder: "116.4074",
      min: -180,
      max: 180,
      step: 0.000001,
    },
  ],
};

/** 一个校验问题 */
export interface QrIssue {
  level: "error" | "warning";
  message: string;
  /** 关联字段；缺省表示整段内容级问题（显示在表单底部） */
  field?: string;
}

/** `buildPayload` 的结果 */
export interface PayloadBuild {
  type: QrPayloadType;
  /** 最终写进码里的字符串（校验不通过时也尽力给出，便于「原始载荷」预览） */
  text: string;
  /** 有 error 级问题时为 false：不发起编码 */
  ok: boolean;
  issues: QrIssue[];
}

/** 默认字段值（切换类型 / 新建草稿时用） */
export function defaultFields(type: QrPayloadType): Record<string, string | boolean> {
  const out: Record<string, string | boolean> = {};
  for (const spec of PAYLOAD_FIELDS[type]) {
    out[spec.key] =
      spec.kind === "switch"
        ? false
        : spec.kind === "select"
          ? (spec.options?.[0]?.value ?? "")
          : "";
  }
  if (type === "wifi") out.security = "WPA";
  return out;
}

/** 读字符串字段（缺省 = 空串） */
export function fieldText(fields: Record<string, string | boolean>, key: string): string {
  const v = fields[key];
  return typeof v === "string" ? v : "";
}

/** 读布尔字段 */
export function fieldFlag(fields: Record<string, string | boolean>, key: string): boolean {
  return fields[key] === true;
}

/** UTF-8 字节数（SSID 上限、容量提示用；纯 UTF-8，不加 ECI） */
export function utf8Bytes(text: string): number {
  return new TextEncoder().encode(text).length;
}

/** 归一化号码：去掉首尾空白（内部空格 / - 保留，扫码端自己会处理） */
function normalizeNumber(value: string): string {
  return value.trim();
}

/** 号码只允许 `+`、数字、空格、`-`（见设计文档） */
const NUMBER_RE = /^\+?[0-9][0-9\s-]*$/;

/** 邮箱宽松格式：非空、中间有 @、域名里有点 */
const EMAIL_RE = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;

/** WPA：8–63 字符或 64 位十六进制 */
function isValidWpaPassword(password: string): boolean {
  return (password.length >= 8 && password.length <= 63) || /^[0-9a-fA-F]{64}$/.test(password);
}

/** WEP：5/13 个 ASCII 字符或 10/26 位十六进制 */
function isValidWepPassword(password: string): boolean {
  if (/^[0-9a-fA-F]{10}$/.test(password) || /^[0-9a-fA-F]{26}$/.test(password)) return true;
  return password.length === 5 || password.length === 13;
}

/**
 * WiFi 值转义（ZXing 约定）：`\ ; , : "` 前加反斜杠，且**先转义反斜杠本身**。
 *
 * 顺序不能反：先转 `;` 再转 `\` 会把刚加上的转义符再转一遍。
 */
export function escapeWifiValue(value: string): string {
  return value.replace(/([\\;,:"])/g, "\\$1");
}

/**
 * vCard 值转义：`\ ; ,` 与换行。
 *
 * 换行 → 字面量 `\n`（两字符），不是真实换行 —— 后者会截断 vCard 的行结构。
 */
export function escapeVcardValue(value: string): string {
  return value
    .replace(/\\/g, "\\\\")
    .replace(/;/g, "\\;")
    .replace(/,/g, "\\,")
    .replace(/\r\n|\r|\n/g, "\\n");
}

/** 给没有 scheme 的网址补 `https://`（「补全」按钮的直接实现） */
export function withHttps(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(trimmed)) return trimmed;
  return `https://${trimmed.replace(/^\/+/, "")}`;
}

/** 网址是否带 scheme（只认 http / https） */
export function hasHttpScheme(value: string): boolean {
  return /^https?:\/\//i.test(value.trim());
}

/** 坐标格式化：固定 6 位小数（设计文档） */
export function formatCoord(value: number): string {
  return value.toFixed(6);
}

/** 拼二维码内容 + 校验。所有分支都返回**最终字符串**，UI 可直接折叠展示 */
export function buildPayload(
  type: QrPayloadType,
  fields: Record<string, string | boolean>,
): PayloadBuild {
  const issues: QrIssue[] = [];

  const error = (message: string, field?: string) =>
    issues.push({ level: "error", message, field });
  const warn = (message: string, field?: string) =>
    issues.push({ level: "warning", message, field });
  const done = (text: string): PayloadBuild => ({
    type,
    text,
    ok: !issues.some((i) => i.level === "error"),
    issues,
  });

  switch (type) {
    case "text": {
      const content = fieldText(fields, "content");
      if (!content.trim()) error("先填点内容", "content");
      return done(content);
    }

    case "url": {
      const raw = fieldText(fields, "url").trim();
      if (!raw) {
        error("先填一个网址", "url");
        return done("");
      }
      if (!hasHttpScheme(raw)) {
        error("网址需要以 http:// 或 https:// 开头", "url");
      } else {
        const scheme = raw.slice(0, raw.indexOf(":")).toLowerCase();
        if (scheme === "http") warn("这是未加密的 HTTP 链接，注意信息安全", "url");
      }
      if (/\s/.test(raw)) error("网址里不能有空格，请先编码（或用「文本」类型）", "url");
      // 控制字符不在合法 URL 里；只允许可打印 ASCII
      if (/[^\x20-\x7e]/.test(raw)) warn("网址含非 ASCII 字符，部分扫码器可能打不开", "url");
      if (raw.length > 1800) warn("网址较长，部分扫码器可能截断", "url");
      return done(raw);
    }

    case "wifi": {
      const ssid = fieldText(fields, "ssid");
      const security = fieldText(fields, "security") || "WPA";
      const password = fieldText(fields, "password");
      const hidden = fieldFlag(fields, "hidden");

      if (!ssid.trim()) error("先填网络名称（SSID）", "ssid");
      if (utf8Bytes(ssid) > 32) error("SSID 最多 32 字节", "ssid");

      let sec = "WPA";
      if (security === "WEP" || security === "nopass") sec = security;

      if (sec === "WPA") {
        if (!password) warn("没有填密码，扫码后无法自动连接", "password");
        else if (!isValidWpaPassword(password))
          warn("WPA 密码应为 8–63 个字符（或 64 位十六进制）", "password");
      } else if (sec === "WEP") {
        if (!password) warn("没有填密码，扫码后无法自动连接", "password");
        else if (!isValidWepPassword(password))
          warn("WEP 密码应为 5 或 13 个字符（或 10 / 26 位十六进制）", "password");
      } else if (password) {
        warn("开放网络不需要密码，这个密码不会被写进码里", "password");
      }

      let text = `WIFI:T:${sec === "nopass" ? "nopass" : sec};S:${escapeWifiValue(ssid)};`;
      if (sec !== "nopass") text += `P:${escapeWifiValue(password)};`;
      if (hidden) text += "H:true;";
      text += ";";
      return done(text);
    }

    case "vcard": {
      const name = fieldText(fields, "name").trim();
      const company = fieldText(fields, "company").trim();
      const title = fieldText(fields, "title").trim();
      const phone = normalizeNumber(fieldText(fields, "phone"));
      const tel = normalizeNumber(fieldText(fields, "tel"));
      const email = fieldText(fields, "email").trim();
      const url = fieldText(fields, "url").trim();
      const address = fieldText(fields, "address").trim();
      const note = fieldText(fields, "note");

      if (!name) error("姓名不能为空", "name");
      if (email && !EMAIL_RE.test(email)) warn("邮箱格式看起来不对", "email");

      const lines = [
        "BEGIN:VCARD",
        "VERSION:3.0",
        `N:;${escapeVcardValue(name)};;;`,
        `FN:${escapeVcardValue(name)}`,
      ];
      if (company) {
        // 当前表单没有单独的部门字段：公司整体写入第一段，第二段留空
        lines.push(`ORG:${escapeVcardValue(company)};`);
      }
      if (title) lines.push(`TITLE:${escapeVcardValue(title)}`);
      if (phone) lines.push(`TEL;TYPE=CELL:${escapeVcardValue(phone)}`);
      if (tel) lines.push(`TEL;TYPE=WORK:${escapeVcardValue(tel)}`);
      if (email) lines.push(`EMAIL:${escapeVcardValue(email)}`);
      if (url) lines.push(`URL:${escapeVcardValue(url)}`);
      if (address) lines.push(`ADR;TYPE=WORK:;;${escapeVcardValue(address)};;;;`);
      if (note.trim()) lines.push(`NOTE:${escapeVcardValue(note)}`);
      lines.push("END:VCARD");
      return done(lines.join("\r\n"));
    }

    case "email": {
      const to = fieldText(fields, "to").trim();
      const subject = fieldText(fields, "subject").trim();
      const body = fieldText(fields, "body");
      if (!to) error("先填收件人", "to");
      else if (!EMAIL_RE.test(to)) error("邮箱格式不正确", "to");

      const params: string[] = [];
      // 空格必须编码成 %20（不是 +）：部分客户端把 + 当字面量
      if (subject) params.push(`subject=${encodeURIComponent(subject)}`);
      if (body) params.push(`body=${encodeURIComponent(body)}`);
      const text = `mailto:${to}${params.length ? `?${params.join("&")}` : ""}`;
      return done(text);
    }

    case "sms": {
      const number = normalizeNumber(fieldText(fields, "number"));
      const body = fieldText(fields, "body").trim();
      if (!number) error("先填号码", "number");
      else if (!NUMBER_RE.test(number)) error("号码只能包含数字、空格、+ 和 -", "number");
      const text = body ? `SMSTO:${number}:${body}` : `SMSTO:${number}`;
      return done(text);
    }

    case "tel": {
      const number = normalizeNumber(fieldText(fields, "number"));
      if (!number) error("先填号码", "number");
      else if (!NUMBER_RE.test(number)) error("号码只能包含数字、空格、+ 和 -", "number");
      return done(`tel:${number}`);
    }

    case "geo": {
      const latRaw = fieldText(fields, "lat").trim();
      const lngRaw = fieldText(fields, "lng").trim();
      const lat = Number(latRaw);
      const lng = Number(lngRaw);
      if (!latRaw) error("纬度不能为空", "lat");
      else if (!Number.isFinite(lat) || lat < -90 || lat > 90)
        error("纬度需在 -90 ~ 90 之间", "lat");
      if (!lngRaw) error("经度不能为空", "lng");
      else if (!Number.isFinite(lng) || lng < -180 || lng > 180)
        error("经度需在 -180 ~ 180 之间", "lng");
      const text =
        Number.isFinite(lat) && Number.isFinite(lng)
          ? `geo:${formatCoord(lat)},${formatCoord(lng)}`
          : "";
      return done(text);
    }
  }
}

/**
 * 校验一个草稿里的字段是否仍是该类型的已知字段。
 *
 * 用途：草稿可能来自旧版本，多出来的键不该被带进表单（也不会被编码）；
 * 缺失的键补默认值，避免表单控件拿 `undefined` 报错。
 */
export function normalizeFields(
  type: QrPayloadType,
  fields: Record<string, unknown> | null | undefined,
): Record<string, string | boolean> {
  const out = defaultFields(type);
  if (!fields) return out;
  for (const spec of PAYLOAD_FIELDS[type]) {
    const raw = fields[spec.key];
    if (typeof raw === "boolean") out[spec.key] = raw;
    else if (typeof raw === "string") out[spec.key] = raw;
  }
  if (type === "wifi") {
    const security = out.security;
    if (typeof security !== "string" || !["WPA", "WEP", "nopass"].includes(security)) {
      out.security = "WPA";
    }
  }
  return out;
}
