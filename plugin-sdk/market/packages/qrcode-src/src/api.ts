import type {
  QrDecodeResponse,
  QrEncodeParams,
  QrHistory,
  QrHistoryAddParams,
  QrHistoryAdded,
  QrMatrix,
  QrSaveParams,
  QrSaved,
} from "./types/qrcode";
import type { QrPreviewApi } from "./types/qr-preview-api";

interface TauriGlobal {
  core: {
    invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  };
}

declare global {
  interface Window {
    __TAURI__?: TauriGlobal;
  }
}

function tauri(): TauriGlobal {
  const bridge = window.__TAURI__;
  if (!bridge) throw new Error("宿主桥未注入（__TAURI__ 不存在）");
  return bridge;
}

/** 插件只拿得到能力桥；二维码逻辑全部在 native sidecar 里。 */
function call<T>(method: string, params: Record<string, unknown> = {}): Promise<T> {
  return tauri().core.invoke<T>("native_call", { method, params });
}

const previewApi: QrPreviewApi = {
  qrEncode: (params: QrEncodeParams) =>
    call<QrMatrix>("encode", {
      text: params.text,
      ecc: params.ecc,
      hasLogo: params.hasLogo,
      version: params.version ?? null,
    }),
  qrSaveImage: (params: QrSaveParams) =>
    call<QrSaved | null>("save_image", {
      format: params.format,
      dataBase64: params.dataBase64 ?? null,
      svg: params.svg ?? null,
      suggestedName: params.suggestedName,
    }),
  qrCopyText: async (text: string) => {
    try {
      await tauri().core.invoke("clipboard_write", { text });
    } catch {
      await navigator.clipboard.writeText(text);
    }
  },
  qrRevealPath: (path: string) => call<void>("reveal_path", { path }),
};

export const api = {
  ...previewApi,

  qrDecodePath: (path: string): Promise<QrDecodeResponse> =>
    call<QrDecodeResponse>("decode_path", { path }),

  qrDecodeBytes: (dataBase64: string, name?: string): Promise<QrDecodeResponse> =>
    call<QrDecodeResponse>("decode_bytes", name ? { dataBase64, name } : { dataBase64 }),

  qrPickImages: (): Promise<string[]> => call<string[]>("pick_images"),

  qrHistoryList: (): Promise<QrHistory> => call<QrHistory>("history_list"),

  qrHistoryAdd: (params: QrHistoryAddParams): Promise<QrHistoryAdded> =>
    call<QrHistoryAdded>("history_add", {
      kind: params.kind,
      payloadType: params.payloadType,
      text: params.text,
      source: params.source ?? null,
      options: params.options ?? null,
    }),

  qrHistoryRemove: (id: number): Promise<void> => call<void>("history_remove", { id }),

  qrHistoryClear: (): Promise<void> => call<void>("history_clear"),

  qrCopyText: previewApi.qrCopyText,

  qrOpenUrl: (url: string): Promise<void> => call<void>("open_url", { url }),

  qrRevealPath: previewApi.qrRevealPath,
} as const;
