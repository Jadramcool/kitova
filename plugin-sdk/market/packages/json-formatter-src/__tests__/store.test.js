import { describe, expect, it } from "vitest";
import {
  SESSION_TEXT_LIMIT,
  addSnapshot,
  createStoreClient,
  emptyStore,
  makeId,
  normalizeStore,
  pruneStore,
  removeDocument,
  setSession,
  storeBytes,
  upsertDocument,
  utf8Size,
} from "../js/lib/store.js";

describe("normalizeStore", () => {
  it("垃圾输入退回空结构", () => {
    expect(normalizeStore(null)).toEqual(emptyStore());
    expect(normalizeStore("x").documents).toEqual([]);
  });

  it("坏条目被过滤、坏字段被补齐", () => {
    const store = normalizeStore({
      documents: [{ text: "a" }, { nope: 1 }, { id: "d2", name: "n", text: "b", updatedAt: 5 }],
      snapshots: [{ text: "s" }],
      session: { text: "x" },
    });
    expect(store.documents.length).toBe(2);
    expect(store.documents[0].name).toBe("未命名 1");
    expect(store.snapshots[0].text).toBe("s");
    expect(store.session.text).toBe("x");
  });
});

describe("setSession", () => {
  it("保存草稿", () => {
    const { store, skipped } = setSession(emptyStore(), '{"a":1}', 100);
    expect(skipped).toBe(false);
    expect(store.session).toEqual({ text: '{"a":1}', updatedAt: 100 });
  });

  it("空内容清掉草稿", () => {
    const { store } = setSession({ ...emptyStore(), session: { text: "x", updatedAt: 1 } }, "   ", 2);
    expect(store.session).toBe(null);
  });

  it("超过草稿上限不存并报告 skipped", () => {
    const big = "x".repeat(SESSION_TEXT_LIMIT + 10);
    const { store, skipped } = setSession(emptyStore(), big, 1);
    expect(store.session).toBe(null);
    expect(skipped).toBe(true);
  });
});

describe("文档库", () => {
  it("新增置顶并按更新时间排序", () => {
    let store = upsertDocument(emptyStore(), { name: "a", text: "1", at: 10 });
    store = upsertDocument(store, { name: "b", text: "2", at: 20 });
    expect(store.documents.map((d) => d.name)).toEqual(["b", "a"]);
  });

  it("同 id 覆盖而不新增", () => {
    let store = upsertDocument(emptyStore(), { id: "x", name: "a", text: "1", at: 10 });
    store = upsertDocument(store, { id: "x", name: "a2", text: "3", at: 20 });
    expect(store.documents.length).toBe(1);
    expect(store.documents[0].name).toBe("a2");
  });

  it("删除按 id", () => {
    let store = upsertDocument(emptyStore(), { id: "x", name: "a", text: "1", at: 10 });
    expect(removeDocument(store, "x").documents).toEqual([]);
  });

  it("数量超上限时丢最旧", () => {
    let store = emptyStore();
    for (let i = 0; i < 45; i++) store = upsertDocument(store, { name: "d" + i, text: "x", at: i });
    expect(store.documents.length).toBe(40);
    expect(store.documents[0].name).toBe("d44");
  });
});

describe("快照", () => {
  it("内容相同不重复记", () => {
    let r = addSnapshot(emptyStore(), { text: "a", at: 1 });
    expect(r.skipped).toBe(false);
    r = addSnapshot(r.store, { text: "a", at: 2 });
    expect(r.skipped).toBe(true);
    expect(r.store.snapshots.length).toBe(1);
  });

  it("空内容不记", () => {
    expect(addSnapshot(emptyStore(), { text: "  ", at: 1 }).skipped).toBe(true);
  });

  it("数量超上限丢最旧", () => {
    let store = emptyStore();
    for (let i = 0; i < 25; i++) store = addSnapshot(store, { text: "s" + i, at: i }).store;
    expect(store.snapshots.length).toBe(20);
    expect(store.snapshots[19].text).toBe("s24");
  });
});

describe("pruneStore", () => {
  it("先丢快照，再丢旧文档，最后丢草稿", () => {
    const store = {
      ...emptyStore(),
      session: { text: "session", updatedAt: 1 },
      documents: [
        { id: "a", name: "a", text: "x".repeat(200), updatedAt: 2 },
        { id: "b", name: "b", text: "y".repeat(200), updatedAt: 1 },
      ],
      snapshots: [
        { id: "s1", label: "", text: "z".repeat(300), at: 1 },
        { id: "s2", label: "", text: "w".repeat(300), at: 2 },
      ],
    };
    const limit = 900;
    const r = pruneStore(store, limit);
    expect(r.bytes).toBeLessThanOrEqual(limit);
    expect(r.dropped.snapshots).toBeGreaterThan(0);
    expect(r.store.documents.length).toBeGreaterThanOrEqual(1);
  });

  it("只留最新一份文档时不再继续删", () => {
    const store = {
      ...emptyStore(),
      documents: [{ id: "a", name: "a", text: "x".repeat(5000), updatedAt: 1 }],
    };
    const r = pruneStore(store, 200);
    expect(r.store.documents.length).toBe(1);
    expect(r.dropped.documents).toBe(0);
  });

  it("裁剪后字节数受控", () => {
    let store = emptyStore();
    store = setSession(store, "s".repeat(1000), 1).store;
    store = upsertDocument(store, { name: "a", text: "d".repeat(1000), at: 2 });
    const r = pruneStore(store, 1200);
    expect(storeBytes(r.store)).toBeLessThanOrEqual(1200);
    expect(r.store.session).toBe(null);
  });
});

describe("createStoreClient", () => {
  it("load 失败退回空结构", async () => {
    const client = createStoreClient(async () => {
      throw new Error("boom");
    });
    expect(await client.load()).toEqual(emptyStore());
  });

  it("save 成功返回裁剪结果", async () => {
    const saved = [];
    const client = createStoreClient(async (cmd, args) => {
      saved.push({ cmd, args });
      return null;
    });
    const r = await client.save(emptyStore());
    expect(r.ok).toBe(true);
    expect(r.dropped.documents).toBe(0);
    expect(saved[0].cmd).toBe("storage_save");
  });

  it("save 失败返回 ok:false 而不是抛", async () => {
    const client = createStoreClient(async () => {
      throw new Error("存储体积超限");
    });
    const r = await client.save(emptyStore());
    expect(r.ok).toBe(false);
    expect(r.error).toContain("超限");
  });
});

describe("工具函数", () => {
  it("utf8Size 按字节算", () => {
    expect(utf8Size("abc")).toBe(3);
    expect(utf8Size("中")).toBe(3);
  });

  it("makeId 带前缀且不重复", () => {
    const a = makeId("doc", 1);
    const b = makeId("doc", 1);
    expect(a.startsWith("doc-")).toBe(true);
    expect(a).not.toBe(b);
  });
});
