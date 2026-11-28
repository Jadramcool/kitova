/**
 * JSON 差异：结构化比对（按路径）+ 文本行比对（LCS）。
 *
 * 结构化那侧按「类型 + 键 + 下标」递归，输出可直接着色的路径级变更；
 * 文本那侧用于「两段原文有什么不同」的场景，先裁掉公共前后缀再做 LCS，
 * 避免大文件把 DP 表撑爆。
 */

import { childPath, indexPath, nodeKind } from "./tree.js";

export function diffValues(a, b, options) {
  const opts = options || {};
  const maxChanges = Number(opts.maxChanges) || 3000;
  const changes = [];
  const stats = { added: 0, removed: 0, changed: 0, typeChanged: 0, total: 0 };
  let truncated = false;

  function preview(value) {
    const kind = nodeKind(value);
    if (kind === "object") return "{…}";
    if (kind === "array") return "[…]";
    if (kind === "string") return value.length > 80 ? value.slice(0, 80) + "…" : value;
    return value;
  }

  function push(change) {
    if (changes.length >= maxChanges) {
      truncated = true;
      return;
    }
    changes.push(change);
    stats.total++;
    if (change.kind === "add") stats.added++;
    else if (change.kind === "remove") stats.removed++;
    else {
      stats.changed++;
      if (change.typeChanged) stats.typeChanged++;
    }
  }

  function compare(path, left, right) {
    if (truncated) return;
    const lk = nodeKind(left);
    const rk = nodeKind(right);
    if (lk !== rk) {
      push({ path: path, kind: "change", typeChanged: true, fromKind: lk, toKind: rk, from: preview(left), to: preview(right) });
      return;
    }
    if (lk === "object") {
      const keys = Object.keys(left);
      for (const key of Object.keys(right)) if (keys.indexOf(key) < 0) keys.push(key);
      for (const key of keys) {
        const inLeft = Object.prototype.hasOwnProperty.call(left, key);
        const inRight = Object.prototype.hasOwnProperty.call(right, key);
        const child = childPath(path, key);
        if (inLeft && !inRight) push({ path: child, kind: "remove", from: preview(left[key]) });
        else if (!inLeft && inRight) push({ path: child, kind: "add", to: preview(right[key]) });
        else compare(child, left[key], right[key]);
        if (truncated) return;
      }
      return;
    }
    if (lk === "array") {
      const length = Math.max(left.length, right.length);
      for (let i = 0; i < length; i++) {
        const child = indexPath(path, i);
        if (i >= right.length) push({ path: child, kind: "remove", from: preview(left[i]) });
        else if (i >= left.length) push({ path: child, kind: "add", to: preview(right[i]) });
        else compare(child, left[i], right[i]);
        if (truncated) return;
      }
      return;
    }
    if (!Object.is(left, right)) {
      push({ path: path, kind: "change", from: left, to: right });
    }
  }

  compare("$", a, b);
  return { changes: changes, stats: stats, truncated: truncated };
}

export function describeChange(change) {
  if (change.kind === "add") return "新增 " + change.path;
  if (change.kind === "remove") return "删除 " + change.path;
  if (change.typeChanged) return change.path + " 类型变化 " + change.fromKind + " → " + change.toKind;
  return "修改 " + change.path;
}

function splitLines(text) {
  const src = String(text == null ? "" : text).replace(/\r\n?/g, "\n");
  if (src === "") return [];
  const lines = src.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  return lines;
}

/**
 * 行级比对（LCS）。返回逐行结果，足够渲染并排或统一视图。
 * @param {string} aText
 * @param {string} bText
 * @param {{maxCells?: number}} options
 */
export function diffLines(aText, bText, options) {
  const opts = options || {};
  const maxCells = Number(opts.maxCells) || 4000000;
  const a = splitLines(aText);
  const b = splitLines(bText);

  let head = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head++;
  let tail = 0;
  while (
    tail < a.length - head &&
    tail < b.length - head &&
    a[a.length - 1 - tail] === b[b.length - 1 - tail]
  ) {
    tail++;
  }

  const midA = a.slice(head, a.length - tail);
  const midB = b.slice(head, b.length - tail);
  const rows = [];
  for (let i = 0; i < head; i++) rows.push({ kind: "same", text: a[i], aLine: i + 1, bLine: i + 1 });

  const stats = { same: head + tail, added: 0, removed: 0 };
  if (midA.length * midB.length > maxCells) {
    for (let i = 0; i < midA.length; i++) {
      rows.push({ kind: "remove", text: midA[i], aLine: head + i + 1, bLine: null });
      stats.removed++;
    }
    for (let j = 0; j < midB.length; j++) {
      rows.push({ kind: "add", text: midB[j], aLine: null, bLine: head + j + 1 });
      stats.added++;
    }
  } else {
    const n = midA.length;
    const m = midB.length;
    const table = [];
    for (let i = 0; i <= n; i++) table.push(new Uint32Array(m + 1));
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        table[i][j] =
          midA[i] === midB[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1]);
      }
    }
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
      if (midA[i] === midB[j]) {
        rows.push({ kind: "same", text: midA[i], aLine: head + i + 1, bLine: head + j + 1 });
        stats.same++;
        i++;
        j++;
      } else if (table[i + 1][j] >= table[i][j + 1]) {
        rows.push({ kind: "remove", text: midA[i], aLine: head + i + 1, bLine: null });
        stats.removed++;
        i++;
      } else {
        rows.push({ kind: "add", text: midB[j], aLine: null, bLine: head + j + 1 });
        stats.added++;
        j++;
      }
    }
    while (i < n) {
      rows.push({ kind: "remove", text: midA[i], aLine: head + i + 1, bLine: null });
      stats.removed++;
      i++;
    }
    while (j < m) {
      rows.push({ kind: "add", text: midB[j], aLine: null, bLine: head + j + 1 });
      stats.added++;
      j++;
    }
  }

  for (let t = tail; t > 0; t--) {
    const index = a.length - t;
    rows.push({ kind: "same", text: a[index], aLine: index + 1, bLine: b.length - t + 1 });
  }
  return { rows: rows, stats: stats };
}
