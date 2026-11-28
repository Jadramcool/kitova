import { describe, expect, it } from "vitest";
import { buildTree } from "../js/lib/tree.js";
import { buildTreeRows, renderTree, MAX_TREE_ROWS } from "../js/ui/tree-view.js";
import { renderChangeList, renderLineDiff } from "../js/ui/diff-view.js";
import { diffLines, diffValues } from "../js/lib/diff.js";

const sample = { a: 1, b: { c: [1, 2] }, d: "x" };

describe("buildTreeRows", () => {
  it("全部展开时列出所有节点", () => {
    const root = buildTree(sample);
    const built = buildTreeRows(root, { collapsed: new Set() });
    expect(built.total).toBe(7);
    expect(built.rows[0].path).toBe("$");
    expect(built.rows[0].depth).toBe(0);
    expect(built.truncated).toBe(false);
  });

  it("折叠后不再展开子节点", () => {
    const root = buildTree(sample);
    const built = buildTreeRows(root, { collapsed: new Set(["$.b"]) });
    const paths = built.rows.map((row) => row.path);
    expect(paths).toContain("$.b");
    expect(paths).not.toContain("$.b.c");
  });

  it("maxRows 生效并标记 truncated", () => {
    const root = buildTree(sample);
    const built = buildTreeRows(root, { collapsed: new Set(), maxRows: 3 });
    expect(built.rows.length).toBe(3);
    expect(built.truncated).toBe(true);
    expect(MAX_TREE_ROWS).toBeGreaterThan(0);
  });

  it("过滤结果只留命中子树", () => {
    const root = buildTree(sample);
    const filter = { active: true, matched: new Set(["$.b.c"]), visible: new Set(["$", "$.b", "$.b.c", "$.b.c[0]", "$.b.c[1]"]) };
    const built = buildTreeRows(root, { collapsed: new Set(), filter: filter });
    expect(built.rows.map((row) => row.path)).toEqual(["$", "$.b", "$.b.c", "$.b.c[0]", "$.b.c[1]"]);
    expect(built.rows[2].matched).toBe(true);
  });
});

describe("renderTree", () => {
  it("渲染出行、缩进与类型类名", () => {
    const root = buildTree({ a: 1 });
    const container = document.createElement("div");
    renderTree(container, buildTreeRows(root, {}), {});
    const rows = container.querySelectorAll(".tree-row");
    expect(rows.length).toBe(2);
    expect(rows[1].classList.contains("kind-number")).toBe(true);
    expect(rows[1].querySelector(".tree-value").textContent).toBe("1");
    expect(rows[1].dataset.path).toBe("$.a");
    expect(rows[0].querySelector(".caret").textContent).toBe("▾");
  });

  it("点三角触发 onToggle，点行触发 onSelect", () => {
    const root = buildTree(sample);
    const container = document.createElement("div");
    const toggled = [];
    const selected = [];
    renderTree(container, buildTreeRows(root, {}), {
      onToggle: (id) => toggled.push(id),
      onSelect: (id) => selected.push(id),
    });
    const rootRow = container.querySelector(".tree-row");
    rootRow.querySelector(".caret").dispatchEvent(new Event("click", { bubbles: true }));
    expect(toggled).toEqual(["$"]);
    expect(selected).toEqual([]);
    rootRow.dispatchEvent(new Event("click", { bubbles: true }));
    expect(selected).toEqual(["$"]);
  });

  it("双击整行切换展开/折叠，双击三角不重复触发", () => {
    const root = buildTree(sample);
    const container = document.createElement("div");
    const toggled = [];
    renderTree(container, buildTreeRows(root, {}), { onToggle: (id) => toggled.push(id) });
    const rootRow = container.querySelector(".tree-row");
    rootRow.dispatchEvent(new Event("dblclick", { bubbles: true }));
    expect(toggled).toEqual(["$"]);
    rootRow.querySelector(".caret").dispatchEvent(new Event("dblclick", { bubbles: true }));
    expect(toggled).toEqual(["$"]);
    const leafRow = container.querySelectorAll(".tree-row")[1];
    leafRow.dispatchEvent(new Event("dblclick", { bubbles: true }));
    expect(toggled).toEqual(["$"]);
  });

  it("折叠状态显示 ▸ 且叶子节点是 ·", () => {
    const root = buildTree({ a: 1 });
    const container = document.createElement("div");
    renderTree(container, buildTreeRows(root, { collapsed: new Set(["$"]) }), {});
    const rows = container.querySelectorAll(".tree-row");
    expect(rows.length).toBe(1);
    expect(rows[0].querySelector(".caret").textContent).toBe("▸");
  });

  it("选中行带 is-selected", () => {
    const root = buildTree({ a: 1 });
    const container = document.createElement("div");
    renderTree(container, buildTreeRows(root, {}), { selectedId: "$.a" });
    expect(container.querySelectorAll(".is-selected").length).toBe(1);
  });

  it("截断时追加提示行", () => {
    const root = buildTree(sample);
    const container = document.createElement("div");
    renderTree(container, buildTreeRows(root, { maxRows: 2 }), {});
    expect(container.querySelector(".tree-note")).not.toBe(null);
  });
});

describe("renderChangeList", () => {
  it("渲染变更徽标与路径", () => {
    const container = document.createElement("div");
    const count = renderChangeList(container, diffValues({ a: 1 }, { a: 2, b: 3 }));
    expect(count).toBe(2);
    const rows = container.querySelectorAll(".diff-row");
    expect(rows.length).toBe(2);
    expect(container.querySelector(".diff-change .diff-badge").textContent).toBe("修改");
    expect(container.querySelector(".diff-add .diff-badge").textContent).toBe("新增");
    expect(rows[0].querySelector(".diff-path").textContent).toBe("$.a");
  });

  it("无差异时给一致提示", () => {
    const container = document.createElement("div");
    expect(renderChangeList(container, diffValues({ a: 1 }, { a: 1 }))).toBe(0);
    expect(container.textContent).toContain("完全一致");
  });

  it("类型变化带类型标签", () => {
    const container = document.createElement("div");
    renderChangeList(container, diffValues({ a: 1 }, { a: "1" }));
    expect(container.querySelector(".diff-tag").textContent).toBe("number→string");
  });

  it("超限时追加截断提示", () => {
    const container = document.createElement("div");
    const a = {};
    const b = {};
    for (let i = 0; i < 20; i++) {
      a["k" + i] = i;
      b["k" + i] = i + 1;
    }
    renderChangeList(container, diffValues(a, b, { maxChanges: 5 }));
    expect(container.textContent).toContain("仅显示前 5 处");
  });
});

describe("renderLineDiff", () => {
  it("渲染行号与增删标记", () => {
    const container = document.createElement("div");
    const count = renderLineDiff(container, diffLines("a\nb", "a\nc"));
    expect(count).toBe(3);
    const rows = container.querySelectorAll(".ln-row");
    expect(rows.length).toBe(3);
    expect(rows[0].classList.contains("ln-same")).toBe(true);
    expect(rows[1].classList.contains("ln-remove")).toBe(true);
    expect(rows[1].querySelector(".ln-mark").textContent).toBe("-");
    expect(rows[1].querySelectorAll(".ln-no")[0].textContent).toBe("2");
    expect(rows[2].classList.contains("ln-add")).toBe(true);
    expect(rows[2].querySelectorAll(".ln-no")[1].textContent).toBe("2");
  });

  it("无差异时给一致提示", () => {
    const container = document.createElement("div");
    expect(renderLineDiff(container, diffLines("", ""))).toBe(0);
    expect(container.textContent).toContain("完全一致");
  });
});
