import type { TransformDefinition, TransformId } from "../types";

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  for (let index = 0; index < bytes.length; index += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(index, index + 0x8000));
  }
  return btoa(binary);
}

function base64ToBytes(value: string): Uint8Array {
  const normalized = value
    .trim()
    .replace(/\s+/g, "")
    .replace(/-/g, "+")
    .replace(/_/g, "/");
  const padded = normalized.padEnd(Math.ceil(normalized.length / 4) * 4, "=");
  const binary = atob(padded);
  return Uint8Array.from(binary, (character) => character.charCodeAt(0));
}

export function encodeBase64(text: string): string {
  return bytesToBase64(new TextEncoder().encode(text));
}

export function decodeBase64(text: string): string {
  if (!text.trim()) return "";
  try {
    return new TextDecoder("utf-8", { fatal: false }).decode(base64ToBytes(text));
  } catch {
    throw new Error("输入不是有效的 Base64 文本");
  }
}

function decodeBase64UrlJson(value: string, part: string): unknown {
  try {
    return JSON.parse(decodeBase64(value));
  } catch {
    throw new Error(`JWT ${part}不是有效的 Base64URL JSON`);
  }
}

export function decodeJwt(text: string): string {
  const parts = text.trim().split(".");
  if (parts.length < 2) throw new Error("JWT 至少应包含 Header 和 Payload 两段");
  return JSON.stringify(
    {
      header: decodeBase64UrlJson(parts[0], "Header"),
      payload: decodeBase64UrlJson(parts[1], "Payload"),
      verified: false,
    },
    null,
    2,
  );
}

export function escapeHtml(text: string): string {
  const entities: Record<string, string> = {
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  };
  return text.replace(/[&<>"']/g, (character) => entities[character] ?? character);
}

export function unescapeHtml(text: string): string {
  const named: Record<string, string> = {
    amp: "&",
    lt: "<",
    gt: ">",
    quot: '"',
    apos: "'",
    nbsp: "\u00a0",
  };
  return text.replace(/&(#x[0-9a-f]+|#\d+|amp|lt|gt|quot|apos|nbsp);/gi, (match, key: string) => {
    const lower = key.toLowerCase();
    if (lower.startsWith("#x")) {
      const code = Number.parseInt(lower.slice(2), 16);
      return Number.isFinite(code) ? String.fromCodePoint(code) : match;
    }
    if (lower.startsWith("#")) {
      const code = Number.parseInt(lower.slice(1), 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : match;
    }
    return named[lower] ?? match;
  });
}

export function timestampToDate(text: string): string {
  const value = Number(text.trim());
  if (!Number.isFinite(value)) throw new Error("请输入秒或毫秒时间戳");
  const milliseconds = Math.abs(value) < 1e12 ? value * 1000 : value;
  const date = new Date(milliseconds);
  if (Number.isNaN(date.getTime())) throw new Error("时间戳超出可识别范围");
  const local = new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  }).format(date);
  return [
    `本地时间  ${local}`,
    `UTC 时间   ${date.toISOString()}`,
    `Unix 秒    ${Math.floor(milliseconds / 1000)}`,
    `Unix 毫秒  ${Math.floor(milliseconds)}`,
    `时区       ${Intl.DateTimeFormat().resolvedOptions().timeZone || "系统本地时区"}`,
  ].join("\n");
}

export function dateToTimestamp(text: string): string {
  const source = text.trim();
  if (!source) throw new Error("请输入日期时间");
  const milliseconds = Date.parse(source);
  if (Number.isNaN(milliseconds)) throw new Error("无法识别这个日期，请使用 YYYY-MM-DD HH:mm:ss");
  return [
    `Unix 秒    ${Math.floor(milliseconds / 1000)}`,
    `Unix 毫秒  ${milliseconds}`,
    `ISO 时间   ${new Date(milliseconds).toISOString()}`,
  ].join("\n");
}

export function parseUrl(text: string): string {
  const source = text.trim();
  if (!source) throw new Error("请输入 URL 或查询字符串");
  let url: URL;
  try {
    url = new URL(source.includes("://") ? source : `https://textkit.local/?${source.replace(/^\?/, "")}`);
  } catch {
    throw new Error("无法解析这个 URL");
  }
  return JSON.stringify(
    {
      protocol: url.protocol.replace(":", ""),
      host: url.host,
      origin: url.origin,
      pathname: url.pathname,
      fragment: url.hash.replace(/^#/, ""),
      query: Object.fromEntries(url.searchParams.entries()),
    },
    null,
    2,
  );
}

export function createUuid(): string {
  if (globalThis.crypto?.randomUUID) return globalThis.crypto.randomUUID();
  const bytes = globalThis.crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = [...bytes].map((byte) => byte.toString(16).padStart(2, "0"));
  return `${hex.slice(0, 4).join("")}-${hex.slice(4, 6).join("")}-${hex.slice(6, 8).join("")}-${hex
    .slice(8, 10)
    .join("")}-${hex.slice(10).join("")}`;
}

export async function sha256(text: string): Promise<string> {
  const data = new TextEncoder().encode(text);
  const digest = await globalThis.crypto.subtle.digest("SHA-256", data);
  return [...new Uint8Array(digest)]
    .map((byte) => byte.toString(16).padStart(2, "0"))
    .join("");
}

function wordsOf(text: string): string[] {
  const normalized = text
    .normalize("NFKC")
    .replace(/([\p{Ll}\p{N}])([\p{Lu}])/gu, "$1 $2")
    .replace(/([\p{Lu}]+)([\p{Lu}][\p{Ll}])/gu, "$1 $2");
  return normalized.match(/[\p{L}\p{N}]+/gu) ?? [];
}

function titleCase(word: string): string {
  const characters = [...word];
  return `${characters[0]?.toLocaleUpperCase() ?? ""}${characters
    .slice(1)
    .join("")
    .toLocaleLowerCase()}`;
}

export interface NamingVariant {
  id: "camel" | "pascal" | "snake" | "kebab" | "constant";
  label: string;
  value: string;
}

export function namingVariants(text: string): NamingVariant[] {
  const values = {
    camel: convertCase(text, "camel"),
    snake: convertCase(text, "snake"),
    kebab: convertCase(text, "kebab"),
    constant: convertCase(text, "constant"),
  };
  const words = wordsOf(text);
  const pascal = words.map(titleCase).join("");
  return [
    { id: "camel", label: "小驼峰 camelCase", value: values.camel },
    { id: "pascal", label: "大驼峰 PascalCase", value: pascal },
    { id: "snake", label: "下划线 snake_case", value: values.snake },
    { id: "kebab", label: "短横线 kebab-case", value: values.kebab },
    { id: "constant", label: "全大写常量 CONSTANT_CASE", value: values.constant },
  ];
}

export function convertNaming(text: string): string {
  return namingVariants(text)
    .map(({ label, value }) => `${label}\n${value}`)
    .join("\n\n");
}

export function convertCase(text: string, style: "camel" | "snake" | "kebab" | "constant"): string {
  const words = wordsOf(text);
  if (!words.length) throw new Error("没有可转换的字母或数字");
  if (style === "snake") return words.map((word) => word.toLocaleLowerCase()).join("_");
  if (style === "kebab") return words.map((word) => word.toLocaleLowerCase()).join("-");
  if (style === "constant") return words.map((word) => word.toLocaleUpperCase()).join("_");
  return words
    .map((word, index) =>
      index === 0
        ? word.toLocaleLowerCase()
        : titleCase(word),
    )
    .join("");
}

export const TRANSFORMS: TransformDefinition[] = [
  {
    id: "base64-encode",
    name: "Base64 编码",
    category: "编码",
    badge: "64",
    description: "把 UTF-8 文本编码为 Base64",
    placeholder: "输入要编码的文本…",
    outputLabel: "Base64",
    run: encodeBase64,
  },
  {
    id: "base64-decode",
    name: "Base64 解码",
    category: "编码",
    badge: "64↓",
    description: "解码标准或 URL-safe Base64",
    placeholder: "粘贴 Base64 文本…",
    outputLabel: "解码结果",
    run: decodeBase64,
  },
  {
    id: "url-encode",
    name: "URL 编码",
    category: "编码",
    badge: "%",
    description: "按 encodeURIComponent 规则编码",
    placeholder: "输入 URL、查询参数或普通文本…",
    outputLabel: "编码结果",
    run: (input) => encodeURIComponent(input),
  },
  {
    id: "url-decode",
    name: "URL 解码",
    category: "编码",
    badge: "%↓",
    description: "还原百分号编码的 URL 文本",
    placeholder: "粘贴已编码的 URL…",
    outputLabel: "解码结果",
    run: (input) => {
      try {
        return decodeURIComponent(input);
      } catch {
        throw new Error("输入包含无效的 URL 百分号编码");
      }
    },
  },
  {
    id: "html-escape",
    name: "HTML 转义",
    category: "编码",
    badge: "<>",
    description: "把 HTML 特殊字符转换为实体",
    placeholder: "输入 HTML 片段或普通文本…",
    outputLabel: "转义结果",
    run: escapeHtml,
  },
  {
    id: "html-unescape",
    name: "HTML 反转义",
    category: "编码",
    badge: "&",
    description: "把 HTML 实体还原为普通文本",
    placeholder: "输入 &lt;div&gt; 这类实体文本…",
    outputLabel: "反转义结果",
    run: unescapeHtml,
  },
  {
    id: "sha256",
    name: "SHA-256",
    category: "编码",
    badge: "#",
    description: "计算文本的 SHA-256 十六进制摘要",
    placeholder: "输入要计算摘要的文本…",
    outputLabel: "SHA-256",
    run: sha256,
  },
  {
    id: "jwt-decode",
    name: "JWT 解析",
    category: "解析",
    badge: "JWT",
    description: "展开 Header 与 Payload；不校验签名和有效期",
    placeholder: "粘贴 JWT…",
    outputLabel: "解析结果",
    run: decodeJwt,
  },
  {
    id: "url-parse",
    name: "URL 参数",
    category: "解析",
    badge: "?",
    description: "拆出主机、路径与查询参数",
    placeholder: "输入完整 URL 或 a=1&b=2…",
    outputLabel: "URL 结构",
    run: parseUrl,
  },
  {
    id: "timestamp-to-date",
    name: "时间戳转日期",
    category: "解析",
    badge: "ts",
    description: "自动识别 Unix 秒或毫秒时间戳",
    placeholder: "例如 1767225600 或 1767225600000",
    outputLabel: "日期时间",
    run: timestampToDate,
  },
  {
    id: "date-to-timestamp",
    name: "日期转时间戳",
    category: "解析",
    badge: "→ts",
    description: "把常见日期时间转换为 Unix 时间戳",
    placeholder: "例如 2026-11-05 12:00:00",
    outputLabel: "时间戳",
    run: dateToTimestamp,
  },
  {
    id: "uuid",
    name: "生成 UUID",
    category: "生成",
    badge: "ID",
    description: "生成符合 RFC 4122 v4 的随机 UUID",
    placeholder: "此工具无需输入",
    outputLabel: "UUID v4",
    generates: true,
    run: createUuid,
  },
  {
    id: "naming",
    name: "命名转换",
    category: "命名",
    badge: "Aa",
    description: "一次生成 5 种常用命名格式",
    placeholder: "输入 user_name、user-name 或 User Name…",
    outputLabel: "5 种命名格式",
    run: convertNaming,
  },
];

export const TRANSFORM_BY_ID = new Map(TRANSFORMS.map((transform) => [transform.id, transform]));

export const TRANSFORM_GROUPS = ["编码", "解析", "生成", "命名"].map((category) => ({
  category,
  items: TRANSFORMS.filter((transform) => transform.category === category),
}));

export const ACTION_TRANSFORMS: Record<string, TransformId> = {
  "base64-decode": "base64-decode",
  "url-decode": "url-decode",
  "jwt-decode": "jwt-decode",
  "timestamp-to-date": "timestamp-to-date",
  "generate-uuid": "uuid",
  sha256: "sha256",
};
