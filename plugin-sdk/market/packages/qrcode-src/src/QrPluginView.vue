<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "./api";
import { useToast } from "./useToast";
import { useHostEvents } from "./useHostEvents";
import QrGeneratorForm from "./components/qr/QrGeneratorForm.vue";
import QrStylePanel from "./components/qr/QrStylePanel.vue";
import QrPreview from "./components/qr/QrPreview.vue";
import QrDropZone from "./components/qr/QrDropZone.vue";
import QrResultCard from "./components/qr/QrResultCard.vue";
import QrHistoryList from "./components/qr/QrHistoryList.vue";
import type {
  EcChoice,
  EcLevel,
  QrDecodeResponse,
  QrDraft,
  QrHistoryEntry,
  QrLogo,
  QrPayloadType,
  QrStyle,
  QrTab,
} from "./types/qrcode";
import { QR_DRAFT_VERSION } from "./types/qrcode";
import {
  PAYLOAD_FIELDS,
  PAYLOAD_LABEL,
  buildPayload,
  defaultFields,
  isPayloadType,
  type PayloadBuild,
  type QrIssue,
} from "./lib/qr/payload";
import { parsePayload } from "./lib/qr/parse";
import { assess } from "./lib/qr/risk";
import { defaultStyle, loadDraft, saveDraft } from "./lib/qr/draft";
import { bytesToBase64 } from "./lib/qr/render";
import { isValidHexColor } from "./lib/qr/capacity";

/**
 * 二维码独立窗口（`index.html#/qrcode`，宿主以 decorations: false 打开）。
 *
 * 分工（docs/modules/qrcode.md）：
 * - 本组件：窗口壳（标题栏 / tab / 全局快捷键 / 草稿）、历史、识别编排；
 * - `QrGeneratorForm`：类型与字段；`QrStylePanel`：样式；`QrPreview`：编码与导出；
 * - 纯逻辑全部在 `lib/qr/*`（载荷、解析、风险、渲染、容量、草稿）。
 */

const TABS: { key: QrTab; label: string }[] = [
  { key: "generate", label: "生成" },
  { key: "decode", label: "识别" },
  { key: "history", label: "历史" },
];

const { message: toast, type: toastType, show: showToast } = useToast();

/* ---------------------------------------------------------------------------
 * 窗口
 * ------------------------------------------------------------------------- */

const win = getCurrentWindow();

/** 关闭即销毁（草稿已保存）；宿主不拦 CloseRequested */
function closeWindow() {
  saveDraftNow();
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => {});
}

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "二维码",
    badge: "仅本地处理",
    tabs: TABS.map(({ key, label }) => ({ id: key, label })),
    activeTab: tab.value,
    footerItems: [
      { keys: ["Ctrl", "1/2/3"], label: "切换" },
      { keys: ["Ctrl", "S"], label: "保存 PNG" },
      { keys: ["Ctrl", "Shift", "S"], label: "保存 SVG" },
      { keys: ["Ctrl", "Shift", "C"], label: "复制图片" },
      { keys: ["Esc"], label: "关闭" },
    ],
    footerStatus: "引擎 rqrr 0.10 · 全部本地处理",
    footerTone: "muted",
  });
}

/* ---------------------------------------------------------------------------
 * 生成状态
 * ------------------------------------------------------------------------- */

const tab = ref<QrTab>("generate");
const type = ref<QrPayloadType>("text");
const fields = ref<Record<string, string | boolean>>(defaultFields("text"));
const style = ref<QrStyle>(defaultStyle());
const logo = ref<QrLogo | null>(null);
const ecc = ref<EcChoice>("auto");

const payload = computed<PayloadBuild>(() => buildPayload(type.value, fields.value));
const issues = computed<QrIssue[]>(() => payload.value.issues);

/** 编码后宿主实际选的容错（`QrPreview` 通过 `encoded` 事件上报） */
const matrixMeta = ref<{ version: number; ecc: EcLevel } | null>(null);
const resolvedEcc = computed(() => matrixMeta.value?.ecc ?? null);

interface PreviewApi {
  savePng: () => void | Promise<void>;
  saveSvg: () => void | Promise<void>;
  copyImage: () => void | Promise<void>;
  copyPayload: () => void | Promise<void>;
  refresh: () => void | Promise<void>;
  matrixInfo: () => { version: number; ecc: EcLevel } | null;
  isReady: () => boolean;
}
interface GeneratorApi {
  focusField: (key?: string) => void;
}
interface DropZoneApi {
  openFileDialog: () => void;
}

const previewRef = ref<PreviewApi | null>(null);
const generatorRef = ref<GeneratorApi | null>(null);
const dropZoneRef = ref<DropZoneApi | null>(null);

function setType(next: QrPayloadType) {
  if (next === type.value) return;
  type.value = next;
  fields.value = defaultFields(next);
}

function onFields(next: Record<string, string | boolean>) {
  fields.value = next;
}

function setEcc(next: EcChoice) {
  ecc.value = next;
}

function onLowerEcc() {
  ecc.value = "L";
  showToast("已改为 L 容错，容量更大但纠错能力更低");
}

function onShorten() {
  const key = type.value === "text" ? "content" : PAYLOAD_FIELDS[type.value][0]?.key;
  generatorRef.value?.focusField(key);
}

async function copyPayloadText() {
  if (!payload.value.text) return;
  try {
    await api.qrCopyText(payload.value.text);
    showToast("载荷已复制");
  } catch (error) {
    showToast(String(error), "err");
  }
}

/* ---------------------------------------------------------------------------
 * 草稿
 * ------------------------------------------------------------------------- */

const draftLoaded = ref(false);
const draftNotice = ref("");
let draftTimer: number | undefined;

function currentDraft(): QrDraft {
  return {
    version: QR_DRAFT_VERSION,
    tab: tab.value,
    type: type.value,
    fields: fields.value,
    style: style.value,
    logo: logo.value,
  };
}

/** 立即写一次草稿；任何失败都只提示、不阻塞窗口 */
function saveDraftNow() {
  window.clearTimeout(draftTimer);
  if (!draftLoaded.value) return;
  const result = saveDraft(currentDraft());
  if (result.notices.length && !draftNotice.value) {
    draftNotice.value = result.notices.join("；");
  }
}

function scheduleDraftSave() {
  if (!draftLoaded.value) return;
  window.clearTimeout(draftTimer);
  draftTimer = window.setTimeout(saveDraftNow, 400);
}

watch([tab, type, fields, style, logo], scheduleDraftSave, { deep: true });

function onBeforeUnload() {
  saveDraftNow();
}

/* ---------------------------------------------------------------------------
 * 历史
 * ------------------------------------------------------------------------- */

const historyEntries = ref<QrHistoryEntry[]>([]);
const historyLoading = ref(false);
const historyKeyword = ref("");
const clearingHistory = ref(false);

function typeLabelOf(payloadType: string): string {
  return isPayloadType(payloadType) ? PAYLOAD_LABEL[payloadType] : "文本";
}

function filterHistory(kind: QrHistoryEntry["kind"]): QrHistoryEntry[] {
  const terms = historyKeyword.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return historyEntries.value
    .filter((entry) => entry.kind === kind)
    .filter((entry) => {
      if (!terms.length) return true;
      const haystack =
        `${entry.text} ${typeLabelOf(entry.payloadType)} ${entry.source ?? ""}`.toLowerCase();
      return terms.every((term) => haystack.includes(term));
    });
}

const generatedHistory = computed(() => filterHistory("generated"));
const decodedHistory = computed(() => filterHistory("decoded"));

async function loadHistory(showLoading = true) {
  if (showLoading) historyLoading.value = true;
  try {
    const history = await api.qrHistoryList();
    historyEntries.value = history.entries;
  } catch (error) {
    showToast(String(error), "err");
  } finally {
    historyLoading.value = false;
  }
}

/** 生成记录：保存 / 复制图片后入库（宿主 60 秒内按 kind+type+text 去重） */
async function recordGenerated() {
  const info = previewRef.value?.matrixInfo() ?? matrixMeta.value;
  try {
    await api.qrHistoryAdd({
      kind: "generated",
      payloadType: type.value,
      text: payload.value.text,
      options: {
        ecc: info?.ecc ?? (ecc.value === "auto" ? "Q" : ecc.value),
        version: info?.version ?? 0,
        size: style.value.size,
        fg: style.value.fg,
        bg: style.value.bg,
        dot: style.value.dot,
        eye: style.value.eye,
        margin: style.value.margin,
        logo: !!logo.value,
      },
    });
    if (tab.value === "history") await loadHistory(false);
  } catch {
    /* 历史是辅助能力：写失败不该把「已保存」这件事变成错误 */
  }
}

async function recordDecoded(response: QrDecodeResponse) {
  try {
    for (const result of response.results) {
      const parsed = parsePayload(result.text);
      await api.qrHistoryAdd({
        kind: "decoded",
        payloadType: parsed.reuse?.type ?? "text",
        text: result.text,
        source: decodeSource.value?.name ?? null,
        options: null,
      });
    }
    if (tab.value === "history") await loadHistory(false);
  } catch {
    /* 同上：识别结果已经展示出来了，历史失败不打断 */
  }
}

async function copyHistory(entry: QrHistoryEntry) {
  try {
    await api.qrCopyText(entry.text);
    showToast("已复制");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function removeHistory(entry: QrHistoryEntry) {
  try {
    await api.qrHistoryRemove(entry.id);
    historyEntries.value = historyEntries.value.filter((item) => item.id !== entry.id);
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function clearHistory() {
  try {
    await api.qrHistoryClear();
    historyEntries.value = [];
    clearingHistory.value = false;
    showToast("历史已清空");
  } catch (error) {
    showToast(String(error), "err");
  }
}

function snapshotStyle(entry: QrHistoryEntry) {
  const snapshot = entry.options;
  if (!snapshot) return;
  const current = defaultStyle();
  style.value = {
    fg: isValidHexColor(snapshot.fg) ? snapshot.fg : current.fg,
    bg: isValidHexColor(snapshot.bg) ? snapshot.bg : current.bg,
    dot: snapshot.dot === "rounded" || snapshot.dot === "dot" ? snapshot.dot : "square",
    eye: snapshot.eye === "rounded" ? "rounded" : "square",
    margin: Number.isFinite(snapshot.margin)
      ? Math.min(Math.max(snapshot.margin, 0), 8)
      : current.margin,
    size: Number.isFinite(snapshot.size)
      ? Math.min(Math.max(snapshot.size, 128), 4096)
      : current.size,
  };
  if (
    snapshot.ecc === "L" ||
    snapshot.ecc === "M" ||
    snapshot.ecc === "Q" ||
    snapshot.ecc === "H"
  ) {
    ecc.value = snapshot.ecc;
  }
}

/** 复用：生成记录回填表单；识别记录回到识别结果视图 */
function reuseHistory(entry: QrHistoryEntry) {
  const parsed = parsePayload(entry.text);
  if (entry.kind === "generated") {
    if (parsed.reuse) {
      type.value = parsed.reuse.type;
      fields.value = parsed.reuse.fields;
    } else {
      // 还原不了的类型（日历 / OTP / 残缺载荷）降级为文本
      type.value = "text";
      fields.value = { content: entry.text };
    }
    snapshotStyle(entry);
    setTab("generate");
    showToast("已载入生成器，可修改后重新导出");
    return;
  }

  decodeSource.value = { name: entry.source ?? "历史记录", previewUrl: null };
  decodeResponse.value = {
    results: [{ text: entry.text, version: null, ecc: null, bounds: null }],
    attempts: 0,
    durationMs: 0,
    failure: null,
  };
  decodeStatus.value = "ready";
  decodeError.value = "";
  setTab("decode");
  showToast("已载入识别结果");
}

/* ---------------------------------------------------------------------------
 * 识别
 * ------------------------------------------------------------------------- */

const decodeStatus = ref<"idle" | "loading" | "ready" | "error">("idle");
const decodeResponse = ref<QrDecodeResponse | null>(null);
const decodeSource = ref<{ name: string; previewUrl: string | null } | null>(null);
const decodeError = ref("");

const decodeBusy = computed(() => decodeStatus.value === "loading");

const decodedItems = computed(() =>
  (decodeResponse.value?.results ?? []).map((result) => ({
    result,
    parsed: parsePayload(result.text),
    risk: assess(result.text, { version: result.version }),
  })),
);

const resultAnnounce = computed(() => {
  if (decodeStatus.value === "loading") return "正在识别";
  if (decodeStatus.value === "ready") return `识别到 ${decodedItems.value.length} 个码`;
  if (decodeStatus.value === "error") return "识别失败";
  return "";
});

type FailureInfo = { title: string; next: string; detail: string };

const FAILURE_COPY: Record<string, { title: string; next: string }> = {
  no_code: {
    title: "没找到二维码",
    next: "确认图片清晰、码完整、四周留白 ≥4 个模块；换一张、放大或截图重试。",
  },
  decode_failed: {
    title: "检测到码，但解不出内容",
    next: "可能被遮挡、变形或对比度太低；换清晰图 / 用原图，或检查是否为艺术码。",
  },
  too_small: {
    title: "图片太小",
    next: "图片短边小于 64px 时模块糊在一起；放大原图后再试。",
  },
  too_large: {
    title: "图片超过限制",
    next: "文件 >20MB 或像素 >50MP 会被拒绝；裁剪 / 压缩后再试。",
  },
  unsupported: {
    title: "暂不支持这个格式",
    next: "HEIC / PDF 请先转成 PNG / JPG，再拖进来识别。",
  },
  corrupt: {
    title: "图片无法解码",
    next: "文件可能损坏，或扩展名与实际格式不符；换一个文件试试。",
  },
  internal: {
    title: "解码时发生内部错误",
    next: "请重试；若持续出现，把技术细节反馈给我们。",
  },
};

const failureInfo = computed<FailureInfo | null>(() => {
  if (decodeStatus.value !== "error") return null;
  if (decodeError.value) {
    return {
      title: "识别失败",
      next: "请重试；若持续失败，请把技术细节反馈给我们。",
      detail: decodeError.value,
    };
  }
  const failure = decodeResponse.value?.failure;
  const copy = FAILURE_COPY[failure?.code ?? "no_code"] ?? FAILURE_COPY.internal;
  const detail = failure ? [failure.message, failure.detail].filter(Boolean).join("\n") : "";
  return { title: copy.title, next: copy.next, detail };
});

async function runDecode(
  source: { name: string; previewUrl: string | null },
  loader: () => Promise<QrDecodeResponse>,
) {
  decodeStatus.value = "loading";
  decodeError.value = "";
  decodeResponse.value = null;
  decodeSource.value = source;
  try {
    const response = await loader();
    decodeResponse.value = response;
    if (response.results.length > 0) {
      decodeStatus.value = "ready";
      await recordDecoded(response);
    } else {
      decodeStatus.value = "error";
    }
  } catch (error) {
    decodeResponse.value = null;
    decodeStatus.value = "error";
    decodeError.value = String(error);
  }
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

async function decodePaths(paths: string[]) {
  if (paths.length === 0 || decodeBusy.value) return;
  setTab("decode");
  await runDecode({ name: baseName(paths[0]), previewUrl: null }, () => api.qrDecodePath(paths[0]));
  if (paths.length > 1) {
    showToast(`一次识别一张：已处理第一张（共选择 ${paths.length} 张）`);
  }
}

async function decodeFiles(files: File[]) {
  if (files.length === 0 || decodeBusy.value) return;
  setTab("decode");
  const file = files[0];
  if (file.size > 20 * 1024 * 1024) {
    decodeStatus.value = "error";
    decodeResponse.value = null;
    decodeError.value = "图片超过 20MB，请先压缩或裁剪";
    decodeSource.value = { name: file.name, previewUrl: null };
    return;
  }

  let base64 = "";
  try {
    const buffer = await file.arrayBuffer();
    base64 = bytesToBase64(new Uint8Array(buffer));
  } catch (error) {
    decodeStatus.value = "error";
    decodeResponse.value = null;
    decodeError.value = `读取图片失败：${String(error)}`;
    decodeSource.value = { name: file.name, previewUrl: null };
    return;
  }

  // 预览走 data URL：CSP 是 `img-src 'self' data:`，blob: 会被拦（缩略图空白）
  const mime = file.type || "image/png";
  const previewUrl = `data:${mime};base64,${base64}`;
  await runDecode({ name: file.name, previewUrl }, () => api.qrDecodeBytes(base64, file.name));
}

/** 原生选择器优先；不可用时退回浏览器文件框（同一套解码流程） */
async function pickImages() {
  if (decodeBusy.value) return;
  try {
    const paths = await api.qrPickImages();
    if (paths.length > 0) await decodePaths(paths);
  } catch {
    dropZoneRef.value?.openFileDialog();
    showToast("原生文件选择不可用，已切换为浏览器文件选择");
  }
}

function onPaste(event: ClipboardEvent) {
  const target = event.target as HTMLElement | null;
  const tag = target?.tagName?.toLowerCase();
  if (tag === "input" || tag === "textarea" || target?.isContentEditable) return;
  const items = Array.from(event.clipboardData?.items ?? []);
  const imageItem = items.find((item) => item.type.startsWith("image/"));
  if (!imageItem) return;
  const file = imageItem.getAsFile();
  if (!file) return;
  event.preventDefault();
  void decodeFiles([file]);
}

async function copyResult(text: string) {
  try {
    await api.qrCopyText(text);
    showToast("已复制");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function copyAllResults() {
  const text = decodedItems.value.map((item) => item.result.text).join("\n");
  if (!text) return;
  await copyResult(text);
}

async function openResult(url: string) {
  try {
    await api.qrOpenUrl(url);
    showToast("已交给系统默认浏览器");
  } catch (error) {
    showToast(String(error), "err");
  }
}

function reuseResult(nextType: QrPayloadType, nextFields: Record<string, string | boolean>) {
  type.value = nextType;
  fields.value = nextFields;
  setTab("generate");
  showToast("已载入生成器，可修改后重新导出");
}

/* ---------------------------------------------------------------------------
 * 标签 / 快捷键
 * ------------------------------------------------------------------------- */

function setTab(next: QrTab) {
  if (next === tab.value) return;
  saveDraftNow();
  tab.value = next;
}

watch(tab, (next) => {
  syncChrome();
  if (next === "history") void loadHistory();
});

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    closeWindow();
    return;
  }

  const ctrl = event.ctrlKey || event.metaKey;
  if (!ctrl) return;

  if (!event.shiftKey && (event.key === "1" || event.key === "2" || event.key === "3")) {
    event.preventDefault();
    setTab(TABS[Number(event.key) - 1].key);
    return;
  }

  const key = event.key.toLowerCase();
  if (tab.value !== "generate") return;

  if (!event.shiftKey && key === "s") {
    event.preventDefault();
    void previewRef.value?.savePng();
    return;
  }
  if (event.shiftKey && key === "s") {
    event.preventDefault();
    void previewRef.value?.saveSvg();
    return;
  }
  if (event.shiftKey && key === "c") {
    event.preventDefault();
    void previewRef.value?.copyImage();
    return;
  }
  if (!event.shiftKey && event.key === "Enter") {
    event.preventDefault();
    void previewRef.value?.refresh();
  }
}

/* ---------------------------------------------------------------------------
 * 宿主事件 / 生命周期
 * ------------------------------------------------------------------------- */

const track = useHostEvents();
const dragging = ref(false);

onMounted(async () => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("paste", onPaste);
  window.addEventListener("beforeunload", onBeforeUnload);

  // 草稿在首帧前读入：坏草稿不会抛，只是给一句提示
  const loaded = loadDraft();
  tab.value = loaded.draft.tab;
  type.value = loaded.draft.type;
  fields.value = loaded.draft.fields;
  style.value = loaded.draft.style;
  logo.value = loaded.draft.logo;
  if (loaded.notices.length) draftNotice.value = loaded.notices.join("；");
  await nextTick();
  draftLoaded.value = true;
  if (tab.value === "history") void loadHistory();

  window.KitovaChrome?.onTab((featureId) => {
    if (TABS.some((item) => item.key === featureId)) setTab(featureId as QrTab);
  });
  syncChrome();

  // 原生拖拽：Tauri 会拦截 HTML5 drop，必须走 onDragDropEvent 才拿得到本地路径
  try {
    track(
      await getCurrentWebview().onDragDropEvent((event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          dragging.value = true;
        } else if (event.payload.type === "leave") {
          dragging.value = false;
        } else if (event.payload.type === "drop") {
          dragging.value = false;
          if (event.payload.paths.length > 0) void decodePaths(event.payload.paths);
        }
      }),
    );
  } catch {
    /* 宿主没有拖拽事件（或平台不支持）：HTML5 drop 仍可用 */
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("paste", onPaste);
  window.removeEventListener("beforeunload", onBeforeUnload);
  window.clearTimeout(draftTimer);
  saveDraftNow();
});

/* ---------------------------------------------------------------------------
 * 保存 / 复制回调
 * ------------------------------------------------------------------------- */

function onSaved(format: "png" | "svg") {
  showToast(format === "png" ? "已保存 PNG" : "已保存 SVG");
  void recordGenerated();
}

function onCopied(kind: "image" | "text") {
  showToast(kind === "image" ? "图片已复制到剪贴板" : "内容已复制");
  void recordGenerated();
}

function onNotice(message: string, kind: "ok" | "err") {
  showToast(message, kind);
}
</script>

<template>
  <div class="window">
    <!-- 草稿降级提示：不阻塞窗口，可关掉 -->
    <div v-if="draftNotice" class="draft-notice">
      <span class="draft-text">{{ draftNotice }}</span>
      <button class="draft-close" type="button" @click="draftNotice = ''">知道了</button>
    </div>

    <main class="content">
      <!-- ================= 生成 ================= -->
      <div v-if="tab === 'generate'" class="pane generate">
        <div class="gen-left">
          <div class="gen-intro">
            <div>
              <h2>创建二维码</h2>
              <p>选择内容类型并修改参数，右侧会自动更新可扫码结果。</p>
            </div>
            <span class="auto-badge"><span aria-hidden="true" />自动预览</span>
          </div>
          <QrGeneratorForm
            ref="generatorRef"
            :type="type"
            :fields="fields"
            :payload="payload.text"
            :issues="issues"
            @update:type="setType"
            @update:fields="onFields"
            @copy-payload="copyPayloadText"
          />
          <QrStylePanel
            :style="style"
            :logo="logo"
            :ecc="ecc"
            :resolved-ecc="resolvedEcc"
            @update:style="style = $event"
            @update:logo="logo = $event"
            @update:ecc="setEcc"
            @notice="onNotice"
          />
        </div>

        <div class="gen-right">
          <QrPreview
            ref="previewRef"
            :payload="payload"
            :ecc="ecc"
            :style="style"
            :logo="logo"
            :api="api"
            @saved="onSaved"
            @copied="onCopied"
            @error="showToast($event, 'err')"
            @shorten="onShorten"
            @lower-ecc="onLowerEcc"
            @encoded="matrixMeta = $event"
          />
        </div>
      </div>

      <!-- ================= 识别 ================= -->
      <div v-else-if="tab === 'decode'" class="pane decode">
        <div class="decode-left">
          <QrDropZone
            ref="dropZoneRef"
            :busy="decodeBusy"
            @pick="pickImages"
            @files="decodeFiles"
            @error="showToast($event, 'err')"
          />
          <div v-if="decodeSource" class="source-line">
            <span class="source-name" :title="decodeSource.name">{{ decodeSource.name }}</span>
            <span v-if="decodeResponse" class="source-meta">
              {{ decodeResponse.results.length }} 个码 · {{ decodeResponse.durationMs }}ms
            </span>
          </div>
        </div>

        <div class="decode-right">
          <p class="sr-only" aria-live="polite">{{ resultAnnounce }}</p>

          <div v-if="decodeSource?.previewUrl" class="thumb">
            <img :src="decodeSource.previewUrl" alt="待识别图片预览" />
            <span class="thumb-name" :title="decodeSource.name">{{ decodeSource.name }}</span>
          </div>

          <div v-if="decodeStatus === 'loading'" class="result-panel">
            <p class="panel-title">正在识别…</p>
            <div class="skeleton">
              <div class="skeleton-row" />
              <div class="skeleton-row" />
            </div>
          </div>

          <div v-else-if="decodedItems.length > 0" class="result-panel">
            <div class="result-head">
              <h2 class="section-title">
                识别结果<span class="count">{{ decodedItems.length }} 个码</span>
              </h2>
              <span class="spacer" />
              <button class="btn sm ghost" type="button" @click="copyAllResults">全部复制</button>
            </div>
            <QrResultCard
              v-for="(item, index) in decodedItems"
              :key="`${index}-${item.result.text.slice(0, 24)}`"
              :result="item.result"
              :parsed="item.parsed"
              :risk="item.risk"
              :index="index"
              :total="decodedItems.length"
              @copy="copyResult"
              @open="openResult"
              @reuse="reuseResult"
            />
          </div>

          <div v-else-if="decodeStatus === 'error' && failureInfo" class="result-panel">
            <div class="empty guide failure">
              <div class="empty-title">{{ failureInfo.title }}</div>
              <div>{{ failureInfo.next }}</div>
              <details v-if="failureInfo.detail" class="tech">
                <summary>技术细节</summary>
                <pre>{{ failureInfo.detail }}</pre>
              </details>
              <div class="empty-actions">
                <button class="btn sm ghost" type="button" @click="dropZoneRef?.openFileDialog()">
                  换一张图片
                </button>
                <button class="btn sm ghost" type="button" @click="pickImages">用原生选择器</button>
              </div>
            </div>
          </div>

          <div v-else class="result-panel">
            <div class="empty guide">
              <div class="empty-title">识别结果会显示在这里</div>
              <div>支持选择文件、拖入图片、Ctrl+V 粘贴截图；一张图里有多个码会分别列出。</div>
            </div>
          </div>
        </div>
      </div>

      <!-- ================= 历史 ================= -->
      <div v-else class="pane history">
        <div class="history-toolbar">
          <div class="search">
            <input
              v-model="historyKeyword"
              class="input"
              placeholder="搜索历史内容…"
              spellcheck="false"
            />
          </div>
          <span class="spacer" />
          <template v-if="clearingHistory">
            <span class="confirm-text">清空生成 + 识别全部历史，不可恢复。</span>
            <button class="btn sm" type="button" @click="clearHistory">确认清空</button>
            <button class="btn sm ghost" type="button" @click="clearingHistory = false">
              取消
            </button>
          </template>
          <button
            v-else
            class="btn sm ghost"
            type="button"
            :disabled="historyEntries.length === 0"
            @click="clearingHistory = true"
          >
            清空历史
          </button>
        </div>

        <p class="privacy">
          历史仅保存在本机、未加密；WiFi 密码等敏感内容会明文落盘，可随时删除或清空。
        </p>

        <div class="history-lists">
          <QrHistoryList
            :entries="generatedHistory"
            kind="generated"
            :loading="historyLoading"
            @reuse="reuseHistory"
            @copy="copyHistory"
            @remove="removeHistory"
            @create="setTab('generate')"
          />
          <QrHistoryList
            :entries="decodedHistory"
            kind="decoded"
            :loading="historyLoading"
            @reuse="reuseHistory"
            @copy="copyHistory"
            @remove="removeHistory"
            @create="setTab('decode')"
          />
        </div>
      </div>
    </main>

    <!-- 原生拖拽悬停：整窗遮罩，松手即识别 -->
    <div v-if="dragging" class="drag-overlay">
      <div class="drag-box">松手识别</div>
    </div>

    <transition name="fade">
      <div v-if="toast" class="toast" :class="toastType">{{ toast }}</div>
    </transition>
  </div>
</template>

<style>
/* 窗口无系统装饰、不透明：不保留 body 默认底色造成的边缝 */
html,
body {
  background: var(--kt-bg);
}
body {
  overflow: hidden;
}
</style>

<style scoped>
.window {
  display: flex;
  flex-direction: column;
  height: 100vh;
  min-width: 0;
  overflow: hidden;
  background: var(--kt-bg);
}

/* ---------- 标题栏 ---------- */
.titlebar {
  flex-shrink: 0;
  height: 36px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding-left: var(--kt-space-3);
  background: var(--kt-chrome-bg);
  color: var(--kt-chrome-fg);
  border-bottom: 1px solid var(--kt-chrome-border);
  user-select: none;
}
.tb-ico {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-md);
  line-height: 1;
}
.tb-title {
  margin: 0;
  font-size: var(--kt-fs-md);
  font-weight: 600;
  line-height: 1;
  color: var(--kt-chrome-fg-strong);
}
.tb-spacer {
  flex: 1;
  align-self: stretch;
}
.tb-local {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.local-dot {
  width: 6px;
  height: 6px;
  background: var(--kt-success);
  border-radius: 50%;
}
.tabs {
  display: flex;
  align-items: center;
  gap: 2px;
  margin-left: var(--kt-space-3);
}
.tab {
  padding: 3px 12px;
  font-size: var(--kt-fs-sm);
  color: var(--kt-chrome-fg);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease);
}
.tab:hover {
  background: var(--kt-chrome-hover-bg);
  color: var(--kt-chrome-fg-strong);
}
.tab.active {
  background: var(--kt-chrome-active-bg);
  color: var(--kt-chrome-active-fg);
  font-weight: 600;
}
.tab:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
.win-btn {
  width: 44px;
  align-self: stretch;
  display: grid;
  place-items: center;
  border: 0;
  background: transparent;
  color: var(--kt-chrome-fg);
  cursor: pointer;
  transition:
    background var(--kt-dur-fast) var(--kt-ease),
    color var(--kt-dur-fast) var(--kt-ease);
}
.win-btn svg {
  width: var(--kt-icon-ctl);
  height: var(--kt-icon-ctl);
  fill: none;
  stroke: currentColor;
  stroke-width: 1.25;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.win-btn:hover {
  background: var(--kt-chrome-hover-bg);
  color: var(--kt-chrome-fg-strong);
}
.win-btn.active {
  background: var(--kt-accent-soft);
  color: var(--kt-accent);
}
.win-btn:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -3px;
}
.win-btn.close:hover {
  background: var(--kt-chrome-close-hover);
  color: var(--kt-accent-fg);
}

/* ---------- 草稿提示 ---------- */
.draft-notice {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-1) var(--kt-space-3);
  font-size: var(--kt-fs-xs);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border-bottom: 1px solid var(--kt-border);
}
.draft-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.draft-close {
  flex-shrink: 0;
  padding: 0 6px;
  font-size: var(--kt-fs-xs);
  color: inherit;
  background: transparent;
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

/* ---------- 内容区 ---------- */
.content {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
.pane {
  height: 100%;
  min-width: 0;
  min-height: 0;
}
.generate {
  display: grid;
  grid-template-columns: 380px minmax(0, 1fr);
  overflow: hidden;
}
.gen-left {
  min-width: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-5);
  padding: var(--kt-space-4) var(--kt-space-4) var(--kt-space-6);
  border-right: 1px solid var(--kt-border);
  background: var(--kt-surface);
}
.gen-intro {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-3);
  padding-bottom: var(--kt-space-3);
  border-bottom: 1px solid var(--kt-border);
}
.gen-intro > div {
  min-width: 0;
  flex: 1;
}
.gen-intro h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1.25;
}
.gen-intro p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.5;
}
.auto-badge {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}
.auto-badge > span {
  width: 5px;
  height: 5px;
  background: currentColor;
  border-radius: 50%;
}
.gen-right {
  min-width: 0;
  overflow-y: auto;
  padding: var(--kt-space-4) var(--kt-space-5) var(--kt-space-6);
}

/* ---------- 识别 ---------- */
.decode {
  display: grid;
  grid-template-columns: minmax(280px, 0.85fr) minmax(0, 1fr);
  gap: var(--kt-space-4);
  overflow: hidden;
  padding: var(--kt-space-4);
}
.decode-left {
  min-width: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}
.decode-right {
  min-width: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}
.source-line {
  display: flex;
  align-items: baseline;
  gap: var(--kt-space-2);
  padding: 0 var(--kt-space-1);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}
.source-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.source-meta {
  flex-shrink: 0;
  color: var(--kt-text-muted);
  font-variant-numeric: tabular-nums;
}
.thumb {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: var(--kt-space-2);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}
.thumb img {
  width: 44px;
  height: 44px;
  object-fit: cover;
  border-radius: var(--kt-radius-sm);
  border: 1px solid var(--kt-border);
}
.thumb-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}
.result-panel {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  min-width: 0;
}
.result-panel .section-title {
  margin: 0;
}
.result-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}
.spacer {
  flex: 1;
}
.panel-title {
  font-size: var(--kt-fs-md);
  font-weight: 600;
  color: var(--kt-text-dim);
}
.failure {
  margin: 0;
}
.tech {
  margin-top: var(--kt-space-3);
  text-align: left;
  font-size: var(--kt-fs-xs);
}
.tech summary {
  color: var(--kt-text-dim);
  cursor: pointer;
}
.tech pre {
  margin-top: var(--kt-space-2);
  padding: var(--kt-space-2);
  max-height: 140px;
  overflow: auto;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  white-space: pre-wrap;
  word-break: break-all;
}
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  border: 0;
}

/* ---------- 历史 ---------- */
.history {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  overflow-y: auto;
  padding: var(--kt-space-4) var(--kt-space-5) var(--kt-space-6);
}
.history-toolbar {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  flex-wrap: wrap;
}
.history-toolbar .search {
  width: 280px;
  max-width: 100%;
}
.confirm-text {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}
.privacy {
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
  color: var(--kt-text-muted);
}
.history-lists {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-5);
}

/* ---------- 底部状态栏 ---------- */
.statusbar {
  flex-shrink: 0;
  flex-wrap: wrap;
  row-gap: var(--kt-space-1);
}
.engine {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

/* ---------- 拖拽遮罩 ---------- */
.drag-overlay {
  position: fixed;
  inset: 0;
  z-index: var(--kt-z-popup);
  display: grid;
  place-items: center;
  /* 半透明遮罩由文字色派生，不引入新的硬编码颜色 */
  background: color-mix(in srgb, var(--kt-text) 32%, transparent);
  pointer-events: none;
}
.drag-box {
  padding: var(--kt-space-4) var(--kt-space-6);
  font-size: var(--kt-fs-lg);
  font-weight: 600;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
}

/* ---------- 过渡 ---------- */
.fade-enter-active,
.fade-leave-active {
  transition: opacity var(--kt-dur) var(--kt-ease);
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
