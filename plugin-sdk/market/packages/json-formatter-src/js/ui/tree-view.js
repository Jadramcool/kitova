import { flattenFiltered, flattenVisible, nodePreviewText } from "../lib/tree.js";

/** 单次最多渲染多少行树节点（窗口只有 520×460，再多也没意义） */
export const MAX_TREE_ROWS = 1500;

/**
 * 把语法树摊平成可渲染的行。
 * @param {object} root buildTree 的根节点
 * @param {{collapsed?: Set<string>, filter?: {active:boolean,matched:Set<string>,visible:Set<string>}, maxRows?: number}} options
 */
export function buildTreeRows(root, options) {
  const opts = options || {};
  const collapsed = opts.collapsed instanceof Set ? opts.collapsed : new Set();
  const filter = opts.filter && opts.filter.active ? opts.filter : null;
  const maxRows = typeof opts.maxRows === "number" ? opts.maxRows : MAX_TREE_ROWS;
  const list = filter ? flattenFiltered(root, filter) : flattenVisible(root, collapsed);
  const rows = [];
  for (let k = 0; k < list.length && k < maxRows; k++) {
    const item = list[k];
    rows.push({
      id: item.node.id,
      path: item.node.path,
      key: item.node.key,
      kind: item.node.kind,
      depth: item.depth,
      expandable: !!item.hasChildren,
      collapsed: !!item.collapsed,
      matched: !!item.matched,
      preview: nodePreviewText(item.node, 120),
    });
  }
  return { rows: rows, total: list.length, truncated: list.length > rows.length };
}

/**
 * 渲染树到容器。返回 {truncated, total}。
 * @param {HTMLElement} container
 * @param {{rows: object[], total: number, truncated: boolean}} built
 * @param {{onToggle?: (id:string)=>void, onSelect?: (id:string)=>void, selectedId?: string}} handlers
 */
export function renderTree(container, built, handlers) {
  const h = handlers || {};
  container.textContent = "";
  const frag = document.createDocumentFragment();
  for (const row of built.rows) {
    const el = document.createElement("div");
    el.className = "tree-row kind-" + row.kind;
    if (row.matched) el.classList.add("is-match");
    if (row.id === h.selectedId) el.classList.add("is-selected");
    el.dataset.id = row.id;
    el.dataset.path = row.path;
    el.style.paddingLeft = row.depth * 12 + 4 + "px";

    const caret = document.createElement("span");
    caret.className = "caret";
    caret.textContent = row.expandable ? (row.collapsed ? "▸" : "▾") : "·";
    if (!row.expandable) caret.classList.add("is-leaf");
    if (row.expandable) {
      caret.title = "点击展开/折叠，双击整行也可以";
      caret.addEventListener("click", (event) => {
        event.stopPropagation();
        if (h.onToggle) h.onToggle(row.id);
      });
    }

    const key = document.createElement("span");
    key.className = "tree-key";
    key.textContent = row.key;

    const colon = document.createElement("span");
    colon.className = "tree-colon";
    colon.textContent = ":";

    const value = document.createElement("span");
    value.className = "tree-value";
    value.textContent = row.preview;

    el.appendChild(caret);
    el.appendChild(key);
    el.appendChild(colon);
    el.appendChild(value);
    el.addEventListener("click", () => {
      if (h.onSelect) h.onSelect(row.id);
    });
    if (row.expandable) {
      el.addEventListener("dblclick", (event) => {
        // 三角自己响应单击，双击它不要再叠加一次
        if (event.target.closest(".caret")) return;
        if (window.getSelection && window.getSelection().removeAllRanges) window.getSelection().removeAllRanges();
        if (h.onToggle) h.onToggle(row.id);
      });
    }
    frag.appendChild(el);
  }
  if (built.truncated) {
    const note = document.createElement("div");
    note.className = "tree-note";
    note.textContent = "共 " + built.total + " 行，仅显示前 " + built.rows.length + " 行，先用搜索缩小范围";
    frag.appendChild(note);
  }
  container.appendChild(frag);
  return { truncated: built.truncated, total: built.total };
}
