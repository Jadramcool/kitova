/**
 * 长时存储（宿主 KV）。
 *
 * 宿主那边是一个**整包读写的单文件**，硬上限 1 MiB（capability/storage.rs 的
 * MAX_STORE_BYTES），超了整次写入都会失败。因此这里的职责是：
 * 1. 把「当前草稿 / 文档库 / 历史快照」收进一个结构，写前先按优先级裁剪；
 * 2. 单条内容超过草稿上限就不进存储，避免一次粘个大 JSON 把整库写死。
 *
 * 裁剪优先级（先丢最不值钱的）：旧快照 → 旧文档（至少保留最新一份）→ 当前草稿。
 */

export const STORE_VERSION = 1;
export const STORE_LIMIT_BYTES = 1024 * 1024;
export const MAX_DOCUMENTS = 40;
export const MAX_SNAPSHOTS = 20;
export const SESSION_TEXT_LIMIT = 256 * 1024;

export function utf8Size(text) {
  const src = String(text == null ? "" : text);
  try {
    return new TextEncoder().encode(src).length;
  } catch {
    return src.length;
  }
}

export function emptyStore() {
  return {
    version: STORE_VERSION,
    session: null,
    documents: [],
    snapshots: [],
    settings: { indent: 2, autoSave: true, sortKeys: false, tab: "text" },
  };
}

function text(value, limit) {
  const src = typeof value === "string" ? value : "";
  if (!limit || src.length <= limit) return src;
  return src.slice(0, limit);
}

function stamp(value) {
  const n = Number(value);
  return Number.isFinite(n) ? n : Date.now();
}

export function normalizeStore(raw) {
  const base = emptyStore();
  if (!raw || typeof raw !== "object") return base;

  const session = raw.session && typeof raw.session === "object" && typeof raw.session.text === "string"
    ? { text: raw.session.text, updatedAt: stamp(raw.session.updatedAt) }
    : null;

  const documents = Array.isArray(raw.documents)
    ? raw.documents
        .filter(function (doc) {
          return doc && typeof doc === "object" && typeof doc.text === "string";
        })
        .map(function (doc, i) {
          return {
            id: typeof doc.id === "string" && doc.id ? doc.id : "doc-" + i,
            name: typeof doc.name === "string" && doc.name ? doc.name : "未命名 " + (i + 1),
            text: doc.text,
            updatedAt: stamp(doc.updatedAt),
          };
        })
        .slice(0, MAX_DOCUMENTS)
    : [];

  const snapshots = Array.isArray(raw.snapshots)
    ? raw.snapshots
        .filter(function (snap) {
          return snap && typeof snap === "object" && typeof snap.text === "string";
        })
        .map(function (snap, i) {
          return {
            id: typeof snap.id === "string" && snap.id ? snap.id : "snap-" + i,
            label: typeof snap.label === "string" ? snap.label : "",
            text: snap.text,
            at: stamp(snap.at),
          };
        })
        .slice(-MAX_SNAPSHOTS)
    : [];

  const settings = Object.assign({}, base.settings, raw.settings && typeof raw.settings === "object" ? raw.settings : {});

  return {
    version: STORE_VERSION,
    session: session,
    documents: documents,
    snapshots: snapshots,
    settings: settings,
  };
}

export function serializeStore(store) {
  return JSON.stringify(store);
}

export function storeBytes(store) {
  return utf8Size(serializeStore(store));
}

export function makeId(prefix, at) {
  const time = stamp(at).toString(36);
  const rand = Math.random().toString(36).slice(2, 7);
  return prefix + "-" + time + "-" + rand;
}

/** 草稿：超过 SESSION_TEXT_LIMIT 就整体不存（截断的 JSON 反而会误导用户）。 */
export function setSession(store, text, at) {
  const next = normalizeStore(store);
  const src = typeof text === "string" ? text : "";
  if (!src.trim() || utf8Size(src) > SESSION_TEXT_LIMIT) {
    next.session = null;
    return { store: next, skipped: src.trim() !== "" };
  }
  next.session = { text: src, updatedAt: stamp(at) };
  return { store: next, skipped: false };
}

export function upsertDocument(store, input) {
  const next = normalizeStore(store);
  const at = stamp(input && input.at);
  const doc = {
    id: input && input.id ? input.id : makeId("doc", at),
    name: text(input && input.name ? input.name : "未命名", 120) || "未命名",
    text: typeof input.text === "string" ? input.text : "",
    updatedAt: at,
  };
  const index = next.documents.findIndex(function (item) {
    return item.id === doc.id;
  });
  if (index >= 0) next.documents[index] = doc;
  else next.documents.unshift(doc);
  next.documents = next.documents
    .slice()
    .sort(function (x, y) {
      return y.updatedAt - x.updatedAt;
    })
    .slice(0, MAX_DOCUMENTS);
  return next;
}

export function removeDocument(store, id) {
  const next = normalizeStore(store);
  next.documents = next.documents.filter(function (doc) {
    return doc.id !== id;
  });
  return next;
}

/** 快照：与最新一条内容相同则跳过，数量超出按最旧丢弃。 */
export function addSnapshot(store, input) {
  const next = normalizeStore(store);
  const src = typeof input.text === "string" ? input.text : "";
  if (!src.trim()) return { store: next, skipped: true };
  const newest = next.snapshots[next.snapshots.length - 1];
  if (newest && newest.text === src) return { store: next, skipped: true };
  next.snapshots.push({
    id: makeId("snap", input.at),
    label: text(input.label || "", 60),
    text: src,
    at: stamp(input.at),
  });
  if (next.snapshots.length > MAX_SNAPSHOTS) next.snapshots = next.snapshots.slice(-MAX_SNAPSHOTS);
  return { store: next, skipped: false };
}

/**
 * 按字节上限裁剪，返回新 store 与被丢弃的内容统计。
 * @returns {{store: object, dropped: {snapshots: number, documents: number, session: boolean}, bytes: number}}
 */
export function pruneStore(store, limitBytes) {
  const limit = Number(limitBytes) || STORE_LIMIT_BYTES;
  const next = normalizeStore(store);
  const dropped = { snapshots: 0, documents: 0, session: false };

  while (next.snapshots.length && storeBytes(next) > limit) {
    next.snapshots.shift();
    dropped.snapshots++;
  }
  while (next.documents.length > 1 && storeBytes(next) > limit) {
    next.documents.pop();
    dropped.documents++;
  }
  if (next.session && storeBytes(next) > limit) {
    next.session = null;
    dropped.session = true;
  }
  return { store: next, dropped: dropped, bytes: storeBytes(next) };
}

/**
 * 包一层宿主 invoke。宿主调用失败（含超过 1 MiB 上限）时返回 ok:false 而不是抛，
 * 由界面决定怎么提示 —— 存储失败不该让整个页面报错。
 */
export function createStoreClient(invoke) {
  return {
    async load() {
      try {
        const raw = await invoke("storage_load");
        return normalizeStore(raw);
      } catch {
        return emptyStore();
      }
    },
    async save(store) {
      const pruned = pruneStore(store, STORE_LIMIT_BYTES);
      try {
        await invoke("storage_save", { data: pruned.store });
        return { ok: true, dropped: pruned.dropped, bytes: pruned.bytes };
      } catch (e) {
        return {
          ok: false,
          dropped: pruned.dropped,
          bytes: pruned.bytes,
          error: String(e && e.message ? e.message : e),
        };
      }
    },
  };
}
