import type { QrEncodeParams, QrMatrix, QrSaveParams, QrSaved } from "./qrcode";

/**
 * `QrPreview` 需要的最小 API 子集。
 *
 * 二维码已抽离为独立插件：插件页面通过 `native_call` 适配器实现这些方法，
 * 不再把宿主 `qr_*` 命令或整个宿主 API 塞进组件。
 */
export interface QrPreviewApi {
  qrEncode: (params: QrEncodeParams) => Promise<QrMatrix>;
  qrSaveImage: (params: QrSaveParams) => Promise<QrSaved | null>;
  qrCopyText: (text: string) => Promise<void>;
  qrRevealPath: (path: string) => Promise<void>;
}
