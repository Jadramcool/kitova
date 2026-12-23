import {
  escapeToJsonString,
  formatBytes,
  formatValue,
  minifyText,
  parseJsonText,
  statsOf,
  unescapeFromJsonString,
} from "./lib/json.js";
import { buildTree, findNode, filterTree, flattenVisible, nodeValueText } from "./lib/tree.js";
import { diffLines, diffValues } from "./lib/diff.js";
import { fromXml, toXml } from "./lib/xml.js";
import { fromYaml, toYaml } from "./lib/yaml.js";
import { fromCsv, toCsv } from "./lib/csv.js";
import {
  MAX_SNAPSHOTS,
  STORE_LIMIT_BYTES,
  addSnapshot,
  createStoreClient,
  emptyStore,
  setSession,
  storeBytes,
} from "./lib/store.js";
import { buildTreeRows, renderTree } from "./ui/tree-view.js";
import { renderChangeList, renderLineDiff } from "./ui/diff-view.js";

const VIEWS = ["edit", "diff"];

const SAMPLE = {
  name: "Kitova",
  version: "0.2.0",
  enabled: true,
  tags: ["json", "editor", "diff"],
  limits: { maxBytes: 1048576, ratio: 0.9 },
  owner: null,
};

function $(id) {
  return document.getElementById(id);
}

function msg(error) {
  return error && error.message ? error.message : String(error);
}

/* ------------------------------------------------------------------ *
 * 宿主桥：Tauri 中调用宿主命令，浏览器预览时使用 localStorage。
 * ------------------------------------------------------------------ */
function devInvoke(command, args) {
  const key = "kitova-dev-store";
  if (command === "storage_load") {
    try {
      const raw = window.localStorage.getItem(key);
      return Promise.resolve(raw ? JSON.parse(raw) : {});
    } catch (e) {
      return Promise.resolve({});
    }
  }
  if (command === "storage_save") {
    try {
      window.localStorage.setItem(key, JSON.stringify((args && args.data) || {}));
      return Promise.resolve(null);
    } catch (e) {
      return Promise.reject(e);
    }
  }
  return Promise.reject(new Error("浏览器环境不支持命令 " + command));
}

function resolveInvoke() {
  const api = window.__TAURI__;
  if (api && api.core && typeof api.core.invoke === "function") return api.core.invoke;
  return devInvoke;
}

const invoke = resolveInvoke();
const storage = createStoreClient(invoke);

const ui = {};
const FONT_MIN = 11;
const FONT_MAX = 22;
/** 首次使用（没有任何已保存设置）时的默认字号 */
const FONT_DEFAULT = 14;
const APP_VERSION = "1.0.0";
const hostCore = window.__TAURI__?.core ?? null;
const pluginWindow = window.__TAURI__?.window?.getCurrentWindow?.() ?? null;
const themeMedia = window.matchMedia("(prefers-color-scheme: dark)");
let hostTheme = null;
const CHROME_TABS = [
  { id: "edit", label: "编辑" },
  { id: "diff", label: "比对" },
];
let chromeStatus = "就绪 · 左侧粘贴 JSON，Ctrl+Enter 格式化";
let chromeTone = "muted";

function windowCommand(method, args) {
  if (!hostCore) return Promise.reject(new Error("窗口能力不可用"));
  return hostCore.invoke("plugin:window|" + method, args);
}

function applyTheme(theme) {
  const next = theme === "dark" ? "dark" : "light";
  document.documentElement.dataset.theme = next;
  document.documentElement.style.colorScheme = next;
}

function applyHostTheme(theme) {
  if (theme !== "dark" && theme !== "light") return;
  hostTheme = theme;
  applyTheme(theme);
}

function applyFallbackTheme(theme) {
  if (!hostTheme) applyTheme(theme);
}

function initTheme() {
  const themeBridge = window.KitovaTheme;
  if (themeBridge) {
    const snapshot = themeBridge.get();
    if (snapshot) {
      hostTheme = snapshot.theme === "dark" ? "dark" : "light";
      themeBridge.apply();
    }
    themeBridge.onChange((next) => {
      if (next?.theme === "dark" || next?.theme === "light") {
        hostTheme = next.theme;
      }
      themeBridge.apply();
    });
  }
  if (!hostTheme) {
    const params = new URLSearchParams(window.location.search);
    const initialHostTheme = params.get("kt_theme");
    const initialHostSkin = params.get("kt_skin");
    if (initialHostTheme === "dark" || initialHostTheme === "light") {
      applyHostTheme(initialHostTheme);
    } else {
      applyFallbackTheme(themeMedia.matches ? "dark" : "light");
    }
    if (
      initialHostSkin === "default" ||
      initialHostSkin === "acrylic" ||
      initialHostSkin === "liquid-glass" ||
      initialHostSkin === "custom"
    ) {
      document.documentElement.dataset.skin = initialHostSkin;
    }
  }
  window.addEventListener("kitova:theme", (event) => {
    const detail = event.detail;
    if (detail?.theme !== "dark" && detail?.theme !== "light") return;
    hostTheme = detail.theme;
    if (!window.KitovaTheme || detail.policy !== "follow-host") {
      applyHostTheme(detail.theme);
    }
  });
  if (!pluginWindow && !hostCore) return;
  (pluginWindow?.theme?.() ?? windowCommand("theme"))
    .then((theme) => applyFallbackTheme(theme))
    .catch(() => applyFallbackTheme(themeMedia.matches ? "dark" : "light"));
  pluginWindow?.onThemeChanged?.(({ payload }) => applyFallbackTheme(payload))?.catch?.(() => {});
  themeMedia.addEventListener("change", (event) => {
    applyFallbackTheme(event.matches ? "dark" : "light");
  });
}

const state = {
  view: "edit",
  indent: 2,
  sortKeys: false,
  autoSave: true,
  keepEscape: false,
  showLineNo: true,
  fontSize: null,
  root: null,
  rootText: null,
  collapsed: new Set(),
  filter: { active: false, matched: new Set(), visible: new Set() },
  selectedId: null,
  store: emptyStore(),
  /** 从本地文件打开时的文件名（不含扩展名），用作导出文件名 */
  fileBase: "",
  saveTimer: 0,
  settingsTimer: 0,
  treeTimer: 0,
};
let dialogReturnFocus = null;

/* ------------------------------------------------------------------ *
 * 基础 UI
 * ------------------------------------------------------------------ */
function setStatus(text, kind) {
  chromeStatus = text;
  chromeTone = kind === "ok" ? "ok" : kind === "err" ? "err" : "muted";
  syncChrome();
}

function readInput() {
  return ui.input.value;
}

function inputBytes() {
  const text = readInput();
  if (typeof TextEncoder === "function") return new TextEncoder().encode(text).length;
  return text.length;
}

function updateByteInfo(bytes) {
  ui.byteInfo.textContent = bytes === undefined ? formatBytes(inputBytes()) : formatBytes(bytes);
}

function numIndent() {
  return state.indent === "tab" ? 2 : Number(state.indent) || 2;
}

function sourceOptions() {
  return {
    indent: state.indent === "tab" ? "\t" : Number(state.indent) || 2,
    sortKeys: state.sortKeys,
    escapeNonAscii: state.keepEscape,
  };
}

function reportError(error) {
  setStatus(
    "格式错误 · 第 " + error.line + " 行第 " + error.column + " 列：" + error.message + (error.detail ? "（" + error.detail + "）" : ""),
    "err",
  );
}

function parseInput() {
  const result = parseJsonText(readInput());
  if (!result.ok) {
    reportError(result.error);
    return null;
  }
  return result;
}

/* ------------------------------------------------------------------ *
 * 行号
 * ------------------------------------------------------------------ */
function syncGutterScroll() {
  if (ui.lineNo && !ui.lineNo.hidden) ui.lineNo.scrollTop = ui.input.scrollTop;
}

function updateGutter() {
  if (!ui.lineNo) return;
  if (!state.showLineNo) {
    ui.lineNo.hidden = true;
    return;
  }
  ui.lineNo.hidden = false;
  const lines = readInput().split("\n").length;
  if (lines > 4000) {
    ui.lineNo.textContent = "…";
  } else {
    let out = "";
    for (let i = 1; i <= lines; i++) out += i + "\n";
    ui.lineNo.textContent = out.replace(/\n$/, "");
  }
  syncGutterScroll();
}

/* ------------------------------------------------------------------ *
 * 剪贴板
 * ------------------------------------------------------------------ */
async function writeClipboard(text) {
  try {
    await invoke("clipboard_write", { text: text });
    return true;
  } catch (e) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch (inner) {
      return false;
    }
  }
}

async function readClipboard() {
  try {
    return await invoke("clipboard_read");
  } catch (e) {
    try {
      return await navigator.clipboard.readText();
    } catch (inner) {
      return "";
    }
  }
}

/* ------------------------------------------------------------------ *
 * 编辑操作
 * ------------------------------------------------------------------ */
function doFormat() {
  const result = parseInput();
  if (!result) return;
  ui.input.value = formatValue(result.value, sourceOptions());
  afterChange();
  const stats = statsOf(result.value);
  setStatus("已格式化 · " + stats.nodes + " 个节点 · 深度 " + stats.depth, "ok");
}

function doMinify() {
  const result = parseInput();
  if (!result) return;
  const before = inputBytes();
  ui.input.value = minifyText(readInput());
  afterChange();
  setStatus("已压缩：" + formatBytes(before) + " → " + formatBytes(inputBytes()), "ok");
}

function doValidate() {
  const result = parseInput();
  if (!result) return;
  const stats = statsOf(result.value);
  const detail =
    "有效 JSON · " + stats.nodes + " 节点 · 深度 " + stats.depth + " · " + stats.keys + " 个键 · " + formatBytes(stats.bytes);
  if (result.warnings && result.warnings.length) setStatus(detail + " · " + result.warnings[0], "ok");
  else setStatus(detail, "ok");
}

function doEscape() {
  if (!readInput().trim()) {
    setStatus("没有内容可转义", "err");
    return;
  }
  ui.input.value = escapeToJsonString(readInput());
  afterChange();
  setStatus("已转义为 JSON 字符串字面量", "ok");
}

function doUnescape() {
  if (!readInput().trim()) {
    setStatus("没有内容可去转义", "err");
    return;
  }
  ui.input.value = unescapeFromJsonString(readInput());
  afterChange();
  setStatus("已去转义", "ok");
}

async function doCopy() {
  if (state.selectedId && state.root) {
    const node = findNode(state.root, state.selectedId);
    if (node) {
      copySelected("value");
      return;
    }
  }
  const ok = await writeClipboard(readInput());
  setStatus(ok ? "已复制全部内容" : "复制失败", ok ? "ok" : "err");
}

async function doPaste() {
  const text = await readClipboard();
  if (!text) {
    setStatus("剪贴板是空的或没有读取权限", "err");
    return;
  }
  ui.input.value = text;
  afterChange();
  setStatus("已粘贴 " + formatBytes(inputBytes()), "ok");
}

function doClear() {
  ui.input.value = "";
  afterChange();
  setStatus("已清空", "info");
}

function loadSample() {
  ui.input.value = formatValue(SAMPLE, sourceOptions());
  afterChange();
  setStatus("已填入示例数据", "ok");
}

/* ------------------------------------------------------------------ *
 * 导出与复制
 * ------------------------------------------------------------------ */
function isPlainObject(value) {
  return !!value && typeof value === "object" && !Array.isArray(value);
}

function timestampName(ext) {
  const d = new Date();
  const pad = function (n) {
    return String(n).padStart(2, "0");
  };
  const stamp =
    d.getFullYear() + pad(d.getMonth() + 1) + pad(d.getDate()) + "-" + pad(d.getHours()) + pad(d.getMinutes());
  return "json-" + stamp + "." + ext;
}

/** 文件名里不能出现的字符，统一换成中划线。 */
function safeFileBase(name) {
  const cleaned = String(name == null ? "" : name)
    .replace(/[\\/:*?"<>|\r\n\t]+/g, "-")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/^[.\s-]+|[.\s-]+$/g, "");
  return cleaned.slice(0, 60);
}

/** 导出文件名：显式名字 > 打开文件时的文件名 > 时间戳。 */
function exportName(ext, base) {
  const explicit = safeFileBase(base) || safeFileBase(state.fileBase);
  if (explicit) return explicit + "." + ext;
  return timestampName(ext);
}

function byteLength(text) {
  if (typeof TextEncoder === "function") return new TextEncoder().encode(text).length;
  return text.length;
}

function buildExport(kind) {
  const result = parseInput();
  if (!result) return null;
  const value = result.value;
  if (kind === "json") return { text: formatValue(value, sourceOptions()), mime: "application/json", ext: "json" };
  if (kind === "min") return { text: minifyText(readInput()), mime: "application/json", ext: "json" };
  if (kind === "txt") return { text: formatValue(value, { indent: 2 }), mime: "text/plain", ext: "txt" };
  if (kind === "csv") {
    const rows = Array.isArray(value) ? value : [value];
    if (!rows.every(isPlainObject)) throw new Error("CSV 导出需要对象或对象数组");
    return { text: toCsv(Array.isArray(value) ? value : rows[0]), mime: "text/csv", ext: "csv" };
  }
  if (kind === "xml") return { text: toXml(value, { indent: numIndent() }), mime: "application/xml", ext: "xml" };
  return { text: toYaml(value, { indent: numIndent() }), mime: "text/yaml", ext: "yaml" };
}

function downloadText(file, base) {
  const name = exportName(file.ext, base);
  try {
    const blob = new Blob([file.text], { type: file.mime + ";charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    link.style.display = "none";
    document.body.appendChild(link);
    link.click();
    setTimeout(function () {
      URL.revokeObjectURL(url);
      link.remove();
    }, 4000);
    setStatus("已导出 " + name + "（" + formatBytes(blob.size) + "）", "ok");
  } catch (e) {
    setStatus("导出失败：" + msg(e) + "，可以改用复制", "err");
  }
}

function runExport(kind) {
  let file = null;
  try {
    file = buildExport(kind);
  } catch (e) {
    setStatus("导出失败：" + msg(e), "err");
    return;
  }
  if (!file) return;
  downloadText(file);
}

async function copyExport(kind) {
  let text = "";
  try {
    if (kind === "escape") {
      if (!readInput().trim()) throw new Error("左侧没有内容");
      text = escapeToJsonString(readInput());
    } else {
      const file = buildExport(kind);
      if (!file) return;
      text = file.text;
    }
  } catch (e) {
    setStatus("生成 " + kind.toUpperCase() + " 失败：" + msg(e), "err");
    return;
  }
  const ok = await writeClipboard(text);
  setStatus(ok ? "已复制为 " + kind.toUpperCase() + "（" + formatBytes(byteLength(text)) + "）" : "复制失败", ok ? "ok" : "err");
}

/* ------------------------------------------------------------------ *
 * 树形视图
 * ------------------------------------------------------------------ */
function collapsedForLevel(root, level) {
  const set = new Set();
  for (const row of flattenVisible(root, null)) {
    if (row.hasChildren && row.depth + 1 > level) set.add(row.node.id);
  }
  return set;
}

function renderTreePlaceholder() {
  ui.treeBox.textContent = "";
  const box = document.createElement("div");
  box.className = "tree-empty";
  const icon = document.createElement("span");
  icon.className = "tree-empty-ico";
  icon.setAttribute("aria-hidden", "true");
  icon.textContent = "\ue8a5";
  const title = document.createElement("strong");
  title.textContent = "树形结果会显示在这里";
  const note = document.createElement("span");
  note.textContent = "输入有效 JSON 后，可逐层展开、搜索并复制任意节点。";
  box.append(icon, title, note);
  ui.treeBox.appendChild(box);
}

function ensureTree() {
  const text = readInput();
  if (state.root && state.rootText === text) return state.root;
  state.rootText = text;
  if (!text.trim()) {
    state.root = null;
    renderTreePlaceholder();
    return null;
  }
  const result = parseJsonText(text);
  if (!result.ok) {
    state.root = null;
    ui.treeBox.textContent = "";
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = "第 " + result.error.line + " 行第 " + result.error.column + " 列：" + result.error.message;
    ui.treeBox.appendChild(empty);
    return null;
  }
  state.root = buildTree(result.value);
  return state.root;
}

function toggleNode(id) {
  if (state.collapsed.has(id)) state.collapsed.delete(id);
  else state.collapsed.add(id);
  renderTreePanel();
}

function selectTreeRow(id) {
  state.selectedId = id;
  // 只切选中样式，不重建 DOM：否则双击的第二击会落到新节点上，dblclick 收不到
  for (const row of ui.treeBox.querySelectorAll(".tree-row")) {
    row.classList.toggle("is-selected", row.dataset.id === id);
  }
  const node = state.root ? findNode(state.root, id) : null;
  if (node) setStatus("已选中 " + node.path + " · 右键可复制键名/值/路径", "info");
}

function setSubtreeCollapsed(id, shouldCollapse) {
  const root = ensureTree();
  if (!root) return;
  const start = findNode(root, id);
  if (!start) return;
  let changed = 0;
  const stack = [start];
  while (stack.length) {
    const current = stack.pop();
    if (current.children && current.children.length) {
      if (shouldCollapse) state.collapsed.add(current.id);
      else state.collapsed.delete(current.id);
      changed += 1;
      for (const child of current.children) stack.push(child);
    }
  }
  renderTreePanel();
  setStatus((shouldCollapse ? "已折叠 " : "已展开 ") + changed + " 个节点", "info");
}

function renderTreePanel() {
  const root = ensureTree();
  if (!root) return;
  ui.treeBox.textContent = "";
  const built = buildTreeRows(root, { collapsed: state.collapsed, filter: state.filter });
  renderTree(ui.treeBox, built, {
    selectedId: state.selectedId,
    onToggle: toggleNode,
    onSelect: selectTreeRow,
  });
}

function scheduleTreeRender() {
  clearTimeout(state.treeTimer);
  state.treeTimer = setTimeout(renderTreePanel, 160);
}

function expandAll() {
  state.collapsed = new Set();
  ui.selLevel.value = "0";
  renderTreePanel();
  setStatus("已展开全部节点", "info");
}

function collapseAll() {
  const root = ensureTree();
  if (!root) return;
  state.collapsed = new Set();
  for (const row of flattenVisible(root, null)) {
    if (row.hasChildren) state.collapsed.add(row.node.id);
  }
  renderTreePanel();
  setStatus("已折叠全部子节点", "info");
}

function applyLevel(level) {
  const root = ensureTree();
  if (!root) return;
  const depth = Number(level) || 0;
  state.collapsed = depth <= 0 ? new Set() : collapsedForLevel(root, depth);
  renderTreePanel();
  setStatus(depth <= 0 ? "已展开全部节点" : "已折叠到第 " + depth + " 层", "info");
}

function runFilter(query) {
  const root = ensureTree();
  if (!root) return;
  state.filter = filterTree(root, query);
  renderTreePanel();
  if (state.filter.active) setStatus("搜索命中 " + state.filter.matched.size + " 个节点", "info");
}

async function copySelected(nodeText) {
  const root = ensureTree();
  if (!root || !state.selectedId) {
    setStatus("先在树里选中一个节点", "err");
    return;
  }
  const node = findNode(root, state.selectedId);
  if (!node) {
    setStatus("节点已失效，请重新选中", "err");
    return;
  }
  const text = nodeText === "path" ? node.path : nodeValueText(node, numIndent());
  const ok = await writeClipboard(text);
  setStatus(ok ? "已复制" + (nodeText === "path" ? "路径 " : "值 ") + node.path : "复制失败", ok ? "ok" : "err");
}

/* ------------------------------------------------------------------ *
 * 比对
 * ------------------------------------------------------------------ */
function runDiff(mode) {
  if (mode === "json") {
    const left = parseJsonText(ui.diffA.value);
    if (!left.ok) {
      setStatus("左侧 JSON 无效：第 " + left.error.line + " 行 " + left.error.message, "err");
      return;
    }
    const right = parseJsonText(ui.diffB.value);
    if (!right.ok) {
      setStatus("右侧 JSON 无效：第 " + right.error.line + " 行 " + right.error.message, "err");
      return;
    }
    const result = diffValues(left.value, right.value);
    renderChangeList(ui.diffBox, result);
    if (!result.changes.length) setStatus("两份 JSON 结构完全一致", "ok");
    else
      setStatus(
        "结构差异 " +
          result.stats.total +
          " 处 · 新增 " +
          result.stats.added +
          " · 删除 " +
          result.stats.removed +
          " · 修改 " +
          result.stats.changed,
        "info",
      );
    return;
  }
  const result = diffLines(ui.diffA.value, ui.diffB.value);
  renderLineDiff(ui.diffBox, result);
  setStatus(
    "文本差异 · 新增 " + result.stats.added + " 行 · 删除 " + result.stats.removed + " 行 · 相同 " + result.stats.same + " 行",
    "info",
  );
}

function swapDiff() {
  const tmp = ui.diffA.value;
  ui.diffA.value = ui.diffB.value;
  ui.diffB.value = tmp;
  ui.diffBox.textContent = "";
  setStatus("已交换左右内容", "info");
}

/* ------------------------------------------------------------------ *
 * 其它格式 → JSON
 * ------------------------------------------------------------------ */
function importAs(format) {
  const source = readInput().trim();
  if (!source) {
    setStatus("左侧还没有内容", "err");
    return;
  }
  let value;
  try {
    if (format === "xml") value = fromXml(source);
    else if (format === "yaml") value = fromYaml(source);
    else value = fromCsv(source);
  } catch (e) {
    setStatus("导入失败：" + msg(e), "err");
    return;
  }
  ui.input.value = formatValue(value, sourceOptions());
  afterChange();
  setStatus("已把 " + format.toUpperCase() + " 转成 JSON", "ok");
}

/* ------------------------------------------------------------------ *
 * 文档与快照
 * ------------------------------------------------------------------ */
function ago(at) {
  const diff = Date.now() - Number(at || 0);
  if (!Number.isFinite(diff) || diff < 0) return "";
  const minute = 60000;
  if (diff < minute) return "刚刚";
  if (diff < 60 * minute) return Math.round(diff / minute) + " 分钟前";
  if (diff < 24 * 60 * minute) return Math.round(diff / (60 * minute)) + " 小时前";
  return Math.round(diff / (24 * 60 * minute)) + " 天前";
}

function rowButton(text, action, id) {
  const button = document.createElement("button");
  button.className = "btn";
  button.type = "button";
  button.textContent = text;
  button.dataset.act = action;
  button.dataset.id = id;
  return button;
}

function renderSnaps() {
  ui.snapList.textContent = "";
  const title = document.createElement("div");
  title.className = "list-title";
  title.textContent = "快照 " + state.store.snapshots.length + " / 20";
  ui.snapList.appendChild(title);
  if (!state.store.snapshots.length) {
    const empty = document.createElement("div");
    empty.className = "empty";
    empty.textContent = "点「记录快照」留一份历史版本";
    ui.snapList.appendChild(empty);
    return;
  }
  const list = state.store.snapshots.slice().reverse();
  for (const snap of list) {
    const row = document.createElement("div");
    row.className = "doc-row";
    const name = document.createElement("span");
    name.className = "doc-name";
    name.textContent = snap.label || "快照";
    const meta = document.createElement("span");
    meta.className = "doc-meta";
    meta.textContent = formatBytes(byteLength(snap.text)) + " · " + ago(snap.at);
    row.appendChild(name);
    row.appendChild(meta);
    row.appendChild(rowButton("恢复", "restore", snap.id));
    const drop = rowButton("删除", "drop", snap.id);
    drop.setAttribute("aria-label", "删除快照");
    row.appendChild(drop);
    ui.snapList.appendChild(row);
  }
}

function renderStorePanel() {
  renderSnaps();
}

function openFilePicker() {
  if (!ui.fileOpen) return;
  ui.fileOpen.value = "";
  ui.fileOpen.click();
}

function bindFileOpen() {
  if (!ui.fileOpen) return;
  ui.fileOpen.addEventListener("change", function () {
    const file = ui.fileOpen.files && ui.fileOpen.files[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = function () {
      const text = String(reader.result == null ? "" : reader.result);
      state.fileBase = safeFileBase(file.name.replace(/\.[^.]+$/, ""));
      applyLoaded(text, "已打开文件「" + file.name + "」（" + formatBytes(file.size) + "）");
    };
    reader.onerror = function () {
      setStatus("读取文件失败：" + file.name, "err");
    };
    reader.readAsText(file);
  });
}

function closeHelp() {
  ui.helpDialog.hidden = true;
  dialogReturnFocus?.focus?.();
  dialogReturnFocus = null;
}

function helpRow(keys, text) {
  const dt = document.createElement("dt");
  dt.textContent = keys;
  const dd = document.createElement("dd");
  dd.textContent = text;
  return [dt, dd];
}

function openHelp() {
  dialogReturnFocus = document.activeElement;
  const body = ui.helpBody;
  body.textContent = "";
  const dl = document.createElement("dl");
  const rows = [
    ["Ctrl + Enter", "格式化当前内容（比对页则重新比对）"],
    ["Ctrl + S", "把当前内容记录成一条快照"],
    ["Ctrl + O", "打开本地 JSON / 文本文件"],
    ["Ctrl + 0", "字号恢复自适应"],
    ["Ctrl + + / -", "逐 1px 调整字号"],
    ["Esc", "关闭菜单与对话框"],
    ["双击树行", "展开 / 折叠该节点"],
    ["右键", "树行、编辑区、空白处各有独立菜单"],
  ];
  for (const row of rows) for (const node of helpRow(row[0], row[1])) dl.appendChild(node);
  body.appendChild(dl);

  const about = document.createElement("p");
  about.className = "help-about";
  about.textContent =
    "JSON 工具 v" +
    APP_VERSION +
    " · 本地存储 " +
    formatBytes(storeBytes(state.store)) +
    " / " +
    formatBytes(STORE_LIMIT_BYTES) +
    " · 快照 " +
    state.store.snapshots.length +
    " / " +
    MAX_SNAPSHOTS;
  body.appendChild(about);

  ui.helpDialog.hidden = false;
  $("btnCloseHelp").focus();
}

function openHistory() {
  dialogReturnFocus = document.activeElement;
  ui.historyDialog.hidden = false;
  renderStorePanel();
  $("btnCloseHistory").focus();
}

function closeHistory() {
  ui.historyDialog.hidden = true;
  dialogReturnFocus?.focus?.();
  dialogReturnFocus = null;
}

function dropSnap(id) {
  state.store = Object.assign({}, state.store, {
    snapshots: state.store.snapshots.filter(function (snap) {
      return snap.id !== id;
    }),
  });
  renderStorePanel();
  persistNow();
  setStatus("已删除快照", "info");
}

function applyLoaded(text, note) {
  ui.input.value = text;
  afterChange();
  closeHistory();
  switchView("edit");
  setStatus(note, "ok");
}

function restoreSnap(id) {
  const snap = state.store.snapshots.find(function (item) {
    return item.id === id;
  });
  if (!snap) return;
  applyLoaded(snap.text, "已恢复快照");
}

async function takeSnapshot() {
  const text = readInput();
  if (!text.trim()) {
    setStatus("左侧没有内容可记录快照", "err");
    return;
  }
  const result = addSnapshot(state.store, { text: text, at: Date.now() });
  if (result.skipped) {
    setStatus("与最新快照相同，没有重复记录", "info");
    return;
  }
  state.store = result.store;
  renderStorePanel();
  await persistNow();
  setStatus("已记录快照", "ok");
}

async function wipeStore() {
  const settings = state.store.settings;
  state.store = emptyStore();
  state.store.settings = settings || state.store.settings;
  renderStorePanel();
  await persistNow();
  setStatus("已清空快照、草稿与旧文档数据（设置保留）", "info");
}

/* ------------------------------------------------------------------ *
 * 持久化
 * ------------------------------------------------------------------ */
function syncSettings() {
  state.store.settings = {
    indent: state.indent,
    autoSave: state.autoSave,
    sortKeys: state.sortKeys,
    keepEscape: state.keepEscape,
    showLineNo: state.showLineNo,
    fontSize: state.fontSize,
    tab: state.view,
  };
}

async function persistNow() {
  clearTimeout(state.saveTimer);
  state.saveTimer = 0;
  syncSettings();
  const result = await storage.save(state.store);
  if (!result.ok) {
    setStatus("存储失败：" + result.error + "（已自动裁剪到上限内）", "err");
    return result;
  }
  if (storeBytes(state.store) > STORE_LIMIT_BYTES * 0.9) {
    setStatus("存储已接近 1 MB 上限，旧快照会被自动丢弃", "info");
  }
  return result;
}

function schedulePersist() {
  if (!state.autoSave) return;
  clearTimeout(state.saveTimer);
  state.saveTimer = setTimeout(function () {
    const result = setSession(state.store, readInput(), Date.now());
    state.store = result.store;
    persistNow();
  }, 600);
}

/** 设置项独立落盘：草稿自动保存关掉时也要记住缩进、页签等。 */
function scheduleSaveSettings() {
  clearTimeout(state.settingsTimer);
  state.settingsTimer = setTimeout(function () {
    syncSettings();
    storage.save(state.store).then(function (result) {
      if (!result.ok) setStatus("存储设置失败：" + result.error, "err");
    });
  }, 400);
}

/* ------------------------------------------------------------------ *
 * 视图切换与变更
 * ------------------------------------------------------------------ */
function closeMenus() {
  if (ui.exportMenu) ui.exportMenu.hidden = true;
  if (ui.moreMenu) ui.moreMenu.hidden = true;
  if (ui.ctxMenu) ui.ctxMenu.hidden = true;
  ui.btnExport?.setAttribute("aria-expanded", "false");
  ui.btnMore?.setAttribute("aria-expanded", "false");
}

/** 把工具栏下拉菜单贴到按钮下方；越界就翻到上方。菜单是 fixed，不受工具栏裁切。 */
function placeMenu(menu, anchor) {
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  const box = anchor.getBoundingClientRect();
  const width = rect.width || 160;
  const height = rect.height || 160;
  let left = box.right - width;
  if (left < 4) left = 4;
  if (left + width > window.innerWidth - 4) left = Math.max(4, window.innerWidth - width - 4);
  let top = box.bottom + 2;
  if (top + height > window.innerHeight - 4) top = Math.max(4, box.top - 2 - height);
  menu.style.left = left + "px";
  menu.style.top = top + "px";
}

/* ------------------------------------------------------------------ *
 * 右键菜单
 * ------------------------------------------------------------------ */
function openContextMenu(items, x, y) {
  const menu = ui.ctxMenu;
  if (!menu) return;
  menu.textContent = "";
  let count = 0;
  for (const item of items) {
    if (!item) continue;
    if (item.sep) {
      const sep = document.createElement("div");
      sep.className = "ctx-sep";
      menu.appendChild(sep);
      continue;
    }
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = item.label;
    if (item.hint) {
      const hint = document.createElement("span");
      hint.className = "ctx-hint";
      hint.textContent = item.hint;
      button.appendChild(hint);
    }
    button.disabled = !!item.disabled;
    button.addEventListener("click", function () {
      closeMenus();
      item.run();
    });
    menu.appendChild(button);
    count += 1;
  }
  if (!count) return;
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  const width = rect.width || 168;
  const height = rect.height || 120;
  const left = Math.max(4, Math.min(x, window.innerWidth - width - 4));
  const top = Math.max(4, Math.min(y, window.innerHeight - height - 4));
  menu.style.left = Math.round(left) + "px";
  menu.style.top = Math.round(top) + "px";
}

async function copyText(text, label) {
  const ok = await writeClipboard(text);
  setStatus(ok ? "已复制" + (label ? " " + label : "") : "复制失败", ok ? "ok" : "err");
}

function treeMenuItems(id) {
  const root = ensureTree();
  if (!root) return [];
  const node = findNode(root, id);
  if (!node) return [];
  const children = node.children || [];
  const hasChildren = children.length > 0;
  const collapsed = state.collapsed.has(id);
  const indent = numIndent();
  return [
    { label: "复制键名", hint: node.key, run: () => copyText(node.key, "键名") },
    { label: "复制值", run: () => copyText(nodeValueText(node, indent), "值 " + node.path) },
    { label: "复制键值对", run: () => copyText(JSON.stringify(node.key) + ": " + nodeValueText(node, indent), "键值对") },
    { label: "复制路径", hint: node.path.length > 18 ? "…" : node.path, run: () => copyText(node.path, "路径") },
    hasChildren ? { sep: true } : null,
    hasChildren ? { label: collapsed ? "展开此节点" : "折叠此节点", run: () => toggleNode(id) } : null,
    hasChildren ? { label: "展开此节点及下级", run: () => setSubtreeCollapsed(id, false) } : null,
    hasChildren ? { label: "折叠此节点及下级", run: () => setSubtreeCollapsed(id, true) } : null,
    { sep: true },
    { label: "复制整份 JSON", run: () => copyText(formatValue(state.root.value, sourceOptions()), "整份 JSON") },
  ].filter(Boolean);
}

function fieldMenuItems(field) {
  const hasSelection = typeof field.selectionStart === "number" && field.selectionStart !== field.selectionEnd;
  return [
    { label: hasSelection ? "复制选中" : "复制全部", run: () => copyText(selectedFieldText(field), "") },
    { label: "剪切选中", disabled: !hasSelection, run: () => cutField(field) },
    { label: "粘贴", run: () => pasteIntoField(field) },
    { label: "全选", run: () => { field.focus(); field.select(); } },
    { sep: true },
    { label: "清空", run: () => setFieldValue(field, "") },
  ];
}

function pageMenuItems() {
  return [
    { label: "格式化", run: doFormat },
    { label: "压缩", run: doMinify },
    { label: "粘贴到编辑区", run: doPaste },
    { label: "清空编辑区", run: doClear },
    { sep: true },
    { label: "展开全部树节点", run: expandAll },
    { label: "折叠全部树节点", run: collapseAll },
  ];
}

function selectedFieldText(field) {
  if (typeof field.selectionStart !== "number") return field.value;
  const text = field.value.slice(field.selectionStart, field.selectionEnd);
  return text || field.value;
}

function setFieldValue(field, text) {
  field.value = text;
  field.selectionStart = field.selectionEnd = text.length;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.focus();
}

async function pasteIntoField(field) {
  const text = await readClipboard();
  if (!text) {
    setStatus("剪贴板是空的或没有读取权限", "err");
    return;
  }
  const start = typeof field.selectionStart === "number" ? field.selectionStart : field.value.length;
  const end = typeof field.selectionEnd === "number" ? field.selectionEnd : start;
  field.value = field.value.slice(0, start) + text + field.value.slice(end);
  field.selectionStart = field.selectionEnd = start + text.length;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.focus();
  setStatus("已粘贴 " + formatBytes(byteLength(text)), "ok");
}

async function cutField(field) {
  const text = selectedFieldText(field);
  if (!text) return;
  const ok = await writeClipboard(text);
  if (!ok) {
    setStatus("复制失败", "err");
    return;
  }
  const start = field.selectionStart;
  const end = field.selectionEnd;
  field.value = field.value.slice(0, start) + field.value.slice(end);
  field.selectionStart = field.selectionEnd = start;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.focus();
  setStatus("已剪切", "ok");
}

function bindContextMenu() {
  document.addEventListener("contextmenu", function (event) {
    const target = event.target;
    const closest = (selector) => (target && target.closest ? target.closest(selector) : null);
    // 接管整个插件的右键，屏蔽 WebView2 默认菜单
    event.preventDefault();
    closeMenus();
    const row = closest("#treeBox .tree-row");
    if (row) {
      selectTreeRow(row.dataset.id);
      openContextMenu(treeMenuItems(row.dataset.id), event.clientX, event.clientY);
      return;
    }
    const field = closest("textarea, input");
    if (field && field.type !== "range" && field.type !== "checkbox" && field.type !== "radio") {
      openContextMenu(fieldMenuItems(field), event.clientX, event.clientY);
      return;
    }
    openContextMenu(pageMenuItems(), event.clientX, event.clientY);
  });

  document.addEventListener("scroll", function () {
    if (ui.ctxMenu && !ui.ctxMenu.hidden) closeMenus();
  }, true);
}

function switchView(view) {
  state.view = VIEWS.indexOf(view) >= 0 ? view : "edit";
  for (const name of VIEWS) {
    const button = document.querySelector('.tab[data-view="' + name + '"]');
    if (button) {
      const active = name === state.view;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", String(active));
      button.tabIndex = active ? 0 : -1;
    }
    const section = $("view-" + name);
    if (section) section.hidden = name !== state.view;
  }
  closeMenus();
  if (state.view === "edit") renderTreePanel();
  updateByteInfo();
  scheduleSaveSettings();
  syncChrome();
}

function afterChange() {
  state.root = null;
  state.rootText = null;
  state.filter = { active: false, matched: new Set(), visible: new Set() };
  state.selectedId = null;
  if (ui.treeSearch) ui.treeSearch.value = "";
  updateGutter();
  updateByteInfo();
  if (state.view === "edit") scheduleTreeRender();
  schedulePersist();
}

/* ------------------------------------------------------------------ *
 * 绑定
 * ------------------------------------------------------------------ */
function cacheElements() {
  ui.tabs = $("tabs");
  ui.byteInfo = $("byteInfo");
  ui.input = $("input");
  ui.lineNo = $("lineNo");
  ui.chkLineNo = $("chkLineNo");
  ui.chkEscape = $("chkEscape");
  ui.selIndent = $("selIndent");
  ui.chkSort = $("chkSort");
  ui.rngFont = $("rngFont");
  ui.fontVal = $("fontVal");
  ui.chkAuto = $("chkAuto");
  ui.exportMenu = $("exportMenu");
  ui.moreMenu = $("moreMenu");
  // 工具栏是 overflow 滚动容器，会裁掉里面的下拉；把下拉挂到 body 上再 fixed 定位。
  for (const menu of [ui.exportMenu, ui.moreMenu]) {
    if (menu && menu.parentNode !== document.body) document.body.appendChild(menu);
  }
  ui.btnExport = $("btnExport");
  ui.btnMore = $("btnMore");
  ui.treeBox = $("treeBox");
  ui.treeSearch = $("treeSearch");
  ui.selLevel = $("selLevel");
  ui.diffA = $("diffA");
  ui.diffB = $("diffB");
  ui.diffBox = $("diffBox");
  ui.snapList = $("snapList");
  ui.historyDialog = $("historyDialog");
  ui.fileOpen = $("fileOpen");
  ui.helpDialog = $("helpDialog");
  ui.helpBody = $("helpBody");
  ui.ctxMenu = $("ctxMenu");
  ui.split = $("split");
  ui.paneSrc = $("paneSrc");
  ui.splitter = $("splitter");
}

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "JSON 工具",
    badge: "仅本地处理",
    tabs: CHROME_TABS,
    activeTab: state.view,
    footerItems: [
      { keys: ["Ctrl", "Enter"], label: "格式化" },
      { keys: ["Ctrl", "1/2"], label: "切换" },
    ],
    footerStatus: chromeStatus,
    footerTone: chromeTone,
  });
}

function bindTabs() {
  if (!ui.tabs) return;
  ui.tabs.addEventListener("click", function (event) {
    const button = event.target.closest(".tab");
    if (button) switchView(button.dataset.view);
  });
  ui.tabs.addEventListener("keydown", function (event) {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    const tabs = Array.from(ui.tabs.querySelectorAll(".tab"));
    const index = tabs.indexOf(document.activeElement);
    if (index < 0) return;
    event.preventDefault();
    const next = (index + (event.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    tabs[next].focus();
    switchView(tabs[next].dataset.view);
  });
}

function bindSplitter() {
  let dragging = false;
  ui.splitter.addEventListener("mousedown", function (event) {
    dragging = true;
    event.preventDefault();
    ui.splitter.classList.add("is-dragging");
    const rect = ui.split.getBoundingClientRect();
    const move = function (moveEvent) {
      if (!dragging) return;
      const ratio = ((moveEvent.clientX - rect.left) / rect.width) * 100;
      const clamped = Math.min(78, Math.max(20, ratio));
      ui.paneSrc.style.flex = "0 0 " + clamped.toFixed(1) + "%";
    };
    const up = function () {
      dragging = false;
      ui.splitter.classList.remove("is-dragging");
      document.removeEventListener("mousemove", move);
      document.removeEventListener("mouseup", up);
    };
    document.addEventListener("mousemove", move);
    document.addEventListener("mouseup", up);
  });
}

function handleMenuAction(act) {
  if (act === "validate") doValidate();
  else if (act === "escape") doEscape();
  else if (act === "unescape") doUnescape();
  else if (act === "paste") doPaste();
  else if (act === "clear") doClear();
  else if (act === "sample") loadSample();
  else if (act === "history") openHistory();
  else if (act === "snapshot") takeSnapshot();
  else if (act === "open-file") openFilePicker();
  else if (act === "help") openHelp();
  else if (act === "import-xml") importAs("xml");
  else if (act === "import-yaml") importAs("yaml");
  else if (act === "import-csv") importAs("csv");
  else if (act === "copy-value") copySelected("value");
  else if (act === "copy-path") copySelected("path");
}

function bindEditor() {
  $("btnFormat").addEventListener("click", doFormat);
  $("btnMinify").addEventListener("click", doMinify);
  $("btnExpand").addEventListener("click", expandAll);
  $("btnCollapse").addEventListener("click", collapseAll);
  $("btnCopy").addEventListener("click", doCopy);

  ui.input.addEventListener("input", afterChange);
  ui.input.addEventListener("scroll", syncGutterScroll);

  ui.chkLineNo.addEventListener("change", function () {
    state.showLineNo = ui.chkLineNo.checked;
    updateGutter();
    scheduleSaveSettings();
  });

  ui.chkEscape.addEventListener("change", function () {
    state.keepEscape = ui.chkEscape.checked;
    scheduleSaveSettings();
    setStatus(state.keepEscape ? "格式化时把非 ASCII 字符写成转义序列" : "格式化时保留原始字符", "info");
  });

  ui.selIndent.addEventListener("change", function () {
    const raw = ui.selIndent.value;
    state.indent = raw === "tab" ? "tab" : Number(raw) || 2;
    scheduleSaveSettings();
    setStatus("缩进：" + (state.indent === "tab" ? "Tab" : state.indent + " 空格"), "info");
  });

  ui.chkSort.addEventListener("change", function () {
    state.sortKeys = ui.chkSort.checked;
    scheduleSaveSettings();
    setStatus(state.sortKeys ? "格式化时按字母序排列键" : "格式化时保留原始键序", "info");
  });

  ui.chkAuto.addEventListener("change", function () {
    state.autoSave = ui.chkAuto.checked;
    scheduleSaveSettings();
    setStatus(state.autoSave ? "自动保存草稿已开启" : "自动保存草稿已关闭", "info");
  });

  ui.btnExport.addEventListener("click", function (event) {
    event.stopPropagation();
    const next = ui.exportMenu.hidden;
    closeMenus();
    if (next) {
      placeMenu(ui.exportMenu, ui.btnExport);
      ui.btnExport.setAttribute("aria-expanded", "true");
    }
  });

  ui.btnMore.addEventListener("click", function (event) {
    event.stopPropagation();
    const next = ui.moreMenu.hidden;
    closeMenus();
    if (next) {
      placeMenu(ui.moreMenu, ui.btnMore);
      ui.btnMore.setAttribute("aria-expanded", "true");
    }
  });

  ui.exportMenu.addEventListener("click", function (event) {
    const download = event.target.closest("button[data-export]");
    if (download) {
      closeMenus();
      runExport(download.dataset.export);
      return;
    }
    const copy = event.target.closest("button[data-copy]");
    if (copy) {
      closeMenus();
      copyExport(copy.dataset.copy);
    }
  });

  ui.moreMenu.addEventListener("click", function (event) {
    const button = event.target.closest("button[data-act]");
    if (!button) return;
    closeMenus();
    handleMenuAction(button.dataset.act);
  });

  document.addEventListener("click", function (event) {
    if (!event.target.closest(".menu-wrap")) closeMenus();
  });

  bindSplitter();
}

function bindTree() {
  ui.selLevel.addEventListener("change", function () {
    applyLevel(ui.selLevel.value);
  });
  ui.treeSearch.addEventListener("input", function () {
    runFilter(ui.treeSearch.value);
  });
}

function bindDiff() {
  $("btnDiffJson").addEventListener("click", function () {
    runDiff("json");
  });
  $("btnDiffText").addEventListener("click", function () {
    runDiff("text");
  });
  $("btnSwap").addEventListener("click", swapDiff);

  $("view-diff").addEventListener("click", function (event) {
    const mini = event.target.closest("[data-fill]");
    if (!mini) return;
    const target = mini.dataset.fill === "a" ? ui.diffA : ui.diffB;
    target.value = readInput();
    setStatus("已填入编辑页内容", "info");
  });
}

function bindHistory() {
  $("btnSnapshot").addEventListener("click", takeSnapshot);
  $("btnWipe").addEventListener("click", wipeStore);
  $("btnCloseHistory").addEventListener("click", closeHistory);
  ui.historyDialog.addEventListener("click", function (event) {
    if (event.target === ui.historyDialog) closeHistory();
  });

  ui.snapList.addEventListener("click", function (event) {
    const button = event.target.closest("button[data-act]");
    if (!button) return;
    if (button.dataset.act === "restore") restoreSnap(button.dataset.id);
    else dropSnap(button.dataset.id);
  });

  $("btnCloseHelp").addEventListener("click", closeHelp);
  ui.helpDialog.addEventListener("click", function (event) {
    if (event.target === ui.helpDialog) closeHelp();
  });
}

function bindKeys() {
  document.addEventListener("keydown", function (event) {
    if (event.key === "Escape") {
      closeMenus();
      if (!ui.historyDialog.hidden) closeHistory();
      if (!ui.helpDialog.hidden) closeHelp();
      return;
    }
    if (!(event.ctrlKey || event.metaKey)) return;
    if (event.key === "Enter") {
      event.preventDefault();
      if (state.view === "diff") runDiff("json");
      else doFormat();
    } else if (event.key.toLowerCase() === "s") {
      event.preventDefault();
      takeSnapshot();
    } else if (event.key.toLowerCase() === "o") {
      event.preventDefault();
      openFilePicker();
    } else if (event.key === "0") {
      event.preventDefault();
      autoFontSize();
    } else if (event.key === "=" || event.key === "+" || event.key === "-") {
      event.preventDefault();
      const base = state.fontSize === null ? contentFontPx() : state.fontSize;
      changeFontSize(base + (event.key === "-" ? -1 : 1));
    }
  });
}

function contentFontPx() {
  const raw = getComputedStyle(document.documentElement).getPropertyValue("--json-content-size");
  const px = Math.round(parseFloat(raw));
  return Number.isFinite(px) && px > 0 ? px : FONT_DEFAULT;
}

function applyFontSize(px) {
  const root = document.documentElement;
  // 字号只影响 JSON 内容，不改变根字号，因此工具栏、菜单和状态栏保持稳定。
  root.style.removeProperty("font-size");
  if (typeof px === "number") {
    state.fontSize = px;
    root.style.setProperty("--json-content-size", px + "px");
  } else {
    state.fontSize = null;
    root.style.removeProperty("--json-content-size");
  }
  const current = state.fontSize === null ? contentFontPx() : state.fontSize;
  if (ui.rngFont) {
    ui.rngFont.value = String(current);
    ui.rngFont.title = "字号 " + current + "px，双击恢复自动（Ctrl+0）";
  }
  if (ui.fontVal) ui.fontVal.textContent = String(current);
}

function changeFontSize(next) {
  const px = Math.min(FONT_MAX, Math.max(FONT_MIN, Math.round(next)));
  applyFontSize(px);
  setStatus("字号 " + px + "px", "info");
  scheduleSaveSettings();
}

function autoFontSize() {
  applyFontSize(null);
  setStatus("JSON 字号自动 " + contentFontPx() + "px", "info");
  scheduleSaveSettings();
}

function bindZoom() {
  if (!ui.rngFont) return;
  ui.rngFont.addEventListener("input", function () {
    changeFontSize(Number(ui.rngFont.value));
  });
  ui.rngFont.addEventListener("dblclick", autoFontSize);
}

function applySettings() {
  const settings = state.store.settings || {};
  state.indent = settings.indent === 4 || settings.indent === "tab" ? settings.indent : 2;
  state.sortKeys = !!settings.sortKeys;
  state.autoSave = settings.autoSave !== false;
  state.keepEscape = !!settings.keepEscape;
  state.showLineNo = settings.showLineNo !== false;
  // undefined = 从未设置过 → 默认 14px；null = 用户显式恢复默认 JSON 字号
  const savedFont = Number(settings.fontSize);
  const validFont = Number.isFinite(savedFont) && savedFont >= FONT_MIN && savedFont <= FONT_MAX;
  if (validFont) applyFontSize(savedFont);
  else applyFontSize(settings.fontSize === null ? null : FONT_DEFAULT);
  ui.selIndent.value = String(state.indent);
  ui.chkSort.checked = state.sortKeys;
  ui.chkAuto.checked = state.autoSave;
  ui.chkEscape.checked = state.keepEscape;
  ui.chkLineNo.checked = state.showLineNo;
  switchView(VIEWS.indexOf(settings.tab) >= 0 ? settings.tab : "edit");
}

async function boot() {
  initTheme();
  cacheElements();
  bindTabs();
  bindEditor();
  bindTree();
  bindDiff();
  bindHistory();
  bindFileOpen();
  bindZoom();
  window.KitovaChrome?.onTab((id) => switchView(id));
  syncChrome();
  bindContextMenu();
  bindKeys();

  state.store = await storage.load();
  applySettings();
  if (state.store.session && state.store.session.text) {
    ui.input.value = state.store.session.text;
    afterChange();
    setStatus("已恢复上次的草稿（" + formatBytes(inputBytes()) + "）", "info");
  } else {
    updateGutter();
    setStatus("就绪 · 左侧粘贴 JSON，Ctrl+Enter 格式化", "info");
  }
  window.KitovaQuickInput?.onAvailable(async function (input) {
    try {
      const payload = await invoke("quick_input_take", { id: input.id });
      const text = payload && typeof payload.text === "string" ? payload.text : "";
      if (!text) {
        setStatus("快捷面板中没有可载入的文本", "err");
        return;
      }
      ui.input.value = text;
      switchView("edit");
      afterChange();
      setStatus("已载入快捷面板内容 · " + formatBytes(inputBytes()), "ok");
    } catch (e) {
      setStatus("读取快捷面板内容失败：" + msg(e), "err");
    }
  });
  renderStorePanel();
}

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
else boot();
