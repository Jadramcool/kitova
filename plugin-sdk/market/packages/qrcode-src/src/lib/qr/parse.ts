import type { QrPayloadType } from "../../types/qrcode";

/**
 * 识别结果的结构化解析（纯函数）。
 *
 * 三条硬规则（docs/modules/qrcode.md）：
 * 1. **永远保留原始字符串** —— 结构化只是附加视图，不是替代品；
 * 2. 字段缺失 / 解析失败 → 降级为「文本」，并说明「看起来像 X 码，但字段不完整」；
 * 3. 容错：大小写不敏感、`WIFI:` 字段顺序任意、vCard 行尾 `\r\n` / `\n` 都认。
 *
 * `reuse` 字段是「识别结果 → 生成器回填」的纯数据：由解析器直接给出目标类型与
 * 表单字段，历史复用与结果卡片的「改一改再生成」共用同一份映射。
 */

/** 识别出的内容类别（比生成侧多两类只读内容） */
export type ParsedKind =
  "url" | "wifi" | "vcard" | "email" | "sms" | "tel" | "geo" | "vevent" | "otp" | "text";

/** 结果卡片上的一个字段 */
export interface ParsedField {
  key: string;
  label: string;
  value: string;
  /** 密码类字段：默认打码，用户点「显示」才展开 */
  secret?: boolean;
}

/** 回填生成器的目标（无法还原时为 null） */
export interface ParsedReuse {
  type: QrPayloadType;
  fields: Record<string, string | boolean>;
}

/** 一条结构化结果 */
export interface ParsedPayload {
  kind: ParsedKind;
  label: string;
  fields: ParsedField[];
  /** 解析说明 / 降级原因（卡片上的灰字） */
  notes: string[];
  reuse: ParsedReuse | null;
  /** 原始字符串（永远保留） */
  raw: string;
}

/** 类别标签 */
export const PARSED_KIND_LABEL: Record<ParsedKind, string> = {
  url: "网址",
  wifi: "WiFi",
  vcard: "名片",
  email: "邮件",
  sms: "短信",
  tel: "电话",
  geo: "位置",
  vevent: "日历",
  otp: "动态口令",
  text: "文本",
};

/** URL 解析结果（卡片展示用） */
export interface UrlParts {
  scheme: string;
  host: string;
  path: string;
}

const SCHEME_RE = /^[a-z][a-z0-9+.-]*:/i;

/** 安全 decode：畸形百分号编码不该让整条结果消失 */
function decode(value: string): string {
  try {
    return decodeURIComponent(value.replace(/\+/g, "%20"));
  } catch {
    return value;
  }
}

/** 按分隔符切分，但跳过被反斜杠转义的字符 */
function splitEscaped(input: string, separator: string): string[] {
  const out: string[] = [];
  let current = "";
  for (let i = 0; i < input.length; i += 1) {
    const ch = input[i];
    if (ch === "\\" && i + 1 < input.length) {
      current += ch + input[i + 1];
      i += 1;
    } else if (ch === separator) {
      out.push(current);
      current = "";
    } else {
      current += ch;
    }
  }
  out.push(current);
  return out;
}

/** 去掉反斜杠转义（WiFi / vCard 共用：`\;` → `;`） */
function unescapeBackslash(value: string): string {
  return value.replace(/\\([\s\S])/g, "$1");
}

/** 文本结果（也是所有降级分支的落点） */
function textResult(raw: string, notes: string[] = []): ParsedPayload {
  return {
    kind: "text",
    label: PARSED_KIND_LABEL.text,
    fields: [{ key: "text", label: "内容", value: raw }],
    notes,
    reuse: { type: "text", fields: { content: raw } },
    raw,
  };
}

/** 识别到了前缀但字段不完整：降级为文本，保留原因 */
function degraded(raw: string, kindLabel: string): ParsedPayload {
  return textResult(raw, [`看起来像${kindLabel}码，但字段不完整`]);
}

// ---------------------------------------------------------------------------
// URL
// ---------------------------------------------------------------------------

/** 拆出 scheme / host / path（失败返回 null，不抛） */
export function urlParts(raw: string): UrlParts | null {
  try {
    const url = new URL(raw);
    return {
      scheme: url.protocol.replace(/:$/, ""),
      host: url.host,
      path: `${url.pathname}${url.search}` || "/",
    };
  } catch {
    return null;
  }
}

function urlResult(raw: string): ParsedPayload {
  const parts = urlParts(raw);
  if (!parts) return degraded(raw, "网址");
  return {
    kind: "url",
    label: PARSED_KIND_LABEL.url,
    fields: [
      { key: "host", label: "域名", value: parts.host },
      { key: "path", label: "路径", value: parts.path },
      { key: "scheme", label: "协议", value: parts.scheme },
    ],
    notes: [],
    reuse: { type: "url", fields: { url: raw, title: "" } },
    raw,
  };
}

// ---------------------------------------------------------------------------
// WiFi
// ---------------------------------------------------------------------------

/** WiFi 解析结果 */
export interface WifiParts {
  ssid: string;
  security: string;
  password: string;
  hidden: boolean;
}

/**
 * 解析 `WIFI:T:WPA;S:ssid;P:password;H:true;;`。
 *
 * 字段顺序任意、键大小写不敏感；值里的 `\;` 先切成段再还原，
 * 否则 SSID 里的分号会把一条记录劈成两半。
 */
export function parseWifi(raw: string): WifiParts | null {
  const colon = raw.indexOf(":");
  if (colon < 0) return null;
  const body = raw.slice(colon + 1);
  const map = new Map<string, string>();
  for (const segment of splitEscaped(body, ";")) {
    const idx = segment.indexOf(":");
    if (idx < 0) continue;
    const key = segment.slice(0, idx).trim().toUpperCase();
    const value = unescapeBackslash(segment.slice(idx + 1));
    if (key) map.set(key, value);
  }
  const ssid = (map.get("S") ?? "").trim();
  if (!ssid) return null;
  const securityRaw = (map.get("T") ?? "nopass").trim();
  const upper = securityRaw.toUpperCase();
  const security =
    upper === "NOPASS" ? "nopass" : upper === "WEP" ? "WEP" : upper === "WPA" ? "WPA" : securityRaw;
  return {
    ssid,
    security,
    password: map.get("P") ?? "",
    hidden: (map.get("H") ?? "").trim().toLowerCase() === "true",
  };
}

function wifiResult(raw: string, parts: WifiParts): ParsedPayload {
  const securityLabel =
    parts.security === "nopass"
      ? "开放（无密码）"
      : parts.security === "WPA"
        ? "WPA / WPA2"
        : parts.security === "WEP"
          ? "WEP"
          : parts.security;
  const fields: ParsedField[] = [
    { key: "ssid", label: "网络名称", value: parts.ssid },
    { key: "security", label: "加密方式", value: securityLabel },
  ];
  if (parts.security !== "nopass") {
    fields.push({ key: "password", label: "密码", value: parts.password, secret: true });
  }
  if (parts.hidden) fields.push({ key: "hidden", label: "隐藏网络", value: "是" });
  return {
    kind: "wifi",
    label: PARSED_KIND_LABEL.wifi,
    fields,
    notes: [],
    reuse: {
      type: "wifi",
      fields: {
        ssid: parts.ssid,
        security: parts.security === "nopass" ? "nopass" : parts.security === "WEP" ? "WEP" : "WPA",
        password: parts.password,
        hidden: parts.hidden,
      },
    },
    raw,
  };
}

// ---------------------------------------------------------------------------
// vCard
// ---------------------------------------------------------------------------

interface VCardLine {
  name: string;
  params: string;
  value: string;
  /** 未还原转义的原始值（ADR / N 需要先按 `;` 切分再逐个还原） */
  rawValue: string;
}

function parseVCardLine(line: string): VCardLine | null {
  const colon = line.indexOf(":");
  if (colon < 0) return null;
  const head = line.slice(0, colon);
  const rawValue = line.slice(colon + 1);
  const parts = head.split(";");
  const name = (parts[0] ?? "")
    .replace(/^[^.]*\./, "")
    .trim()
    .toUpperCase();
  if (!name) return null;
  return {
    name,
    params: parts.slice(1).join(";").toUpperCase(),
    value: unescapeBackslash(rawValue),
    rawValue,
  };
}

/** 把 vCard 折叠行（以空格/Tab 开头的续行）拼回逻辑行 */
function vcardLines(text: string): string[] {
  const out: string[] = [];
  for (const line of text.split(/\r\n|\n|\r/)) {
    if (/^[ \t]/.test(line) && out.length > 0) out[out.length - 1] += line.slice(1);
    else if (line.trim()) out.push(line.trim());
  }
  return out;
}

/** vCard 解析结果 */
export interface VcardParts {
  name: string;
  company: string;
  department: string;
  title: string;
  cell: string;
  phone: string;
  email: string;
  url: string;
  address: string;
  note: string;
}

/** 解析 vCard 3.0（大小写不敏感，容忍缺字段） */
export function parseVcard(raw: string): VcardParts | null {
  const lines = vcardLines(raw)
    .map(parseVCardLine)
    .filter((line): line is VCardLine => line !== null);
  if (lines.length === 0) return null;

  let fn = "";
  let n = "";
  let company = "";
  let department = "";
  let title = "";
  let cell = "";
  let phone = "";
  let email = "";
  let url = "";
  let address = "";
  let note = "";

  for (const line of lines) {
    switch (line.name) {
      case "FN":
        fn = line.value;
        break;
      case "N": {
        // 结构：family;given;additional;prefix;suffix —— 显示名优先用 given + family
        const parts = splitEscaped(line.rawValue, ";").map(unescapeBackslash);
        const given = (parts[1] ?? "").trim();
        const family = (parts[0] ?? "").trim();
        n = [given, family].filter(Boolean).join(" ");
        break;
      }
      case "ORG": {
        const parts = splitEscaped(line.rawValue, ";").map(unescapeBackslash);
        company = (parts[0] ?? "").trim();
        department = (parts[1] ?? "").trim();
        break;
      }
      case "TITLE":
        title = line.value;
        break;
      case "TEL":
        if (line.params.includes("CELL")) cell = line.value;
        else if (!phone) phone = line.value;
        break;
      case "EMAIL":
        email = line.value;
        break;
      case "URL":
        url = line.value;
        break;
      case "ADR": {
        // 结构：pobox;extended;street;city;state;zip;country
        const parts = splitEscaped(line.rawValue, ";").map(unescapeBackslash);
        address = parts
          .slice(2)
          .map((part) => part.trim())
          .filter(Boolean)
          .join(" ");
        break;
      }
      case "NOTE":
        note = line.value;
        break;
      default:
        break;
    }
  }

  const name = fn || n;
  if (!name) return null;
  return { name, company, department, title, cell, phone, email, url, address, note };
}

function vcardResult(raw: string, parts: VcardParts): ParsedPayload {
  const fields: ParsedField[] = [{ key: "name", label: "姓名", value: parts.name }];
  if (parts.company) fields.push({ key: "company", label: "公司", value: parts.company });
  if (parts.department) fields.push({ key: "department", label: "部门", value: parts.department });
  if (parts.title) fields.push({ key: "title", label: "职位", value: parts.title });
  if (parts.cell) fields.push({ key: "cell", label: "手机", value: parts.cell });
  if (parts.phone) fields.push({ key: "phone", label: "电话", value: parts.phone });
  if (parts.email) fields.push({ key: "email", label: "邮箱", value: parts.email });
  if (parts.url) fields.push({ key: "url", label: "网址", value: parts.url });
  if (parts.address) fields.push({ key: "address", label: "地址", value: parts.address });
  if (parts.note) fields.push({ key: "note", label: "备注", value: parts.note });
  return {
    kind: "vcard",
    label: PARSED_KIND_LABEL.vcard,
    fields,
    notes: [],
    reuse: {
      type: "vcard",
      fields: {
        name: parts.name,
        company: parts.company,
        title: parts.title,
        phone: parts.cell,
        tel: parts.phone,
        email: parts.email,
        url: parts.url,
        address: parts.address,
        note: parts.note,
      },
    },
    raw,
  };
}

// ---------------------------------------------------------------------------
// mailto / SMSTO / tel / geo
// ---------------------------------------------------------------------------

/** 邮件解析结果 */
export interface MailParts {
  to: string;
  subject: string;
  body: string;
}

/** 解析 `mailto:`（查询串支持 subject / body） */
export function parseMailto(raw: string): MailParts | null {
  const rest = raw.slice(raw.indexOf(":") + 1);
  const queryAt = rest.indexOf("?");
  const addressPart = queryAt >= 0 ? rest.slice(0, queryAt) : rest;
  const queryPart = queryAt >= 0 ? rest.slice(queryAt + 1) : "";
  const to = decode(addressPart).trim();
  if (!to) return null;
  let subject = "";
  let body = "";
  for (const pair of queryPart.split("&")) {
    if (!pair) continue;
    const eq = pair.indexOf("=");
    const key = (eq >= 0 ? pair.slice(0, eq) : pair).toLowerCase();
    const value = eq >= 0 ? pair.slice(eq + 1) : "";
    if (key === "subject") subject = decode(value);
    else if (key === "body") body = decode(value);
  }
  return { to, subject, body };
}

function mailResult(raw: string, parts: MailParts): ParsedPayload {
  const fields: ParsedField[] = [{ key: "to", label: "收件人", value: parts.to }];
  if (parts.subject) fields.push({ key: "subject", label: "主题", value: parts.subject });
  if (parts.body) fields.push({ key: "body", label: "正文", value: parts.body });
  return {
    kind: "email",
    label: PARSED_KIND_LABEL.email,
    fields,
    notes: [],
    reuse: { type: "email", fields: { to: parts.to, subject: parts.subject, body: parts.body } },
    raw,
  };
}

/** 短信解析结果 */
export interface SmsParts {
  number: string;
  body: string;
}

/** 解析 `SMSTO:` 与 `sms:` 两种写法 */
export function parseSms(raw: string): SmsParts | null {
  const colon = raw.indexOf(":");
  if (colon < 0) return null;
  const scheme = raw.slice(0, colon).toLowerCase();
  const rest = raw.slice(colon + 1);
  if (scheme === "smsto") {
    const idx = rest.indexOf(":");
    const number = (idx >= 0 ? rest.slice(0, idx) : rest).trim();
    if (!number) return null;
    return { number, body: idx >= 0 ? rest.slice(idx + 1) : "" };
  }
  // sms:+86138...:body 或 sms:+86138...?body=...
  const queryAt = rest.indexOf("?");
  if (queryAt >= 0) {
    const number = rest.slice(0, queryAt).trim();
    if (!number) return null;
    let body = "";
    for (const pair of rest.slice(queryAt + 1).split("&")) {
      const eq = pair.indexOf("=");
      if (eq < 0) continue;
      if (pair.slice(0, eq).toLowerCase() === "body") body = decode(pair.slice(eq + 1));
    }
    return { number, body };
  }
  const idx = rest.indexOf(":");
  const number = (idx >= 0 ? rest.slice(0, idx) : rest).trim();
  if (!number) return null;
  return { number, body: idx >= 0 ? rest.slice(idx + 1) : "" };
}

function smsResult(raw: string, parts: SmsParts): ParsedPayload {
  const fields: ParsedField[] = [{ key: "number", label: "号码", value: parts.number }];
  if (parts.body) fields.push({ key: "body", label: "内容", value: parts.body });
  return {
    kind: "sms",
    label: PARSED_KIND_LABEL.sms,
    fields,
    notes: ["iOS 相机可能只识别号码、不预填正文"],
    reuse: { type: "sms", fields: { number: parts.number, body: parts.body } },
    raw,
  };
}

function telResult(raw: string): ParsedPayload | null {
  const number = raw.slice(raw.indexOf(":") + 1).trim();
  if (!number) return null;
  return {
    kind: "tel",
    label: PARSED_KIND_LABEL.tel,
    fields: [{ key: "number", label: "号码", value: number }],
    notes: [],
    reuse: { type: "tel", fields: { number } },
    raw,
  };
}

/** 地理坐标解析结果 */
export interface GeoParts {
  lat: number;
  lng: number;
  zoom: string;
}

/** 解析 `geo:lat,lng`（可带 `?z=`） */
export function parseGeo(raw: string): GeoParts | null {
  const rest = raw.slice(raw.indexOf(":") + 1);
  const queryAt = rest.indexOf("?");
  const coordsPart = queryAt >= 0 ? rest.slice(0, queryAt) : rest;
  const queryPart = queryAt >= 0 ? rest.slice(queryAt + 1) : "";
  const parts = coordsPart.split(",");
  if (parts.length < 2) return null;
  const lat = Number(parts[0].trim());
  const lng = Number(parts[1].trim());
  if (!Number.isFinite(lat) || !Number.isFinite(lng)) return null;
  if (lat < -90 || lat > 90 || lng < -180 || lng > 180) return null;
  let zoom = "";
  for (const pair of queryPart.split("&")) {
    const eq = pair.indexOf("=");
    if (eq < 0) continue;
    if (pair.slice(0, eq).toLowerCase() === "z") zoom = pair.slice(eq + 1);
  }
  return { lat, lng, zoom };
}

function geoResult(raw: string, parts: GeoParts): ParsedPayload {
  const lat = parts.lat.toFixed(6);
  const lng = parts.lng.toFixed(6);
  return {
    kind: "geo",
    label: PARSED_KIND_LABEL.geo,
    fields: [
      { key: "lat", label: "纬度", value: lat },
      { key: "lng", label: "经度", value: lng },
    ],
    notes: [],
    reuse: { type: "geo", fields: { lat, lng } },
    raw,
  };
}

// ---------------------------------------------------------------------------
// 只读类型：日历事件 / OTP
// ---------------------------------------------------------------------------

function veventResult(raw: string): ParsedPayload {
  const lines = vcardLines(raw)
    .map(parseVCardLine)
    .filter((line): line is VCardLine => line !== null);
  const get = (name: string) => lines.find((line) => line.name === name)?.value ?? "";
  const summary = get("SUMMARY");
  const start = get("DTSTART");
  const location = get("LOCATION");
  const fields: ParsedField[] = [];
  if (summary) fields.push({ key: "summary", label: "标题", value: summary });
  if (start) fields.push({ key: "start", label: "开始时间", value: start });
  if (location) fields.push({ key: "location", label: "地点", value: location });
  return {
    kind: "vevent",
    label: PARSED_KIND_LABEL.vevent,
    fields: fields.length ? fields : [{ key: "text", label: "内容", value: raw }],
    notes: ["日历事件为只读内容，暂不支持回填生成器"],
    reuse: null,
    raw,
  };
}

function otpResult(raw: string): ParsedPayload {
  const match = /^otpauth:\/\/([^/]+)\/([^?]*)(?:\?(.*))?$/i.exec(raw);
  const kind = match?.[1] ?? "";
  const label = decode(match?.[2] ?? "");
  const query = match?.[3] ?? "";
  let issuer = "";
  let account = label;
  const colon = label.indexOf(":");
  if (colon >= 0) {
    issuer = label.slice(0, colon).trim();
    account = label.slice(colon + 1).trim();
  }
  for (const pair of query.split("&")) {
    const eq = pair.indexOf("=");
    if (eq < 0) continue;
    if (pair.slice(0, eq).toLowerCase() === "issuer") issuer = decode(pair.slice(eq + 1));
  }
  const fields: ParsedField[] = [];
  if (kind) fields.push({ key: "type", label: "类型", value: kind.toUpperCase() });
  if (issuer) fields.push({ key: "issuer", label: "发行方", value: issuer });
  if (account) fields.push({ key: "account", label: "账号", value: account });
  return {
    kind: "otp",
    label: PARSED_KIND_LABEL.otp,
    fields: fields.length ? fields : [{ key: "text", label: "内容", value: raw }],
    notes: ["密钥已隐藏（避免误泄露），本工具不会自动生成动态口令"],
    reuse: null,
    raw,
  };
}

// ---------------------------------------------------------------------------
// 入口
// ---------------------------------------------------------------------------

/**
 * 解析一条识别结果。
 *
 * 前缀识别一律大小写不敏感；认不出前缀时落到「文本」，并保留原始串。
 */
export function parsePayload(raw: string): ParsedPayload {
  const text = raw.trim();
  if (!text) return textResult(raw, ["内容为空"]);

  const lower = text.toLowerCase();
  if (lower.startsWith("wifi:")) {
    const parts = parseWifi(text);
    return parts ? wifiResult(raw, parts) : degraded(raw, "WiFi");
  }
  if (lower.startsWith("begin:vcard")) {
    const parts = parseVcard(text);
    return parts ? vcardResult(raw, parts) : degraded(raw, "名片");
  }
  if (lower.startsWith("begin:vevent")) return veventResult(raw);
  if (lower.startsWith("mailto:")) {
    const parts = parseMailto(text);
    return parts ? mailResult(raw, parts) : degraded(raw, "邮件");
  }
  if (lower.startsWith("smsto:") || lower.startsWith("sms:")) {
    const parts = parseSms(text);
    return parts ? smsResult(raw, parts) : degraded(raw, "短信");
  }
  if (lower.startsWith("tel:")) {
    const result = telResult(text);
    return result ?? degraded(raw, "电话");
  }
  if (lower.startsWith("geo:")) {
    const parts = parseGeo(text);
    return parts ? geoResult(raw, parts) : degraded(raw, "位置");
  }
  if (lower.startsWith("otpauth:")) return otpResult(text);
  if (/^https?:\/\//i.test(text)) return urlResult(text);

  if (SCHEME_RE.test(text)) {
    const scheme = text.slice(0, text.indexOf(":")).toLowerCase();
    return textResult(raw, [`不支持的协议 ${scheme}:，本工具不会打开它`]);
  }
  return textResult(raw);
}
