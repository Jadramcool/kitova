/** 速记窗口的数据形状，与 `src-tauri/src/quick_note.rs` 一一对应。 */

export interface QuickNote {
  id: string;
  /** 正文格式；当前固定为 Markdown，老数据缺字段时由宿主补为 markdown */
  format: "markdown";
  /** 独立标题；老版本数据没有时为空串 */
  title: string;
  /** 正文，不再把标题算进正文 */
  text: string;
  /** 仅接受 PNG / JPEG / WebP / GIF 的 data URL 或宿主外置图片 URL */
  images: string[];
  createdAt: number;
  updatedAt: number;
}

export interface QuickNoteStore {
  version: number;
  notes: QuickNote[];
  selectedId: string | null;
}

export interface QuickNoteSaveResult {
  savedAt: number;
  noteImages: Record<string, string[]>;
}

export const EMPTY_QUICK_NOTE_STORE: QuickNoteStore = {
  version: 3,
  notes: [],
  selectedId: null,
};
