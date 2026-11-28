/**
 * 折叠树的纯数据层：把解析结果拍成节点树，再按折叠状态摊平成可见行。
 *
 * 视图层只负责把 rows 画出来 —— 这样「折叠 / 展开 / 过滤」的行为可以完全单测，
 * 不需要 DOM 参与。
 */

export function nodeKind(value) {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  const t = typeof value;
  if (t === "object") return "object";
  if (t === "number") return "number";
  if (t === "string") return "string";
  if (t === "boolean") return "boolean";
  return "unknown";
}

const PLAIN_KEY = /^[A-Za-z_$][A-Za-z0-9_$]*$/;

export function childPath(path, key) {
  return PLAIN_KEY.test(key) ? path + "." + key : path + "[" + JSON.stringify(key) + "]";
}

export function indexPath(path, index) {
  return path + "[" + index + "]";
}

/**
 * 构建节点树。
 * @param {unknown} value 解析结果
 * @param {{rootLabel?: string, maxNodes?: number}} options
 * @returns {{id: string, key: string, path: string, kind: string, value: unknown,
 *            children: Array|null, size: number}}
 */
export function buildTree(value, options) {
  const opts = options || {};
  const rootLabel = opts.rootLabel || "$";
  const maxNodes = opts.maxNodes || 60000;
  let counted = 0;

  function walk(v, key, path) {
    counted++;
    if (counted > maxNodes) {
      throw new Error("节点数超过 " + maxNodes + "，请调小输入或分段查看");
    }
    const kind = nodeKind(v);
    const node = { id: path, key: key, path: path, kind: kind, value: v, children: null, size: 0 };
    if (kind === "object") {
      node.children = Object.keys(v).map(function (k) {
        return walk(v[k], k, childPath(path, k));
      });
      node.size = node.children.length;
    } else if (kind === "array") {
      node.children = v.map(function (item, i) {
        return walk(item, "[" + i + "]", indexPath(path, i));
      });
      node.size = node.children.length;
    }
    return node;
  }

  return walk(value, rootLabel, rootLabel);
}

/** 折叠状态 → 可见行。collapsed 是节点 id 的 Set。 */
export function flattenVisible(root, collapsed) {
  const rows = [];
  const closedSet = collapsed && typeof collapsed.has === "function" ? collapsed : new Set();
  function visit(node, depth) {
    const hasChildren = !!(node.children && node.children.length);
    const closed = hasChildren && closedSet.has(node.id);
    rows.push({ node: node, depth: depth, hasChildren: hasChildren, collapsed: closed });
    if (hasChildren && !closed) {
      for (const child of node.children) visit(child, depth + 1);
    }
  }
  visit(root, 0);
  return rows;
}

/** 某个节点的全部祖先 id（含自身），从根开始。 */
export function ancestorsOf(root, id) {
  const chain = [];
  let found = false;
  function visit(node, trail) {
    if (found) return;
    const next = trail.concat([node.id]);
    if (node.id === id) {
      chain.push.apply(chain, next);
      found = true;
      return;
    }
    if (node.children) for (const child of node.children) visit(child, next);
  }
  visit(root, []);
  return chain;
}

export function findNode(root, id) {
  let hit = null;
  function visit(node) {
    if (hit) return;
    if (node.id === id) {
      hit = node;
      return;
    }
    if (node.children) for (const child of node.children) visit(child);
  }
  visit(root);
  return hit;
}

/** 收集所有带子节点的 id（用于「全部折叠」）。 */
export function collectExpandableIds(root) {
  const ids = new Set();
  function visit(node) {
    if (node.children && node.children.length) {
      ids.add(node.id);
      for (const child of node.children) visit(child);
    }
  }
  visit(root);
  return ids;
}

/** 只展开到第 level 层：depth < level 的容器保持展开，更深的收起。 */
export function collapseToLevel(root, level) {
  const ids = new Set();
  function visit(node, depth) {
    if (node.children && node.children.length) {
      // level=1 表示「根展开、孩子收起」：容器深度达到 level 时才收起。
      if (depth + 1 > level) ids.add(node.id);
      for (const child of node.children) visit(child, depth + 1);
    }
  }
  visit(root, 0);
  return ids;
}

/** 节点的展示文本：容器给摘要，标量给原文（带引号/长度截断）。 */
export function nodePreviewText(node, maxLen) {
  const limit = maxLen || 80;
  if (node.kind === "object") return "{…} " + node.size + " 个键";
  if (node.kind === "array") return "[…] " + node.size + " 项";
  const text = node.kind === "string" ? JSON.stringify(node.value) : String(node.value);
  return text.length > limit ? text.slice(0, limit) + "…" : text;
}

/** 复制节点用的完整文本。容器给美化后的子树。 */
export function nodeValueText(node, indent) {
  if (node.children) {
    const out = JSON.stringify(node.value, null, indent === undefined ? 2 : indent);
    return out === undefined ? "null" : out;
  }
  return node.kind === "string" ? node.value : String(node.value);
}

/**
 * 关键字过滤：命中的节点 + 其祖先保持可见。
 * 返回的 visible 用于摊平（配合 filterActive 决定是否绕过折叠状态）。
 */
export function filterTree(root, query) {
  const q = String(query == null ? "" : query).trim().toLowerCase();
  if (!q) return { active: false, matched: new Set(), visible: new Set() };
  const matched = new Set();
  const visible = new Set();
  function hit(node) {
    const text = String(node.key) + " " + nodePreviewText(node, 200);
    return text.toLowerCase().indexOf(q) >= 0;
  }
  // 命中节点的整棵子树都保留：过滤一个容器时，用户想看的是它里面的内容，
  // 而不是一个只剩祖先链的空壳。
  function visit(node, trail, underHit) {
    const isHit = hit(node);
    if (isHit) {
      matched.add(node.id);
      for (const ancestor of trail) visible.add(ancestor);
    }
    if (isHit || underHit) visible.add(node.id);
    const next = trail.concat([node.id]);
    if (node.children) for (const child of node.children) visit(child, next, isHit || underHit);
  }
  visit(root, [], false);
  return { active: true, matched: matched, visible: visible };
}

/** 过滤态下的摊平：忽略折叠状态，但只保留 visible 里的节点（祖先链已在其中）。 */
export function flattenFiltered(root, filter) {
  const rows = [];
  if (!filter || !filter.active) return flattenVisible(root, null);
  function visit(node, depth) {
    if (!filter.visible.has(node.id)) return;
    const hasChildren = !!(node.children && node.children.length);
    rows.push({
      node: node,
      depth: depth,
      hasChildren: hasChildren,
      collapsed: false,
      matched: filter.matched.has(node.id),
    });
    if (hasChildren) for (const child of node.children) visit(child, depth + 1);
  }
  visit(root, 0);
  return rows;
}
