/**
 * 二维码模块的数据类型。
 *
 * 上半部分与 Rust sidecar（camelCase）**一一对应**，字段名不得单方面改动：
 * - `QrMatrix`        ↔ `native/qr-core::Encoded`（sidecar `encode` 的返回）
 * - `QrDecodeResult`  ↔ `native/qr-core::DecodeResult`
 * - `QrDecodeResponse`↔ sidecar `decode_path` / `decode_bytes` 的返回
 * - `QrHistory*`      ↔ `native/qr-core::store::qr` 的落盘结构（sidecar `history_*`）
 *
 * 这些类型同时供宿主侧的旧数据兼容与独立插件页面使用；宿主不再注册 `qr_*` 命令。
 *
 * 下半部分是**前端 UI 自己的类型**（样式、草稿、Logo），宿主不感知；
 * 它们不参与 IPC，只在本窗口内传递，因此可以按界面需要自由命名。
 */

/** 容错等级（与 Rust `EcLevel` 对应） */
export type EcLevel = "L" | "M" | "Q" | "H";

/** 容错选择：`auto` = 按 §5.3 的贪心策略；否则锁死等级 */
export type EcChoice = "auto" | EcLevel;

/**
 * `qr_encode` 的返回。
 *
 * `modules` 是**位打包**后的 Base64（行优先、MSB first、1 = 深色、不含 quiet zone），
 * 解包规则见 `lib/qr/render.ts` 的 `unpackMatrix`。
 */
export interface QrMatrix {
  version: number;
  ecc: EcLevel;
  /** 模块数/边（21..=177），不含 quiet zone */
  size: number;
  /** `size × size` 个模块的位打包结果 */
  modules: string;
  /** 实际编码数据位数（不含 terminator / padding） */
  usedBits: number;
  /** 该版本/容错的数据位容量 */
  capacityBits: number;
  /** UTF-8 字节数（仅供展示） */
  usedBytes: number;
  /** Byte 模式上限（仅供展示；数字/字母数字优化后实际容量可能更大） */
  byteCapacity: number;
  /** ECC 是否由宿主自动选择 */
  autoEcc: boolean;
  warnings: string[];
}

/** 四点多边形（四个角点，顺序由解码器给出） */
export type QrBounds = [[number, number], [number, number], [number, number], [number, number]];

/** 单个识别结果 */
export interface QrDecodeResult {
  text: string;
  version: number | null;
  ecc: EcLevel | null;
  bounds: QrBounds | null;
}

/** 图片级失败（命令本身成功、但没解出内容时返回） */
export interface QrDecodeFailure {
  /** `no_code` / `decode_failed` / `too_small` / `too_large` / ... */
  code: string;
  message: string;
  /** 技术细节（`DeQRError` 文本），进「技术细节」折叠区 */
  detail: string | null;
}

/** `qr_decode_path` / `qr_decode_bytes` 的返回 */
export interface QrDecodeResponse {
  results: QrDecodeResult[];
  /** 尝试过的预处理变体数量 */
  attempts: number;
  durationMs: number;
  failure: QrDecodeFailure | null;
}

/** `qr_encode` 的请求参数（camelCase，与命令契约一致） */
export interface QrEncodeParams {
  text: string;
  ecc: EcChoice;
  hasLogo: boolean;
  /** 指定二维码版本；传 null 时自动选择能容纳内容的最小版本 */
  version?: number | null;
}

/** 保存格式 */
export type QrSaveFormat = "png" | "svg";

/** `qr_save_image` 的请求参数 */
export interface QrSaveParams {
  format: QrSaveFormat;
  /** PNG 的 Base64（不带 `data:` 前缀） */
  dataBase64?: string;
  /** SVG 原始字符串 */
  svg?: string;
  suggestedName: string;
}

/** `qr_save_image` 的返回；用户取消时命令返回 null */
export interface QrSaved {
  path: string;
}

/** 8 类可生成的内容类型 */
export type QrPayloadType = "text" | "url" | "wifi" | "vcard" | "email" | "sms" | "tel" | "geo";

/** 历史条目的来源分类 */
export type QrHistoryKind = "generated" | "decoded";

/**
 * 生成时的样式快照（落进历史，用于「复用」时还原外观）。
 *
 * 字段命名对齐宿主 `QrStyleSnapshot`；`version` 为 0 表示当时没拿到矩阵元信息。
 */
export interface QrStyleSnapshot {
  ecc: string;
  version: number;
  size: number;
  fg: string;
  bg: string;
  dot: string;
  eye: string;
  margin: number;
  logo: boolean;
}

/** 一条本地历史 */
export interface QrHistoryEntry {
  id: number;
  kind: QrHistoryKind;
  /** 白名单：8 类 + unknown；未知值由前端展示时兜底 */
  payloadType: string;
  /** 原文（宿主上限 8KB） */
  text: string;
  createdAt: number;
  /** 识别时的文件名 */
  source: string | null;
  /** 生成时的样式快照 */
  options: QrStyleSnapshot | null;
}

/** `qr_history_list` 的返回 */
export interface QrHistory {
  version: number;
  nextId: number;
  /** 新 → 旧 */
  entries: QrHistoryEntry[];
}

/** `qr_history_add` 的请求参数 */
export interface QrHistoryAddParams {
  kind: QrHistoryKind;
  payloadType: string;
  text: string;
  /** 识别来源文件名（可选；生成记录不传） */
  source?: string | null;
  options?: QrStyleSnapshot | null;
}

/** `qr_history_add` 的返回 */
export interface QrHistoryAdded {
  id: number;
  createdAt: number;
}

// ---------------------------------------------------------------------------
// 前端 UI 类型（不进 IPC）
// ---------------------------------------------------------------------------

/** 码点形状 */
export type QrDotStyle = "square" | "rounded" | "dot";

/** 码眼（三个定位角）形状 */
export type QrEyeStyle = "square" | "rounded";

/** 渲染样式（全部是「只重渲染、不重编码」的参数） */
export interface QrStyle {
  /** `#RRGGBB` */
  fg: string;
  /** `#RRGGBB` */
  bg: string;
  dot: QrDotStyle;
  eye: QrEyeStyle;
  /** 0–8 模块 */
  margin: number;
  /** 128–4096 px */
  size: number;
}

/**
 * 上传的 Logo。
 *
 * `ratio` 是**占码宽的百分比（5–25）**，与 §5.6 的覆盖率阈值表直接可比
 * （表里的 5% / 9% / 14% / 20% 都按码宽计，按面积折算会让滑杆失去意义，见 capacity.ts）。
 */
export interface QrLogo {
  /** 只接受 `data:image/(png|jpeg|webp);base64,` */
  dataUrl: string;
  /** 原始文件名，仅用于展示 */
  name: string;
  /** 占码宽百分比，5–25 */
  ratio: number;
}

/** 三个 tab */
export type QrTab = "generate" | "decode" | "history";

/** 草稿（localStorage `kt.qrcode.draft.v1`） */
export interface QrDraft {
  version: 1;
  tab: QrTab;
  type: QrPayloadType;
  fields: Record<string, string | boolean>;
  style: QrStyle;
  logo: QrLogo | null;
}

/** 草稿默认值（新建 / 坏草稿兜底） */
export const QR_DRAFT_VERSION = 1 as const;
