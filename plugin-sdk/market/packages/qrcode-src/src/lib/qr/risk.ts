/**
 * 识别结果的安全评估（纯函数）。
 *
 * 设计原则（docs/modules/qrcode.md）：
 * - **只评估、不联网**：短链不展开、不 HEAD 探测、不请求任何 URL；
 * - **打开与否由这里裁决**：只有 `http` / `https` 且没有 danger 项才允许「打开」；
 * - 风险项同时给出 `level` 与文案，UI 不只靠颜色表达。
 */

/** 风险级别：`ok` 无风险，`info` 提示，`warn` 警告，`danger` 禁止打开 */
export type RiskLevel = "ok" | "info" | "warn" | "danger";

/** 单条风险 */
export interface RiskItem {
  level: "info" | "warn" | "danger";
  /** 规则标识，便于测试与埋点（不展示给用户） */
  code: string;
  message: string;
}

/** 一次评估的结论 */
export interface RiskAssessment {
  level: RiskLevel;
  items: RiskItem[];
  /** 是否允许「打开」：仅 http/https 且无 danger */
  canOpen: boolean;
  /** 允许打开时的完整 URL（否则 null） */
  openUrl: string | null;
}

/** 短链域名（公开列表；只警告，绝不展开） */
export const SHORT_LINK_HOSTS: string[] = [
  "bit.ly",
  "t.co",
  "t.cn",
  "dwz.cn",
  "url.cn",
  "tinyurl.com",
  "is.gd",
  "goo.gl",
  "ow.ly",
  "buff.ly",
  "rebrand.ly",
  "cutt.ly",
  "suo.im",
  "s.id",
  "x.co",
  "shorturl.at",
];

/** 危险 scheme：点击即执行本地内容或脚本，一律禁止打开 */
export const DANGEROUS_SCHEMES: string[] = [
  "javascript",
  "data",
  "file",
  "vbscript",
  "ms-msdt",
  "shell",
];

/** 可执行文件后缀：链接指向安装包 / 脚本时禁止打开 */
export const EXECUTABLE_SUFFIXES: string[] = [
  ".exe",
  ".msi",
  ".bat",
  ".cmd",
  ".ps1",
  ".scr",
  ".js",
  ".vbs",
  ".jar",
];

const LEVEL_WEIGHT: Record<RiskLevel, number> = { ok: 0, info: 1, warn: 2, danger: 3 };

/** 文本里第一个 scheme（没有则 null）；只用于分类，不证明 URL 合法 */
export function detectScheme(text: string): string | null {
  const match = /^([a-z][a-z0-9+.-]*):/i.exec(text.trim());
  return match ? match[1].toLowerCase() : null;
}

/** 主机是否是 IP 字面量（IPv4 点分十进制 / IPv6 带方括号） */
export function isIpLiteral(host: string): boolean {
  const bare = host.replace(/^\[|\]$/g, "");
  if (/^\d{1,3}(\.\d{1,3}){3}$/.test(bare)) return true;
  return bare.includes(":") && /^[0-9a-f:]+$/i.test(bare) && bare.split(":").length >= 2;
}

/**
 * 主机名是否混合了拉丁与西里尔 / 希腊字母（仿冒域名的典型特征）。
 *
 * 只做「混用」判断：纯中文域名是正常业务，不该被当成风险。
 */
export function hasMixedScripts(host: string): boolean {
  const latin = /[a-z]/i.test(host);
  const cyrillic = /[\u0400-\u04ff]/.test(host);
  const greek = /[\u0370-\u03ff]/.test(host);
  return latin && (cyrillic || greek);
}

/** 取 URL 的主机（失败返回空串）；`xn--` 判断用 */
function hostOf(raw: string): string {
  try {
    return new URL(raw).hostname.toLowerCase();
  } catch {
    return "";
  }
}

/** 是否为短链域名（精确匹配或子域） */
export function isShortLinkHost(host: string): boolean {
  const normalized = host.toLowerCase();
  return SHORT_LINK_HOSTS.some((item) => normalized === item || normalized.endsWith(`.${item}`));
}

/** 从一条结果里挑出要评估的字符串：非 http(s) 的 scheme 也按原样评估 */
function riskTarget(text: string): string {
  return text.trim();
}

/**
 * 评估一条识别结果。
 *
 * @param text 原始内容（永远评估原始串，不做结构化裁剪）
 * @param options.version 二维码版本（≥30 时提示「码很密」）
 */
export function assess(text: string, options: { version?: number | null } = {}): RiskAssessment {
  const raw = riskTarget(text);
  const items: RiskItem[] = [];

  if (!raw) {
    return { level: "ok", items, canOpen: false, openUrl: null };
  }

  const scheme = detectScheme(raw);
  let url: URL | null = null;

  if (scheme && DANGEROUS_SCHEMES.includes(scheme)) {
    items.push({
      level: "danger",
      code: "dangerous-scheme",
      message: `不支持的协议 ${scheme}:，已禁用打开`,
    });
  } else if (scheme === "http" || scheme === "https") {
    try {
      url = new URL(raw);
    } catch {
      items.push({
        level: "warn",
        code: "malformed-url",
        message: "链接格式不完整，可能无法打开",
      });
    }
  }

  if (url) {
    const host = url.hostname.toLowerCase();
    if (url.protocol === "http:") {
      items.push({
        level: "warn",
        code: "insecure-http",
        message: "未加密的 HTTP 链接，注意信息安全",
      });
    }
    if (isIpLiteral(host)) {
      items.push({
        level: "warn",
        code: "ip-host",
        message: "直接指向 IP，无法确认网站身份",
      });
    }
    if (host.includes("xn--") || hasMixedScripts(host)) {
      items.push({
        level: "warn",
        code: "international-host",
        message: "国际化域名，可能是仿冒站点",
      });
    }
    if (isShortLinkHost(host)) {
      items.push({
        level: "warn",
        code: "short-link",
        message: "短链，真实地址未知；本工具不会自动展开",
      });
    }
    if (url.username || url.password) {
      items.push({
        level: "warn",
        code: "credentials-in-url",
        message: "链接里包含账号信息",
      });
    }
    const path = url.pathname.toLowerCase();
    if (EXECUTABLE_SUFFIXES.some((suffix) => path.endsWith(suffix))) {
      items.push({
        level: "danger",
        code: "executable",
        message: "链接指向可执行文件，不要打开",
      });
    }
  }

  if (raw.length > 1800) {
    items.push({
      level: "warn",
      code: "long-content",
      message: "内容较长，部分扫码器可能截断",
    });
  }

  if (typeof options.version === "number" && options.version >= 30) {
    items.push({
      level: "info",
      code: "dense-code",
      message: "码非常密，建议放大后扫描",
    });
  }

  const level = items.reduce<RiskLevel>(
    (worst, item) => (LEVEL_WEIGHT[item.level] > LEVEL_WEIGHT[worst] ? item.level : worst),
    "ok",
  );
  const canOpen = !!url && level !== "danger";

  return {
    level,
    items,
    canOpen,
    openUrl: canOpen ? raw : null,
  };
}

/** 供 UI 复用：DNS 主机名（用于卡片展示；失败回退占位） */
export function displayHost(text: string): string {
  return hostOf(text) || "未知主机";
}
