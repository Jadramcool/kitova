import { describe, expect, it } from "vitest";
import {
  ancestorsOf,
  buildTree,
  collapseToLevel,
  collectExpandableIds,
  filterTree,
  findNode,
  flattenFiltered,
  flattenVisible,
  nodePreviewText,
  nodeValueText,
} from "../js/lib/tree.js";

const sample = { name: "Kitova", tags: ["json", "tool"], nested: { deep: { x: 1 } } };

describe("buildTree", () => {
  it("根节点与路径命名", () => {
    const root = buildTree(sample);
    expect(root.id).toBe("$");
    expect(root.kind).toBe("object");
    expect(root.children.map((n) => n.key)).toEqual(["name", "tags", "nested"]);
    const tags = root.children[1];
    expect(tags.children[1].id).toBe("$.tags[1]");
  });

  it("数组元素路径用下标，非标识符键用方括号", () => {
    const root = buildTree({ "a-b": 1 });
    expect(root.children[0].id).toBe('$["a-b"]');
  });

  it("节点数超限直接报错", () => {
    expect(() => buildTree({ a: [1, 2, 3, 4] }, { maxNodes: 3 })).toThrow(/节点数超过/);
  });
});

describe("flattenVisible", () => {
  it("默认全展开", () => {
    const root = buildTree(sample);
    const rows = flattenVisible(root, new Set());
    expect(rows[0].depth).toBe(0);
    expect(rows.some((r) => r.node.id === "$.nested.deep.x")).toBe(true);
  });

  it("折叠后子树不再出现", () => {
    const root = buildTree(sample);
    const rows = flattenVisible(root, new Set(["$.nested"]));
    expect(rows.some((r) => r.node.id === "$.nested.deep")).toBe(false);
    const nestedRow = rows.find((r) => r.node.id === "$.nested");
    expect(nestedRow.collapsed).toBe(true);
  });

  it("叶子节点标记为无子节点", () => {
    const root = buildTree(sample);
    const rows = flattenVisible(root, new Set());
    expect(rows.find((r) => r.node.id === "$.name").hasChildren).toBe(false);
  });
});

describe("折叠控制", () => {
  it("collectExpandableIds 只收容器", () => {
    const root = buildTree(sample);
    const ids = collectExpandableIds(root);
    expect(ids.has("$")).toBe(true);
    expect(ids.has("$.name")).toBe(false);
  });

  it("collapseToLevel 只展开前 level 层", () => {
    const root = buildTree(sample);
    const collapsed = collapseToLevel(root, 1);
    const rows = flattenVisible(root, collapsed);
    expect(rows.map((r) => r.node.id)).toEqual(["$", "$.name", "$.tags", "$.nested"]);
  });
});

describe("查找 / 祖先", () => {
  it("findNode 按 id 命中", () => {
    const root = buildTree(sample);
    expect(findNode(root, "$.tags[0]").value).toBe("json");
    expect(findNode(root, "$.nope")).toBe(null);
  });

  it("ancestorsOf 返回从根到目标的链", () => {
    const root = buildTree(sample);
    expect(ancestorsOf(root, "$.nested.deep.x")).toEqual(["$", "$.nested", "$.nested.deep", "$.nested.deep.x"]);
  });
});

describe("预览文本", () => {
  it("容器给摘要，字符串带引号", () => {
    const root = buildTree(sample);
    expect(nodePreviewText(root.children[0])).toBe('"Kitova"');
    expect(nodePreviewText(root.children[1])).toContain("[…]");
    expect(nodePreviewText(root.children[1])).toContain("2 项");
  });

  it("超长字符串截断", () => {
    const root = buildTree({ s: "x".repeat(200) });
    expect(nodePreviewText(root.children[0], 20).endsWith("…")).toBe(true);
  });

  it("nodeValueText 对容器给 JSON", () => {
    const root = buildTree({ a: { b: 1 } });
    expect(nodeValueText(root.children[0])).toBe('{\n  "b": 1\n}');
    expect(nodeValueText(root.children[0].children[0])).toBe("1");
  });
});

describe("过滤", () => {
  it("空查询视为不过滤", () => {
    expect(filterTree(buildTree(sample), "  ").active).toBe(false);
  });

  it("命中节点与祖先可见，兄弟不可见", () => {
    const root = buildTree(sample);
    const filter = filterTree(root, "deep");
    expect(filter.matched.has("$.nested.deep")).toBe(true);
    expect(filter.visible.has("$.nested")).toBe(true);
    expect(filter.visible.has("$.name")).toBe(false);
    const rows = flattenFiltered(root, filter);
    expect(rows.map((r) => r.node.id)).toEqual(["$", "$.nested", "$.nested.deep", "$.nested.deep.x"]);
  });

  it("值匹配也算命中", () => {
    const root = buildTree(sample);
    const filter = filterTree(root, "kitova");
    expect(filter.matched.has("$.name")).toBe(true);
  });

  it("过滤态忽略折叠", () => {
    const root = buildTree(sample);
    const filter = filterTree(root, "deep");
    const rows = flattenFiltered(root, filter);
    expect(rows.some((r) => r.node.id === "$.nested.deep.x")).toBe(true);
  });
});
