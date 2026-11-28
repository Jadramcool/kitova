import type { EcLevel, QrStyle } from "../../types/qrcode";

/**
 * 容量 / 颜色 / Logo 覆盖率的纯计算。
 *
 * 三个容易写错的地方，都收在这里并单测：
 * 1. **容量表**：ISO/IEC 18004 的 Byte 模式上限（不是「数字模式 7089」那组数）；
 * 2. **WCAG 对比度**：先做 sRGB 线性化再算相对亮度，直接拿 RGB 平均会高估；
 * 3. **Logo 覆盖率**：按码宽百分比计（与 设计文档的阈值表同口径），
 *    而不是「面积 = 边长比的平方」—— 后者会让 25% 的滑杆上限永远碰不到 20% 的阈值。
 */

export const ECC_LEVELS: EcLevel[] = ["L", "M", "Q", "H"];

/** 容错的展示文案（误码恢复能力写清楚，别只给字母） */
export const ECC_LABEL: Record<EcLevel, string> = {
  L: "L · 约 7%",
  M: "M · 约 15%",
  Q: "Q · 约 25%",
  H: "H · 约 30%",
};

/** 容错选择的展示文案（含 auto 策略） */
export const ECC_CHOICE_LABEL: Record<string, string> = {
  auto: "自动（推荐）",
  L: "L · 约 7%",
  M: "M · 约 15%",
  Q: "Q · 约 25%",
  H: "H · 约 30%",
};

/**
 * Byte 模式容量表（V1–V40 × L/M/Q/H，单位：字节）。
 *
 * 只用于「人类可读参考」：真正的超限判定是宿主编码器返回 `DataTooLong`。
 * 数字 / 字母数字内容会被优化到更省位的模式，此时 `usedBytes > byteCapacity`
 * 但仍能编码成功 —— UI 要显示「已启用优化」而不是误报超限。
 */
const BYTE_CAPACITY: Record<EcLevel, number[]> = {
  L: [
    17, 32, 53, 78, 106, 134, 154, 192, 230, 271, 321, 367, 425, 458, 520, 586, 644, 718, 792, 858,
    929, 1003, 1091, 1171, 1273, 1367, 1465, 1528, 1628, 1732, 1840, 1952, 2068, 2188, 2303, 2431,
    2563, 2699, 2809, 2953,
  ],
  M: [
    14, 26, 42, 62, 84, 106, 122, 152, 180, 213, 251, 287, 331, 362, 412, 450, 504, 560, 624, 666,
    711, 779, 857, 911, 997, 1059, 1125, 1190, 1264, 1370, 1452, 1538, 1628, 1722, 1809, 1911, 1989,
    2099, 2213, 2331,
  ],
  Q: [
    11, 20, 32, 46, 60, 74, 86, 108, 130, 151, 177, 203, 241, 258, 292, 322, 364, 394, 442, 482,
    509, 565, 611, 661, 715, 751, 805, 868, 908, 982, 1030, 1112, 1168, 1228, 1283, 1351, 1423,
    1499, 1579, 1663,
  ],
  H: [
    7, 14, 24, 34, 44, 58, 64, 84, 98, 119, 137, 155, 177, 194, 220, 250, 280, 310, 338, 382, 403,
    439, 461, 511, 535, 593, 625, 658, 698, 742, 790, 842, 898, 958, 983, 1051, 1093, 1139, 1219,
    1273,
  ],
};

/** 版本 → 模块数/边（不含 quiet zone） */
export function moduleSize(version: number): number {
  return 17 + 4 * version;
}

/** Byte 模式容量（version 1–40）；越界返回 0，调用方按「不可用」处理 */
export function byteCapacity(version: number, ecc: EcLevel): number {
  if (!Number.isInteger(version) || version < 1 || version > 40) return 0;
  return BYTE_CAPACITY[ecc][version - 1] ?? 0;
}

/** `capacityOf` 的语义化别名（文档里的名字） */
export const capacityOf = byteCapacity;

/** 已用比例（0–1+）；容量非正时返回 0，避免出现 Infinity */
export function capacityRatio(usedBits: number, capacityBits: number): number {
  if (!Number.isFinite(usedBits) || !Number.isFinite(capacityBits) || capacityBits <= 0) return 0;
  return usedBits / capacityBits;
}

/** 容量条档位：<70% 正常，70–90% 注意，≥90% 高危，>100% 超限 */
export type CapacityLevel = "ok" | "warn" | "high" | "over";

export function capacityLevel(ratio: number): CapacityLevel {
  if (ratio > 1) return "over";
  if (ratio >= 0.9) return "high";
  if (ratio >= 0.7) return "warn";
  return "ok";
}

/** 千分位（不依赖 Intl，输出稳定可测） */
export function formatInt(value: number): string {
  const sign = value < 0 ? "-" : "";
  const digits = String(Math.abs(Math.trunc(value)));
  return sign + digits.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

/** `/^#[0-9a-f]{6}$/i`：只接受 `#RRGGBB`（渲染层的白名单） */
export function isValidHexColor(value: string): boolean {
  return /^#[0-9a-f]{6}$/i.test(value);
}

/** sRGB 通道线性化（WCAG 2.1） */
function linearize(channel: number): number {
  const c = channel / 255;
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
}

/** 相对亮度（0–1）；颜色非法返回 null */
export function relativeLuminance(color: string): number | null {
  if (!isValidHexColor(color)) return null;
  const hex = color.slice(1);
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  return 0.2126 * linearize(r) + 0.7152 * linearize(g) + 0.0722 * linearize(b);
}

/**
 * WCAG 对比度（1–21）。任一颜色非法返回 null —— 不抛异常，
 * 因为草稿 / 历史里可能出现旧格式颜色，界面要能降级而不是白屏。
 */
export function contrastRatio(fg: string, bg: string): number | null {
  const lf = relativeLuminance(fg);
  const lb = relativeLuminance(bg);
  if (lf === null || lb === null) return null;
  const light = Math.max(lf, lb);
  const dark = Math.min(lf, lb);
  return (light + 0.05) / (dark + 0.05);
}

/** `contrast` 的别名（文档 的命名） */
export const contrast = contrastRatio;

/** 前景比背景亮：浅色码点 + 深色背景，多数扫码器读不出 */
export function isLightOnDark(fg: string, bg: string): boolean {
  const lf = relativeLuminance(fg);
  const lb = relativeLuminance(bg);
  if (lf === null || lb === null) return false;
  return lf > lb;
}

/** 对比度不到 3:1 时**阻止导出**（设计文档第 6 条） */
export const CONTRAST_MIN = 3;
/** 低于 4.5:1 给警告 */
export const CONTRAST_WARN = 4.5;

/**
 * Logo 覆盖率（百分比，按码宽计）。
 *
 * 参数就是样式面板里的「Logo 比例 5–25%」：两者同口径，
 * 阈值表（L 5/7、M 9/12、Q 14/18、H 20/25）可以直接比较。
 */
export function logoCoveragePercent(ratioPercent: number): number {
  if (!Number.isFinite(ratioPercent)) return 0;
  return Math.min(Math.max(ratioPercent, 0), 100);
}

/** Logo 宽度占码宽的比例（0–1），渲染时用 */
export function logoWidthFraction(ratioPercent: number): number {
  return logoCoveragePercent(ratioPercent) / 100;
}

/** 各容错的 Logo 覆盖率阈值（百分比） */
export interface LogoThreshold {
  /** 建议上限：超过即提示 */
  recommended: number;
  /** 警告阈值：超过即明确警告 */
  warn: number;
}

/** 阈值表（设计文档第 5 条） */
export function logoThreshold(ecc: EcLevel): LogoThreshold {
  switch (ecc) {
    case "L":
      return { recommended: 5, warn: 7 };
    case "M":
      return { recommended: 9, warn: 12 };
    case "Q":
      return { recommended: 14, warn: 18 };
    case "H":
      return { recommended: 20, warn: 25 };
  }
}

/** Logo 覆盖率档位 */
export type LogoCoverageLevel = "ok" | "warn" | "danger";

export function logoCoverageLevel(percent: number, ecc: EcLevel): LogoCoverageLevel {
  const threshold = logoThreshold(ecc);
  if (percent >= threshold.warn) return "danger";
  if (percent >= threshold.recommended) return "warn";
  return "ok";
}

/** Logo 覆盖率文案（无 Logo 返回空串） */
export function logoCoverageMessage(percent: number, ecc: EcLevel, enabled = true): string {
  if (!enabled) return "";
  const threshold = logoThreshold(ecc);
  if (percent >= threshold.warn) {
    return `Logo 覆盖 ${percent}%，已超过 ${ecc} 的警告阈值 ${threshold.warn}%；建议缩小或改用更高容错`;
  }
  if (percent >= threshold.recommended) {
    return `Logo 覆盖 ${percent}%，超过 ${ecc} 的建议上限 ${threshold.recommended}%；建议缩小`;
  }
  return "";
}

/** 300dpi 下的物理宽度（cm）：`px / dpi × 2.54` */
export function printSizeCm(px: number, dpi = 300): number {
  if (!Number.isFinite(px) || px <= 0) return 0;
  return (px / dpi) * 2.54;
}

/** 样式层的一条提示（颜色 / 边距 / 码点 / Logo） */
export interface StyleIssue {
  level: "info" | "warning" | "danger";
  code: string;
  message: string;
}

/** 样式体检的入参 */
export interface StyleCheckInput {
  style: Pick<QrStyle, "fg" | "bg" | "margin" | "dot">;
  /** 已解析出的容错（矩阵返回的 ecc）；还没编码时传 null */
  ecc: EcLevel | null;
  /** Logo 比例（5–25）；无 Logo 传 null */
  logoRatio: number | null;
}

/**
 * 样式体检：颜色对比度 / 浅色码点 / 边距 / 码点形状 / Logo 覆盖率。
 *
 * 返回按严重度排序（danger → warning → info），UI 直接渲染即可。
 * 这里不判断「能不能导出」之外的东西 —— 导出按钮读 `hasBlockingStyleIssue`。
 */
export function checkStyle(input: StyleCheckInput): StyleIssue[] {
  const issues: StyleIssue[] = [];
  const { style } = input;
  const ratio = contrastRatio(style.fg, style.bg);

  if (ratio === null) {
    issues.push({
      level: "danger",
      code: "invalid-color",
      message: "颜色格式不合法（只接受 #RRGGBB），已回退到默认配色",
    });
  } else if (ratio < CONTRAST_MIN) {
    issues.push({
      level: "danger",
      code: "contrast-block",
      message: `前景/背景对比度 ${ratio.toFixed(1)}:1，低于 ${CONTRAST_MIN}:1；多数扫码器读不出，已禁用导出`,
    });
  } else if (ratio < CONTRAST_WARN) {
    issues.push({
      level: "warning",
      code: "contrast-low",
      message: `前景/背景对比度 ${ratio.toFixed(1)}:1，低于 ${CONTRAST_WARN}:1；打印或暗光下可能扫不出`,
    });
  }

  if (isLightOnDark(style.fg, style.bg)) {
    issues.push({
      level: "warning",
      code: "light-on-dark",
      message: "当前是浅色码点 + 深色背景，多数扫码器读不出",
    });
  }

  if (style.margin < 4) {
    issues.push({
      level: "warning",
      code: "margin-small",
      message: `边距 ${style.margin} 模块，低于标准 4 模块`,
    });
  }

  if (style.dot === "dot") {
    issues.push({
      level: "info",
      code: "dot-style",
      message: "圆点码点对识别有轻微影响，正式印刷前请先试扫",
    });
  }

  if (input.logoRatio !== null) {
    const percent = logoCoveragePercent(input.logoRatio);
    // 还没拿到矩阵时保守按 H 判断（自动容错带 Logo 会先试 H）
    const ecc = input.ecc ?? "H";
    const level = logoCoverageLevel(percent, ecc);
    if (level !== "ok") {
      issues.push({
        level: level === "danger" ? "danger" : "warning",
        code: "logo-coverage",
        message: logoCoverageMessage(percent, ecc),
      });
    }
  }

  const order: Record<StyleIssue["level"], number> = { danger: 0, warning: 1, info: 2 };
  return issues.sort((a, b) => order[a.level] - order[b.level]);
}

/** 是否存在阻止导出的样式问题（对比度过低 / 颜色非法） */
export function hasBlockingStyleIssue(input: StyleCheckInput): boolean {
  return checkStyle(input).some(
    (issue) => issue.level === "danger" && issue.code !== "logo-coverage",
  );
}
