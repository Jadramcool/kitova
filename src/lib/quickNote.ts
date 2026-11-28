import type { QuickNoteStore } from "../types/quickNote";

/**
 * 把 Vue 响应式对象快照成纯 JSON 数据。
 *
 * 不能直接对 `store.value` 调 `structuredClone`：经过 `ref()` 深层响应式包装后，
 * 顶层与嵌套对象都可能是 Proxy，浏览器会抛 `DataCloneError`。逐字段复制既能
 * 去掉 Proxy，又不会像 JSON 深拷贝那样把大体积贴图字符串额外复制一遍。
 */
export function snapshotQuickNoteStore(store: QuickNoteStore): QuickNoteStore {
  return {
    version: store.version,
    selectedId: store.selectedId,
    notes: store.notes.map((note) => ({
      id: note.id,
      format: note.format,
      title: note.title,
      text: note.text,
      images: [...note.images],
      createdAt: note.createdAt,
      updatedAt: note.updatedAt,
    })),
  };
}
