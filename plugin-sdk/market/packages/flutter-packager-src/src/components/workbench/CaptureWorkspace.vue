<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import CaptureSetupDrawer, { type CaptureDrawerSection } from "./CaptureSetupDrawer.vue";
import NetworkBodyViewer from "./NetworkBodyViewer.vue";
import {
  buildCaptureCurl,
  decodeCaptureBytes,
  detectImageMime,
  flowTypeBadge,
  formatHexdump,
  formatRawRequestBlock,
  formatRawResponseBlock,
  headerLookup,
  isStaticResourceFlow,
  parseMultipartBody,
} from "../../lib/captureFormatting";
import { parseQueryParameters } from "../../lib/networkFormatting";
import { formatBytes } from "../../lib/presentation";
import type {
  CaptureCaInfo,
  CaptureDeviceItem,
  CaptureDeviceProbe,
  CaptureDirtyDevice,
  CaptureFlowDetailResponse,
  CaptureFlowSummary,
  CaptureMode,
  CaptureProjectHooks,
  CaptureStatusResponse,
  FlutterProject,
} from "../../types";

const SPLIT_STORAGE_KEY = "kitova.flutter.capture.splitWidth";

const props = defineProps<{
  mode: CaptureMode;
  port: number;
  exportRedact: boolean;
  devices: CaptureDeviceItem[];
  recentTcpDevices: string[];
  connectingAddress: string;
  connectError: string;
  selectedSerial: string;
  devicesLoading: boolean;
  probe: CaptureDeviceProbe | null;
  probing: boolean;
  status: CaptureStatusResponse | null;
  busy: boolean;
  error: string;
  flows: CaptureFlowSummary[];
  selectedId: number | null;
  detail: CaptureFlowDetailResponse | null;
  detailLoading: boolean;
  detailError: string;
  paused: boolean;
  pendingNewCount: number;
  pollError: string;
  caInfo: CaptureCaInfo | null;
  certBusy: boolean;
  certMessage: string;
  dirtyDevices: CaptureDirtyDevice[];
  diagPath: string;
  diagContent: string;
  projects: FlutterProject[];
  projectHooks: CaptureProjectHooks | null;
  running: boolean;
}>();

const emit = defineEmits<{
  setMode: [mode: CaptureMode];
  setPort: [port: number];
  setExportRedact: [redact: boolean];
  refreshDevices: [];
  connectDevice: [address: string];
  removeRecentTcpDevice: [address: string];
  selectDevice: [serial: string];
  probeDevice: [];
  toggleCapture: [];
  togglePaused: [];
  removeFlow: [id: number];
  selectFlow: [id: number];
  clearFlows: [];
  exportFlows: [format: "har" | "json", ids?: number[]];
  loadCert: [regenerate: boolean];
  pushCert: [installSystem: boolean];
  cleanupDevice: [serial?: string];
  loadDiagLog: [];
  checkProjectHooks: [projectPath: string];
  copyText: [text: string, label: string];
}>();

const searchInput = useTemplateRef<HTMLInputElement>("searchInput");
const connectInputEl = useTemplateRef<HTMLInputElement>("connectInputEl");
const splitContainer = useTemplateRef<HTMLDivElement>("splitContainer");
const search = shallowRef("");
const methodFilter = shallowRef("ALL");
const stateFilter = shallowRef<"all" | "2xx" | "3xx" | "4xx" | "5xx" | "pending" | "error">("all");
const sourceFilter = shallowRef<"all" | "proxy" | "redir">("all");
const hostFilter = shallowRef("");
const hiddenHosts = shallowRef<string[]>([]);
const hideStatic = shallowRef(false);
const onlyErrors = shallowRef(false);
const newestFirst = shallowRef(true);
const showMoreFilters = shallowRef(false);

const detailTab = shallowRef<"response" | "request" | "headers" | "raw" | "overview">("response");
const exportMenuOpen = shallowRef(false);
const connectMenuOpen = shallowRef(false);
const connectInput = shallowRef("");
const drawerOpen = shallowRef(false);
const drawerSection = shallowRef<CaptureDrawerSection>("engine");

const ctxMenu = shallowRef<{
  flow: CaptureFlowSummary;
  x: number;
  y: number;
} | null>(null);

function loadInitialSplitWidth(): number {
  try {
    const saved = Number(window.localStorage.getItem(SPLIT_STORAGE_KEY));
    if (Number.isFinite(saved) && saved >= 300 && saved <= 760) return saved;
  } catch {
    /* ignore storage error */
  }
  return 410;
}

const listWidth = shallowRef(loadInitialSplitWidth());
let draggingSplit = false;

const modes: Array<{ id: CaptureMode; label: string }> = [
  { id: "auto", label: "自动" },
  { id: "usb-proxy", label: "USB代理" },
  { id: "root-transparent", label: "Root透明" },
];

const detailTabs = [
  { id: "response", label: "响应" },
  { id: "request", label: "请求" },
  { id: "headers", label: "Headers" },
  { id: "raw", label: "原始数据" },
  { id: "overview", label: "概览" },
] as const;

const onlineDevices = computed(() => props.devices.filter((d) => d.state === "device"));

const availableMethods = computed(() => {
  const set = new Set(props.flows.map((f) => f.method.toLocaleUpperCase()));
  return [...set].sort();
});

const availableHosts = computed(() => {
  const counts = new Map<string, number>();
  for (const flow of props.flows) {
    if (!flow.host) continue;
    counts.set(flow.host, (counts.get(flow.host) ?? 0) + 1);
  }
  return [...counts.entries()].sort((a, b) => b[1] - a[1]);
});

const filteredFlows = computed(() => {
  const q = search.value.trim().toLocaleLowerCase();
  const blocked = new Set(hiddenHosts.value);
  const items = props.flows.filter((flow) => {
    if (hostFilter.value && flow.host !== hostFilter.value) return false;
    if (blocked.has(flow.host)) return false;
    if (hideStatic.value && isStaticResourceFlow(flow)) return false;
    if (onlyErrors.value && !flow.error && !(flow.status >= 400)) return false;
    if (methodFilter.value !== "ALL" && flow.method.toLocaleUpperCase() !== methodFilter.value) {
      return false;
    }
    if (sourceFilter.value !== "all" && flow.source !== sourceFilter.value) {
      return false;
    }
    if (stateFilter.value !== "all" && flowStateCategory(flow) !== stateFilter.value) {
      return false;
    }
    if (!q) return true;
    return (
      flow.url.toLocaleLowerCase().includes(q) ||
      flow.method.toLocaleLowerCase().includes(q) ||
      String(flow.status || "").includes(q) ||
      flow.searchPreview.includes(q)
    );
  });
  return newestFirst.value ? items : [...items].reverse();
});

const activeFilterCount = computed(() => {
  let n = 0;
  if (methodFilter.value !== "ALL") n += 1;
  if (stateFilter.value !== "all") n += 1;
  if (sourceFilter.value !== "all") n += 1;
  if (hostFilter.value) n += 1;
  return n;
});

const activeFlow = computed(
  () => props.detail?.flow ?? props.flows.find((f) => f.id === props.selectedId) ?? null,
);

const reqHeaders = computed(() => props.detail?.reqHeaders ?? []);
const respHeaders = computed(() => props.detail?.respHeaders ?? []);
const reqContentType = computed(() => headerLookup(reqHeaders.value, "content-type"));
const respContentType = computed(() => headerLookup(respHeaders.value, "content-type"));

const decodedReq = computed(() =>
  decodeCaptureBytes(props.detail?.reqBodyBase64 ?? "", reqContentType.value),
);
const decodedResp = computed(() =>
  decodeCaptureBytes(props.detail?.respBodyBase64 ?? "", respContentType.value),
);

const queryParams = computed(() => parseQueryParameters(activeFlow.value?.url ?? ""));
const multipartParts = computed(() =>
  /multipart\/form-data/i.test(reqContentType.value)
    ? parseMultipartBody(reqContentType.value, decodedReq.value.bytes)
    : [],
);

const hasRequestPayload = computed(
  () =>
    queryParams.value.length > 0 ||
    multipartParts.value.length > 0 ||
    (activeFlow.value?.reqLen ?? 0) > 0,
);

const requestBadgeCount = computed(
  () => queryParams.value.length + multipartParts.value.length,
);

const imageMime = computed(() =>
  detectImageMime(respContentType.value, decodedResp.value.bytes),
);
const imageUrl = shallowRef("");

watch(
  [imageMime, () => decodedResp.value.bytes],
  ([mime, bytes]) => {
    if (imageUrl.value) {
      URL.revokeObjectURL(imageUrl.value);
      imageUrl.value = "";
    }
    if (mime && bytes.length > 0) {
      const copied = new Uint8Array(bytes.byteLength);
      copied.set(bytes);
      imageUrl.value = URL.createObjectURL(new Blob([copied], { type: mime }));
    }
  },
  { immediate: true },
);

const rawRequestHex = computed(() => formatHexdump(decodedReq.value.bytes));
const rawResponseHex = computed(() => formatHexdump(decodedResp.value.bytes));

const hasDirtyOrResidual = computed(() =>
  Boolean(
    props.dirtyDevices.length ||
      (!props.running && (props.probe?.currentProxy || props.probe?.hasTransparentChain)),
  ),
);

const statusBanner = computed<{ tone: "error" | "warn" | "info"; text: string; action?: string } | null>(() => {
  if (props.error) return { tone: "error", text: props.error };
  if (props.pollError) return { tone: "error", text: props.pollError };
  if (hasDirtyOrResidual.value && !props.running) {
    return {
      tone: "warn",
      text: "检测到设备存在残留代理或 iptables 规则，可能导致手机无法直连上网。",
      action: "restore",
    };
  }
  if (props.status?.warnings?.length) {
    return { tone: "warn", text: props.status.warnings.join("；") };
  }
  return null;
});

function deviceOptionLabel(dev: CaptureDeviceItem): string {
  const conn = dev.network ? "无线" : "USB";
  if (props.probe && props.probe.serial === dev.serial) {
    const rootTag = props.probe.rootMode ? `Root(${props.probe.rootMode})` : "未Root";
    return `${props.probe.model || dev.model} · Android ${props.probe.release || "?"} · ${rootTag} (${conn})`;
  }
  return `${dev.model} · ${dev.serial} (${conn})`;
}

function flowStateCategory(
  flow: CaptureFlowSummary,
): "2xx" | "3xx" | "4xx" | "5xx" | "pending" | "error" {
  if (flow.error) return "error";
  if (flow.pending || !flow.status) return "pending";
  if (flow.status >= 500) return "5xx";
  if (flow.status >= 400) return "4xx";
  if (flow.status >= 300) return "3xx";
  return "2xx";
}

function statusTone(flow: CaptureFlowSummary): string {
  if (flow.error) return "error";
  if (flow.pending || !flow.status) return "pending";
  if (flow.status >= 500) return "error";
  if (flow.status >= 400) return "warning";
  if (flow.status >= 300) return "redirect";
  return "success";
}

function formatTime(tsMs: number): string {
  if (!tsMs) return "—";
  return new Date(tsMs).toLocaleTimeString([], { hour12: false });
}

function shortPath(path: string): string {
  const raw = path || "/";
  const idx = raw.indexOf("?");
  return idx > 0 ? raw.slice(0, idx) : raw;
}

function openDrawer(section: CaptureDrawerSection): void {
  drawerSection.value = section;
  drawerOpen.value = true;
}

function selectRow(id: number): void {
  ctxMenu.value = null;
  emit("selectFlow", id);
}

function onListKeydown(event: KeyboardEvent): void {
  if (!filteredFlows.value.length) return;
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  const list = filteredFlows.value;
  const idx = list.findIndex((item) => item.id === props.selectedId);
  const nextIdx =
    event.key === "ArrowDown"
      ? Math.min(list.length - 1, idx + 1)
      : Math.max(0, idx <= 0 ? 0 : idx - 1);
  const target = list[nextIdx];
  if (target) {
    emit("selectFlow", target.id);
    const el = document.querySelector<HTMLElement>(`.flow-row[data-flow-id="${target.id}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }
}

function openContextMenu(event: MouseEvent, flow: CaptureFlowSummary): void {
  event.preventDefault();
  const menuW = 176;
  const menuH = 216;
  const x = Math.min(event.clientX, window.innerWidth - menuW - 8);
  const y = Math.min(event.clientY, window.innerHeight - menuH - 8);
  ctxMenu.value = { flow, x: Math.max(8, x), y: Math.max(8, y) };
}

function closeOverlays(): void {
  exportMenuOpen.value = false;
  connectMenuOpen.value = false;
  ctxMenu.value = null;
}

function toggleConnectMenu(): void {
  exportMenuOpen.value = false;
  ctxMenu.value = null;
  connectMenuOpen.value = !connectMenuOpen.value;
  if (connectMenuOpen.value) {
    if (!connectInput.value.trim() && props.recentTcpDevices.length) {
      connectInput.value = props.recentTcpDevices[0] ?? "";
    }
    void nextTick(() => connectInputEl.value?.focus());
  }
}

function submitConnect(): void {
  const target = connectInput.value.trim();
  if (!target) return;
  emit("connectDevice", target);
}

function isAddressOnline(addr: string): boolean {
  return onlineDevices.value.some((d) => d.serial === addr);
}

watch(
  () => onlineDevices.value.map((d) => d.serial).join(","),
  () => {
    const target = connectInput.value.trim();
    if (connectMenuOpen.value && target && isAddressOnline(target) && !props.connectError) {
      connectMenuOpen.value = false;
    }
  },
);

function onlyHost(host: string): void {
  hostFilter.value = host;
  hiddenHosts.value = hiddenHosts.value.filter((h) => h !== host);
  ctxMenu.value = null;
}

function blockHost(host: string): void {
  if (host && !hiddenHosts.value.includes(host)) {
    hiddenHosts.value = [...hiddenHosts.value, host];
  }
  if (hostFilter.value === host) hostFilter.value = "";
  ctxMenu.value = null;
}

function unblockHost(host: string): void {
  hiddenHosts.value = hiddenHosts.value.filter((h) => h !== host);
}

function resetFilters(): void {
  search.value = "";
  methodFilter.value = "ALL";
  stateFilter.value = "all";
  sourceFilter.value = "all";
  hostFilter.value = "";
  hiddenHosts.value = [];
  hideStatic.value = false;
  onlyErrors.value = false;
}

function copyUrl(flow?: CaptureFlowSummary | null): void {
  const target = flow ?? activeFlow.value;
  if (target) emit("copyText", target.url, "已复制请求 URL");
  ctxMenu.value = null;
}

function copyCurl(): void {
  if (!activeFlow.value || !props.detail) return;
  const cmd = buildCaptureCurl(
    activeFlow.value,
    reqHeaders.value,
    decodedReq.value.text,
    decodedReq.value.binary,
  );
  emit("copyText", cmd, "已复制 cURL");
  ctxMenu.value = null;
}

function copyResponse(): void {
  if (!props.detail || decodedResp.value.binary || !decodedResp.value.text) return;
  let text = decodedResp.value.text;
  if (/json/i.test(respContentType.value) || /^[[{]/.test(text.trim())) {
    try {
      text = JSON.stringify(JSON.parse(text), null, 2);
    } catch {
      /* 保留原始文本 */
    }
  }
  emit("copyText", text, "已复制响应正文");
  ctxMenu.value = null;
}

function runExport(format: "har" | "json", filteredOnly: boolean): void {
  exportMenuOpen.value = false;
  const ids = filteredOnly ? filteredFlows.value.map((f) => f.id) : undefined;
  emit("exportFlows", format, ids);
}

function startResize(event: PointerEvent): void {
  if (!splitContainer.value) return;
  draggingSplit = true;
  const startX = event.clientX;
  const startWidth = listWidth.value;
  const maxWidth = Math.max(360, splitContainer.value.clientWidth - 440);

  const onMove = (moveEvent: PointerEvent) => {
    if (!draggingSplit) return;
    const next = Math.min(maxWidth, Math.max(300, startWidth + (moveEvent.clientX - startX)));
    listWidth.value = Math.round(next);
  };
  const onUp = () => {
    draggingSplit = false;
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    try {
      window.localStorage.setItem(SPLIT_STORAGE_KEY, String(listWidth.value));
    } catch {
      /* ignore storage error */
    }
  };
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
}

function focusSearch(): void {
  searchInput.value?.focus();
}

function triggerQuickExport(): void {
  if (props.flows.length) emit("exportFlows", "har");
}

onBeforeUnmount(() => {
  if (imageUrl.value) URL.revokeObjectURL(imageUrl.value);
});

defineExpose({
  focusSearch,
  triggerQuickExport,
  openDrawer,
});
</script>

<template>
  <section class="capture-workspace" @click="closeOverlays">
    <!-- ① 清爽单行控制栏 -->
    <header class="capture-toolbar">
      <div class="mode-group" role="group" aria-label="抓包模式">
        <button
          v-for="item in modes"
          :key="item.id"
          type="button"
          :class="{ active: mode === item.id }"
          :aria-pressed="mode === item.id"
          :disabled="running"
          @click="emit('setMode', item.id)"
        >
          {{ item.label }}
        </button>
      </div>

      <select
        class="device-select"
        :value="selectedSerial"
        :disabled="devicesLoading || running"
        aria-label="选择抓包设备"
        @change="emit('selectDevice', ($event.target as HTMLSelectElement).value)"
      >
        <option value="">
          {{ devicesLoading ? "扫描设备中…" : onlineDevices.length ? "仅本地代理（无设备）" : "未检测到在线设备" }}
        </option>
        <option v-for="dev in onlineDevices" :key="dev.serial" :value="dev.serial">
          {{ deviceOptionLabel(dev) }}
        </option>
      </select>

      <button
        type="button"
        class="toolbar-btn"
        :disabled="devicesLoading || running"
        title="刷新在线 Android 设备"
        @click="emit('refreshDevices')"
      >
        刷新
      </button>

      <div class="connect-menu-wrap" @click.stop>
        <button
          type="button"
          class="toolbar-btn"
          :class="{ 'is-connecting': Boolean(connectingAddress) }"
          :disabled="running || Boolean(connectingAddress)"
          title="连接无线调试或模拟器 ADB（IP:端口）"
          @click="toggleConnectMenu"
        >
          {{ connectingAddress ? "连接中…" : "连接 ▾" }}
        </button>
        <div v-if="connectMenuOpen" class="connect-dropdown" role="dialog" aria-label="连接网络 ADB 设备">
          <strong class="connect-title">连接模拟器 / 无线设备</strong>
          <form class="connect-form" @submit.prevent="submitConnect">
            <input
              ref="connectInputEl"
              v-model="connectInput"
              type="text"
              placeholder="192.168.1.46:5555"
              aria-label="设备 IP 和端口"
              spellcheck="false"
            />
            <button type="submit" :disabled="Boolean(connectingAddress) || !connectInput.trim()">
              {{ connectingAddress ? "连接中" : "连接" }}
            </button>
          </form>
          <p v-if="connectError" class="connect-error">{{ connectError }}</p>
          <template v-if="recentTcpDevices.length">
            <div class="menu-sep" />
            <span class="connect-subtitle">最近连接</span>
            <div v-for="addr in recentTcpDevices" :key="addr" class="recent-tcp-row">
              <button
                type="button"
                class="recent-tcp-btn"
                :disabled="Boolean(connectingAddress)"
                @click="connectInput = addr; emit('connectDevice', addr)"
              >
                <i class="tcp-dot" :class="{ on: isAddressOnline(addr) }" />
                <span class="mono">{{ addr }}</span>
                <small>{{ isAddressOnline(addr) ? "在线" : "重连" }}</small>
              </button>
              <button
                type="button"
                class="recent-tcp-del"
                title="从历史移除"
                aria-label="移除历史设备"
                @click="emit('removeRecentTcpDevice', addr)"
              >
                ×
              </button>
            </div>
          </template>
        </div>
      </div>

      <span class="toolbar-spacer" />

      <button
        v-if="running"
        type="button"
        class="toolbar-btn"
        :class="{ 'is-paused': paused }"
        :title="paused ? '恢复列表自动刷新' : '暂停列表刷新（后台继续抓包）'"
        @click="emit('togglePaused')"
      >
        {{ paused ? (pendingNewCount ? `恢复 (+${pendingNewCount})` : "恢复刷新") : "暂停" }}
      </button>

      <button type="button" class="toolbar-btn" :disabled="!flows.length" @click="emit('clearFlows')">
        清空
      </button>

      <div class="export-menu-wrap" @click.stop>
        <button
          type="button"
          class="toolbar-btn"
          :disabled="!flows.length"
          @click="exportMenuOpen = !exportMenuOpen"
        >
          导出{{ exportRedact ? "·脱敏" : "" }} ▾
        </button>
        <div v-if="exportMenuOpen" class="export-dropdown" role="menu">
          <label class="redact-toggle">
            <input
              type="checkbox"
              :checked="exportRedact"
              @change="emit('setExportRedact', ($event.target as HTMLInputElement).checked)"
            />
            <span>脱敏导出（遮蔽 Token / Cookie / 密码）</span>
          </label>
          <div class="menu-sep" />
          <button type="button" role="menuitem" @click="runExport('har', false)">
            导出全部 HAR 1.2
          </button>
          <button type="button" role="menuitem" @click="runExport('har', true)">
            导出筛选结果 HAR 1.2
          </button>
          <button type="button" role="menuitem" @click="runExport('json', false)">
            导出全部 JSON
          </button>
        </div>
      </div>

      <button type="button" class="toolbar-btn" @click="openDrawer('engine')">环境设置</button>

      <button
        type="button"
        class="primary-capture-btn"
        :class="{ running }"
        :disabled="busy"
        @click="emit('toggleCapture')"
      >
        {{ busy ? "处理中…" : running ? "停止抓包" : "开始抓包" }}
      </button>
    </header>

    <!-- ② 仅在异常 / 残留 / 警告时显示的条件提示条 -->
    <div v-if="statusBanner" class="inline-banner" :class="statusBanner.tone">
      <span class="banner-text">{{ statusBanner.text }}</span>
      <button
        v-if="statusBanner.action === 'restore'"
        type="button"
        class="restore-btn"
        @click="emit('cleanupDevice', selectedSerial || dirtyDevices[0]?.serial)"
      >
        一键恢复设备网络
      </button>
    </div>

    <!-- 运行中精简状态条（单行 26px） -->
    <div v-else-if="running" class="running-strip">
      <i class="live-dot" />
      <span>
        {{ status?.transparentOn ? "Root 透明" : status?.serial ? "USB 代理" : "本地代理" }}
        · :{{ status?.port ?? port }}
        <template v-if="status?.bridgePort && status?.transparentOn">
          → 桥 :{{ status.bridgePort }}
        </template>
      </span>
      <button
        v-if="probe"
        type="button"
        class="strip-link"
        :class="probe.hasSystemCert || status?.certOk ? 'ok' : 'warn'"
        @click="openDrawer('cert')"
      >
        {{ probe.hasSystemCert || status?.certOk ? "系统证书已装" : "用户证书待装" }}
      </button>
      <span class="band-spacer" />
      <button type="button" class="strip-link" @click="openDrawer('device')">设备状态</button>
    </div>

    <!-- ③④ 主从双栏（支持拖拽调宽） -->
    <div
      ref="splitContainer"
      class="capture-split"
      :style="{ gridTemplateColumns: `${listWidth}px 6px minmax(0, 1fr)` }"
    >
      <!-- 左侧请求列表 -->
      <section class="flow-list-panel">
        <div class="filter-bar">
          <div class="search-row">
            <input
              ref="searchInput"
              v-model="search"
              type="search"
              placeholder="搜索 URL / 参数 / 响应正文 (Ctrl+K)"
              aria-label="搜索抓包记录"
            />
            <button
              type="button"
              class="pill-toggle"
              :class="{ active: showMoreFilters || activeFilterCount > 0 }"
              @click="showMoreFilters = !showMoreFilters"
            >
              筛选{{ activeFilterCount ? ` (${activeFilterCount})` : "" }}
            </button>
          </div>

          <div class="quick-filter-row">
            <button
              type="button"
              class="pill-toggle"
              :class="{ active: hideStatic }"
              title="隐藏图片、字体、CSS、JS 等静态资源"
              @click="hideStatic = !hideStatic"
            >
              隐藏静态
            </button>
            <button
              type="button"
              class="pill-toggle"
              :class="{ active: onlyErrors }"
              @click="onlyErrors = !onlyErrors"
            >
              仅异常
            </button>
            <button
              type="button"
              class="pill-toggle"
              @click="newestFirst = !newestFirst"
            >
              {{ newestFirst ? "最新在前" : "最早在前" }}
            </button>
            <span class="band-spacer" />
            <span class="count-tag">{{ filteredFlows.length }} / {{ flows.length }}</span>
          </div>

          <div v-if="showMoreFilters" class="advanced-filter-row">
            <select v-model="hostFilter" aria-label="域名筛选">
              <option value="">全部域名 ({{ availableHosts.length }})</option>
              <option v-for="[host, count] in availableHosts" :key="host" :value="host">
                {{ host }} ({{ count }})
              </option>
            </select>
            <select v-model="methodFilter" aria-label="HTTP 方法筛选">
              <option value="ALL">全部方法</option>
              <option v-for="m in availableMethods" :key="m" :value="m">{{ m }}</option>
            </select>
            <select v-model="stateFilter" aria-label="状态筛选">
              <option value="all">全部状态</option>
              <option value="2xx">2xx</option>
              <option value="3xx">3xx</option>
              <option value="4xx">4xx</option>
              <option value="5xx">5xx</option>
              <option value="pending">进行中</option>
              <option value="error">失败</option>
            </select>
            <select v-model="sourceFilter" aria-label="来源筛选">
              <option value="all">全部来源</option>
              <option value="proxy">PROXY</option>
              <option value="redir">REDIR</option>
            </select>
          </div>

          <div v-if="hostFilter || hiddenHosts.length" class="chip-strip">
            <button v-if="hostFilter" type="button" class="filter-chip only" @click="hostFilter = ''">
              仅看: {{ hostFilter }} ×
            </button>
            <button
              v-for="host in hiddenHosts"
              :key="host"
              type="button"
              class="filter-chip blocked"
              @click="unblockHost(host)"
            >
              已屏蔽: {{ host }} ×
            </button>
          </div>
        </div>

        <!-- 自适应空态引导 -->
        <div v-if="!filteredFlows.length" class="panel-empty">
          <template v-if="flows.length">
            <span class="empty-badge">FLT</span>
            <strong>没有匹配的请求</strong>
            <p>当前筛选条件隐藏了所有 {{ flows.length }} 条记录。</p>
            <button type="button" class="empty-action-btn" @click="resetFilters">重置筛选</button>
          </template>

          <template v-else-if="running">
            <span class="empty-badge live">LIVE</span>
            <strong>等待设备流量…</strong>
            <p>在设备上操作目标 App，HTTP/HTTPS 请求会实时出现在这里。右键请求可快速过滤或屏蔽域名。</p>
          </template>

          <template v-else-if="probe && probe.rootMode">
            <span class="empty-badge ok">ROOT</span>
            <strong>已就绪：{{ probe.model || probe.serial }}</strong>
            <p>
              Android {{ probe.release }} · {{ probe.rootMode }} root ·
              {{ probe.hasSystemCert ? "系统证书已就绪" : "开始抓包时将自动安装系统证书" }}。
            </p>
            <button type="button" class="empty-action-btn primary" :disabled="busy" @click="emit('toggleCapture')">
              开始 Root 透明抓包
            </button>
          </template>

          <template v-else-if="probe">
            <span class="empty-badge">USB</span>
            <strong>未 Root 真机 · 3 步开始</strong>
            <ol class="guide-steps">
              <li>
                <span>1. 推送并手动安装用户 CA 证书</span>
                <button type="button" :disabled="certBusy" @click="emit('pushCert', false)">推送</button>
              </li>
              <li>
                <span>2. 自家 App Debug 配置信任用户 CA</span>
                <button type="button" @click="openDrawer('hooks')">模板</button>
              </li>
              <li>
                <span>3. 启动参数加 <code>KITOVA_HTTP_PROXY</code></span>
                <button
                  type="button"
                  @click="emit('copyText', `--dart-define=KITOVA_HTTP_PROXY=127.0.0.1:${port}`, '已复制启动参数')"
                >
                  复制
                </button>
              </li>
            </ol>
            <button type="button" class="empty-action-btn primary" :disabled="busy" @click="emit('toggleCapture')">
              开始 USB 代理抓包
            </button>
          </template>

          <template v-else>
            <span class="empty-badge">CAP</span>
            <strong>选择在线设备开始抓包</strong>
            <p>支持 Root 模拟器透明抓包（全流量免改代码），也支持未 Root 真机 USB 代理抓包。</p>
            <div class="empty-actions">
              <button
                v-if="recentTcpDevices.length"
                type="button"
                class="empty-action-btn primary"
                :disabled="Boolean(connectingAddress)"
                @click="emit('connectDevice', recentTcpDevices[0]!)"
              >
                {{ connectingAddress ? `正在重连 ${connectingAddress}…` : `重连 ${recentTcpDevices[0]}` }}
              </button>
              <button type="button" class="empty-action-btn" :disabled="devicesLoading" @click="emit('refreshDevices')">
                刷新设备
              </button>
            </div>
          </template>
        </div>

        <div
          v-else
          class="flow-scroll"
          role="list"
          tabindex="0"
          aria-label="抓包请求列表（支持上下方向键切换）"
          @keydown="onListKeydown"
        >
          <div
            v-for="flow in filteredFlows"
            :key="flow.id"
            :data-flow-id="flow.id"
            role="listitem"
            tabindex="0"
            class="flow-row"
            :class="{ active: flow.id === selectedId, errored: Boolean(flow.error || flow.status >= 400) }"
            :aria-current="flow.id === selectedId ? 'true' : undefined"
            @click="selectRow(flow.id)"
            @keydown.enter.prevent="selectRow(flow.id)"
            @keydown.space.prevent="selectRow(flow.id)"
            @contextmenu="openContextMenu($event, flow)"
          >
            <span class="method-tag" :data-method="flow.method.toLocaleUpperCase()">
              {{ flow.method }}
            </span>
            <div class="flow-main">
              <strong class="flow-path" :title="flow.url">{{ shortPath(flow.path) }}</strong>
              <div class="flow-meta" :title="flow.url">
                <span class="flow-host">{{ flow.host }}</span>
                <span class="meta-dot">·</span>
                <span class="meta-num">{{ formatBytes(flow.respLen) }}</span>
                <span class="meta-dot">·</span>
                <span class="meta-num">{{ formatTime(flow.tsMs) }}</span>
                <em
                  v-if="flowTypeBadge(flow).label"
                  class="type-tag"
                  :class="flowTypeBadge(flow).kind"
                >
                  {{ flowTypeBadge(flow).label }}
                </em>
                <em class="src-tag" :class="flow.source">
                  {{ flow.source === "redir" ? "REDIR" : "PROXY" }}
                </em>
              </div>
            </div>
            <div class="flow-metrics">
              <span class="flow-status" :class="statusTone(flow)">
                {{ flow.error ? "ERR" : flow.status || "…" }}
              </span>
              <span class="flow-dur">{{ flow.pending ? "…" : `${flow.durationMs}ms` }}</span>
            </div>
          </div>
        </div>
      </section>

      <!-- 可拖拽分割线 -->
      <div
        class="split-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label="调整列表与详情宽度"
        @pointerdown.prevent="startResize"
      />

      <!-- 右侧请求详情 -->
      <section class="flow-detail-panel">
        <header class="detail-header">
          <div class="detail-title">
            <strong :title="activeFlow?.url">{{ activeFlow ? activeFlow.path || "/" : "请求详情" }}</strong>
            <span v-if="activeFlow">
              <b :class="statusTone(activeFlow)">
                {{ activeFlow.error ? "ERROR" : activeFlow.status || "进行中" }} {{ activeFlow.reason }}
              </b>
              · {{ activeFlow.method }} · {{ activeFlow.host }} · {{ activeFlow.durationMs }} ms ·
              请求 {{ formatBytes(activeFlow.reqLen) }} · 响应 {{ formatBytes(activeFlow.respLen) }}
            </span>
          </div>
          <div v-if="activeFlow" class="detail-actions">
            <button type="button" @click="copyUrl()">复制 URL</button>
            <button type="button" :disabled="detailLoading || !detail" @click="copyCurl">
              复制 cURL
            </button>
            <button
              type="button"
              :disabled="detailLoading || !detail || decodedResp.binary || !decodedResp.text"
              @click="copyResponse"
            >
              复制响应
            </button>
          </div>
        </header>

        <div v-if="!activeFlow" class="panel-empty">
          <span class="empty-badge">REQ</span>
          <strong>选择一条抓包记录</strong>
          <p>在「响应」「请求」「Headers」「原始数据」「概览」页签中查看完整报文（支持 JSON 树、图片预览与正文关键词查找）。</p>
        </div>

        <template v-else>
          <div class="detail-tabs" role="tablist" aria-label="请求详情页签">
            <button
              v-for="tab in detailTabs"
              :key="tab.id"
              type="button"
              role="tab"
              :aria-selected="detailTab === tab.id"
              :class="{ active: detailTab === tab.id }"
              @click="detailTab = tab.id"
            >
              <span>{{ tab.label }}</span>
              <em
                v-if="tab.id === 'request' && requestBadgeCount > 0"
                class="tab-badge"
              >
                {{ requestBadgeCount }}
              </em>
              <i
                v-else-if="tab.id === 'request' && hasRequestPayload"
                class="tab-dot"
                aria-hidden="true"
              />
            </button>
            <span class="band-spacer" />
            <span class="src-tag" :class="activeFlow.source">
              {{ activeFlow.source === "redir" ? "REDIR" : "PROXY" }}
            </span>
          </div>

          <div v-if="detailError" class="inline-banner error">{{ detailError }}</div>
          <div v-if="activeFlow.error" class="inline-banner error">错误：{{ activeFlow.error }}</div>
          <div v-if="detailLoading" class="panel-empty">正在读取报文详情…</div>

          <div
            v-else
            class="detail-scroll"
            :class="{ 'fill-mode': detailTab === 'response' }"
          >
            <!-- 默认首屏：响应（独占完整高度） -->
            <div v-if="detailTab === 'response'" class="pane-fill">
              <section v-if="imageMime && imageUrl" class="image-preview-card fill-card">
                <header>
                  <strong>图片预览</strong>
                  <span>{{ imageMime }} · {{ formatBytes(activeFlow.respLen) }}</span>
                </header>
                <div class="image-stage">
                  <img :src="imageUrl" :alt="activeFlow.path || '响应图片预览'" />
                </div>
              </section>
              <NetworkBodyViewer
                v-else
                title="响应 Body"
                :body="decodedResp.text"
                :content-type="respContentType"
                :content-length="activeFlow.respLen"
                :binary="decodedResp.binary"
                :truncated="Boolean(detail?.respTruncated)"
                searchable
                @copy-text="(text, label) => emit('copyText', text, label)"
              />
            </div>

            <!-- 请求（Query / Multipart / Request Body） -->
            <div v-else-if="detailTab === 'request'" class="request-tab-layout">
              <div v-if="!hasRequestPayload" class="tab-empty-state">
                <span class="empty-badge">REQ</span>
                <strong>无请求参数或 Body</strong>
                <p>当前 {{ activeFlow.method }} 请求不包含 Query 参数、表单项或请求体。</p>
                <div class="tab-empty-actions">
                  <button type="button" @click="detailTab = 'headers'">查看 Headers</button>
                  <button type="button" @click="detailTab = 'response'">返回响应</button>
                </div>
              </div>

              <template v-else>
                <section v-if="queryParams.length" class="kv-card">
                  <header>
                    <strong>Query 参数</strong>
                    <span>{{ queryParams.length }}</span>
                  </header>
                  <dl>
                    <div v-for="([idx, item]) in queryParams.entries()" :key="idx">
                      <dt>{{ item.name }}</dt>
                      <dd>{{ item.value }}</dd>
                    </div>
                  </dl>
                </section>

                <section v-if="multipartParts.length" class="kv-card">
                  <header>
                    <strong>Multipart 表单</strong>
                    <span>{{ multipartParts.length }} 项</span>
                  </header>
                  <dl>
                    <div v-for="([idx, part]) in multipartParts.entries()" :key="idx">
                      <dt>{{ part.name || "(未命名)" }}</dt>
                      <dd>
                        <template v-if="part.filename">
                          文件：{{ part.filename }}（{{ part.contentType || "binary" }} · {{ formatBytes(part.size) }}）
                        </template>
                        <template v-else>{{ part.text || formatBytes(part.size) }}</template>
                      </dd>
                    </div>
                  </dl>
                </section>

                <NetworkBodyViewer
                  v-if="activeFlow.reqLen > 0"
                  class="req-body-viewer"
                  title="Request Body"
                  :body="decodedReq.text"
                  :content-type="reqContentType"
                  :content-length="activeFlow.reqLen"
                  :binary="decodedReq.binary"
                  :truncated="Boolean(detail?.reqTruncated)"
                  searchable
                  @copy-text="(text, label) => emit('copyText', text, label)"
                />
              </template>
            </div>

            <!-- Headers -->
            <div v-else-if="detailTab === 'headers'" class="detail-stack">
              <section class="kv-card">
                <header>
                  <strong>请求 Headers</strong>
                  <span>{{ reqHeaders.length }}</span>
                </header>
                <p v-if="!reqHeaders.length" class="card-empty">没有请求头</p>
                <dl v-else>
                  <div v-for="([idx, h]) in reqHeaders.entries()" :key="idx">
                    <dt>{{ h.name }}</dt>
                    <dd>{{ h.value }}</dd>
                  </div>
                </dl>
              </section>
              <section class="kv-card">
                <header>
                  <strong>响应 Headers</strong>
                  <span>{{ respHeaders.length }}</span>
                </header>
                <p v-if="!respHeaders.length" class="card-empty">没有响应头</p>
                <dl v-else>
                  <div v-for="([idx, h]) in respHeaders.entries()" :key="idx">
                    <dt>{{ h.name }}</dt>
                    <dd>{{ h.value }}</dd>
                  </div>
                </dl>
              </section>
            </div>

            <!-- 原始数据 -->
            <div v-else-if="detailTab === 'raw'" class="detail-stack">
              <section class="raw-card">
                <header><strong>原始请求</strong></header>
                <pre>{{ formatRawRequestBlock(activeFlow, reqHeaders) }}</pre>
                <pre class="hex">{{ rawRequestHex }}</pre>
              </section>
              <section class="raw-card">
                <header><strong>原始响应</strong></header>
                <pre>{{ formatRawResponseBlock(activeFlow, respHeaders) }}</pre>
                <pre class="hex">{{ rawResponseHex }}</pre>
              </section>
            </div>

            <!-- 概览 -->
            <div v-else class="overview-grid">
              <dl>
                <div>
                  <dt>完整 URL</dt>
                  <dd class="mono">{{ activeFlow.url }}</dd>
                </div>
                <div>
                  <dt>方法 / 协议</dt>
                  <dd class="mono">{{ activeFlow.method }} · {{ activeFlow.httpVersion }}</dd>
                </div>
                <div>
                  <dt>时间</dt>
                  <dd>{{ formatTime(activeFlow.tsMs) }} · 耗时 {{ activeFlow.durationMs }} ms</dd>
                </div>
                <div>
                  <dt>采集来源</dt>
                  <dd>{{ activeFlow.source === "redir" ? "Root 透明重定向桥 (REDIR)" : "USB 代理 (PROXY)" }}</dd>
                </div>
                <div>
                  <dt>客户端</dt>
                  <dd class="mono">{{ activeFlow.client || "—" }}</dd>
                </div>
                <div>
                  <dt>目标地址</dt>
                  <dd class="mono">{{ activeFlow.host }}:{{ activeFlow.port }}</dd>
                </div>
                <div>
                  <dt>请求大小 / 类型</dt>
                  <dd>{{ formatBytes(activeFlow.reqLen) }} · {{ reqContentType || "无" }}</dd>
                </div>
                <div>
                  <dt>响应大小 / 类型</dt>
                  <dd>{{ formatBytes(activeFlow.respLen) }} · {{ respContentType || "无" }}</dd>
                </div>
              </dl>
            </div>
          </div>
        </template>
      </section>
    </div>

    <!-- 请求列表右键菜单 -->
    <div
      v-if="ctxMenu"
      class="ctx-menu"
      role="menu"
      :style="{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }"
      @click.stop
    >
      <button type="button" role="menuitem" @click="onlyHost(ctxMenu.flow.host)">
        仅看域名 {{ ctxMenu.flow.host }}
      </button>
      <button type="button" role="menuitem" @click="blockHost(ctxMenu.flow.host)">
        屏蔽域名 {{ ctxMenu.flow.host }}
      </button>
      <div class="menu-sep" />
      <button type="button" role="menuitem" @click="copyUrl(ctxMenu.flow)">复制 URL</button>
      <button
        type="button"
        role="menuitem"
        @click="ctxMenu.flow.id === selectedId && detail ? copyCurl() : selectRow(ctxMenu.flow.id)"
      >
        {{ ctxMenu.flow.id === selectedId && detail ? "复制 cURL" : "查看详情" }}
      </button>
      <div class="menu-sep" />
      <button
        type="button"
        role="menuitem"
        class="danger"
        @click="emit('removeFlow', ctxMenu.flow.id); ctxMenu = null"
      >
        从列表移除此条
      </button>
    </div>

    <CaptureSetupDrawer
      v-if="drawerOpen"
      :port="port"
      :running="running"
      :ca-info="caInfo"
      :cert-busy="certBusy"
      :cert-message="certMessage"
      :devices="devices"
      :selected-serial="selectedSerial"
      :probe="probe"
      :probing="probing"
      :dirty-devices="dirtyDevices"
      :diag-path="diagPath"
      :diag-content="diagContent"
      :projects="projects"
      :project-hooks="projectHooks"
      :initial-section="drawerSection"
      @close="drawerOpen = false"
      @update-port="emit('setPort', $event)"
      @load-cert="emit('loadCert', $event)"
      @push-cert="emit('pushCert', $event)"
      @probe-device="emit('probeDevice')"
      @cleanup-device="emit('cleanupDevice', $event)"
      @load-diag-log="emit('loadDiagLog')"
      @check-project-hooks="emit('checkProjectHooks', $event)"
      @copy-text="(text, label) => emit('copyText', text, label)"
    />
  </section>
</template>

<style scoped>
.capture-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 8px;
  overflow: hidden;
}

.capture-toolbar {
  min-height: 44px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 10px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.mode-group {
  display: flex;
  padding: 2px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.mode-group button {
  min-height: 26px;
  padding: 0 10px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.mode-group button.active {
  color: var(--kt-bg);
  background: var(--kt-text);
  font-weight: 650;
}

.device-select {
  min-width: 210px;
  max-width: 340px;
  min-height: 30px;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.toolbar-spacer,
.band-spacer {
  flex: 1;
}

.toolbar-btn,
.primary-capture-btn,
.restore-btn {
  min-height: 30px;
  padding: 0 10px;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.toolbar-btn {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
}

.toolbar-btn:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.toolbar-btn.is-paused {
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 10%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-warning) 36%, var(--kt-border));
}

.primary-capture-btn {
  min-width: 88px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 82%, #000);
  font-weight: 650;
}

.primary-capture-btn.running {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 10%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 38%, var(--kt-border));
}

.restore-btn {
  min-height: 24px;
  padding: 0 9px;
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 12%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-warning) 40%, var(--kt-border));
  font-weight: 600;
}

.export-menu-wrap,
.connect-menu-wrap {
  position: relative;
}

.export-dropdown,
.connect-dropdown,
.ctx-menu {
  z-index: 50;
  padding: 6px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
  box-shadow: var(--kt-shadow-pop);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.export-dropdown {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  width: 248px;
}

.connect-dropdown {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  width: 280px;
  padding: 10px;
  gap: 6px;
}

.connect-title {
  font-size: var(--kt-fs-xs);
  color: var(--kt-text);
}

.connect-subtitle {
  font-size: 11px;
  color: var(--kt-text-muted);
  padding: 0 2px;
}

.connect-form {
  display: flex;
  gap: 6px;
}

.connect-form input {
  min-width: 0;
  flex: 1;
  min-height: 28px;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.connect-form button {
  flex: 0 0 auto;
  min-height: 28px;
  padding: 0 11px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 82%, #000);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  cursor: pointer;
}

.connect-error {
  margin: 0;
  font-size: 11px;
  line-height: 1.4;
  color: var(--kt-danger);
  overflow-wrap: anywhere;
}

.recent-tcp-row {
  display: flex;
  align-items: center;
  gap: 4px;
}

.recent-tcp-btn {
  min-width: 0;
  flex: 1;
  min-height: 28px;
  padding: 0 7px;
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  text-align: left;
}

.recent-tcp-btn:hover:not(:disabled) {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.recent-tcp-btn small {
  margin-left: auto;
  font-size: 11px;
  color: var(--kt-text-muted);
}

.tcp-dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--kt-text-muted);
  opacity: 0.45;
}

.tcp-dot.on {
  background: var(--kt-success);
  opacity: 1;
}

.recent-tcp-del {
  width: 24px;
  height: 24px;
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: 14px;
  line-height: 1;
}

.recent-tcp-del:hover {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 10%, var(--kt-surface));
}

.empty-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 8px;
  margin-top: 4px;
}

.toolbar-btn.is-connecting {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 40%, var(--kt-border));
}

.ctx-menu {
  position: fixed;
  width: 196px;
}

.redact-toggle {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 8px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
  cursor: pointer;
}

.menu-sep {
  height: 1px;
  margin: 4px 6px;
  background: var(--kt-border);
}

.export-dropdown button,
.ctx-menu button {
  min-height: 28px;
  padding: 0 8px;
  text-align: left;
  color: var(--kt-text-dim);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.export-dropdown button:hover,
.ctx-menu button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.ctx-menu button.danger:hover {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 10%, var(--kt-surface));
}

.inline-banner {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 6px 10px;
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
  border: 1px solid var(--kt-border);
}

.banner-text {
  flex: 1;
  min-width: 0;
}

.inline-banner.error {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 8%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 32%, var(--kt-border));
}

.inline-banner.warn {
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 8%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-warning) 32%, var(--kt-border));
}

.running-strip {
  flex: 0 0 auto;
  min-height: 26px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.live-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--kt-success);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--kt-success) 20%, transparent);
}

.strip-link {
  padding: 1px 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  cursor: pointer;
}

.strip-link.ok {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 32%, var(--kt-border));
}

.strip-link.warn {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 35%, var(--kt-border));
}

.capture-split {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  overflow: hidden;
}

.split-resizer {
  cursor: col-resize;
  position: relative;
}

.split-resizer::after {
  content: "";
  position: absolute;
  top: 12px;
  bottom: 12px;
  left: 2px;
  width: 2px;
  border-radius: 2px;
  background: transparent;
  transition: background 120ms ease;
}

.split-resizer:hover::after {
  background: var(--kt-accent);
}

.flow-list-panel,
.flow-detail-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.filter-bar {
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px;
  border-bottom: 1px solid var(--kt-border);
}

.search-row,
.quick-filter-row,
.advanced-filter-row,
.chip-strip {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-wrap: wrap;
}

.search-row input {
  min-width: 0;
  flex: 1;
  min-height: 28px;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.advanced-filter-row select {
  min-height: 26px;
  max-width: 170px;
  padding: 0 6px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.pill-toggle {
  min-height: 24px;
  padding: 0 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: 11px;
  cursor: pointer;
  white-space: nowrap;
}

.pill-toggle:hover {
  color: var(--kt-text);
  border-color: var(--kt-border-strong);
}

.pill-toggle.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 42%, var(--kt-border));
  font-weight: 600;
}

.filter-chip {
  min-height: 22px;
  padding: 0 7px;
  font-size: 11px;
  border-radius: 999px;
  cursor: pointer;
  border: 1px solid var(--kt-border);
  background: var(--kt-surface-2);
}

.filter-chip.only {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 36%, var(--kt-border));
}

.filter-chip.blocked {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 36%, var(--kt-border));
}

.count-tag {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.flow-scroll {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 4px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  outline: none;
}

.flow-row {
  width: 100%;
  flex: 0 0 auto;
  display: grid;
  grid-template-columns: 48px minmax(0, 1fr) 54px;
  align-items: center;
  gap: 8px;
  padding: 7px 8px;
  text-align: left;
  color: var(--kt-text);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  user-select: none;
}

.flow-row:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: -1px;
}

.flow-row:hover {
  background: var(--kt-surface-hover);
}

.flow-row.errored {
  background: color-mix(in srgb, var(--kt-danger) 5%, transparent);
}

.flow-row.active {
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 40%, var(--kt-border));
}

.method-tag {
  align-self: start;
  margin-top: 1px;
  padding: 2px 4px;
  text-align: center;
  font-family: var(--kt-font-mono);
  font-size: 11px;
  font-weight: 700;
  line-height: 1.25;
  border-radius: var(--kt-radius-xs);
  color: var(--kt-accent);
  background: color-mix(in srgb, var(--kt-accent) 10%, transparent);
}

.method-tag[data-method="POST"],
.method-tag[data-method="PUT"],
.method-tag[data-method="PATCH"] {
  color: var(--kt-warning);
  background: color-mix(in srgb, var(--kt-warning) 12%, transparent);
}

.method-tag[data-method="DELETE"] {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 10%, transparent);
}

.flow-main {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
  text-align: left;
}

.flow-path {
  display: block;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: left;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  line-height: 1.35;
}

.flow-meta {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  overflow: hidden;
  white-space: nowrap;
  text-align: left;
  color: var(--kt-text-muted);
  font-size: 11px;
  line-height: 1.25;
}

.flow-host {
  min-width: 0;
  flex: 0 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
}

.meta-dot {
  flex: 0 0 auto;
  opacity: 0.65;
}

.meta-num {
  flex: 0 0 auto;
  font-variant-numeric: tabular-nums;
}

.type-tag {
  flex: 0 0 auto;
  font-style: normal;
  font-family: var(--kt-font-mono);
  font-size: 10px;
  line-height: 1.2;
  padding: 1px 4px;
  border-radius: 3px;
  border: 1px solid var(--kt-border);
  color: var(--kt-text-muted);
}

.type-tag.json {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 32%, var(--kt-border));
}

.type-tag.img {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 32%, var(--kt-border));
}

.type-tag.html,
.type-tag.xml {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 32%, var(--kt-border));
}

.src-tag {
  flex: 0 0 auto;
  font-style: normal;
  font-family: var(--kt-font-mono);
  font-size: 10px;
  line-height: 1.2;
  padding: 1px 4px;
  border-radius: 3px;
  border: 1px solid var(--kt-border);
  color: var(--kt-text-muted);
}

.src-tag.redir {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 34%, var(--kt-border));
}

.src-tag.proxy {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 32%, var(--kt-border));
}

.flow-metrics {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
  white-space: nowrap;
}

.flow-status,
.flow-dur {
  font-family: var(--kt-font-mono);
  text-align: right;
  font-variant-numeric: tabular-nums;
  line-height: 1.25;
}

.flow-status {
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.flow-dur {
  font-size: 11px;
  color: var(--kt-text-muted);
}

.flow-status.success,
.detail-title b.success {
  color: var(--kt-success);
}

.flow-status.warning,
.detail-title b.warning {
  color: var(--kt-warning);
}

.flow-status.error,
.detail-title b.error {
  color: var(--kt-danger);
}

.flow-status.redirect,
.detail-title b.redirect {
  color: var(--kt-accent);
}

.detail-header {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 12px;
  border-bottom: 1px solid var(--kt-border);
}

.detail-title {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.detail-title strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
}

.detail-title span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.detail-actions {
  flex: 0 0 auto;
  display: flex;
  gap: 5px;
}

.detail-actions button {
  min-height: 26px;
  padding: 0 9px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.detail-actions button:hover:not(:disabled) {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 40%, var(--kt-border));
}

.detail-tabs {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--kt-border);
}

.detail-tabs button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-height: 26px;
  padding: 0 10px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.detail-tabs button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  font-weight: 650;
}

.tab-badge {
  min-width: 16px;
  padding: 0 4px;
  border-radius: 999px;
  font-style: normal;
  font-family: var(--kt-font-mono);
  font-size: 10px;
  line-height: 15px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  font-variant-numeric: tabular-nums;
}

.detail-tabs button.active .tab-badge {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 35%, var(--kt-border));
}

.tab-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--kt-accent);
}

.detail-scroll {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
}

.detail-scroll.fill-mode {
  overflow: hidden;
}

.pane-fill {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.request-tab-layout {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.request-tab-layout > .kv-card {
  flex: 0 0 auto;
}

.req-body-viewer {
  min-height: 260px;
  flex: 1;
}

.tab-empty-state {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px 20px;
  text-align: center;
  color: var(--kt-text-muted);
}

.tab-empty-state strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.tab-empty-state p {
  margin: 0;
  max-width: 340px;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.tab-empty-actions {
  display: flex;
  gap: 8px;
  margin-top: 4px;
}

.tab-empty-actions button {
  min-height: 26px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.tab-empty-actions button:hover {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 40%, var(--kt-border));
}

.detail-stack,
.overview-grid {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.overview-grid dl,
.kv-card dl {
  margin: 0;
  display: flex;
  flex-direction: column;
}

.overview-grid dl > div,
.kv-card dl > div {
  display: grid;
  grid-template-columns: 150px minmax(0, 1fr);
  gap: 10px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.overview-grid dl > div:last-child,
.kv-card dl > div:last-child {
  border-bottom: 0;
}

.overview-grid dt,
.kv-card dt {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  overflow-wrap: anywhere;
}

.overview-grid dd,
.kv-card dd {
  margin: 0;
  color: var(--kt-text);
  overflow-wrap: anywhere;
  font-family: var(--kt-font-mono);
}

.kv-card,
.raw-card,
.image-preview-card {
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  overflow: hidden;
}

.kv-card header,
.raw-card header,
.image-preview-card header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 7px 10px;
  font-size: var(--kt-fs-xs);
  border-bottom: 1px solid var(--kt-border);
  background: var(--kt-surface);
}

.kv-card header span,
.image-preview-card header span {
  color: var(--kt-text-muted);
}

.card-empty {
  margin: 0;
  padding: 10px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.image-preview-card.fill-card {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
}

.image-stage {
  min-height: 0;
  flex: 1;
  padding: 14px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: auto;
  background: var(--kt-surface);
}

.image-stage img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
  border-radius: var(--kt-radius-sm);
  border: 1px solid var(--kt-border);
}

.raw-card pre {
  margin: 0;
  padding: 10px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  background: var(--kt-surface);
}

.raw-card pre.hex {
  border-top: 1px solid var(--kt-border);
  background: var(--kt-surface-2);
  color: var(--kt-text-dim);
}

.panel-empty {
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px 20px;
  text-align: center;
  color: var(--kt-text-muted);
}

.empty-badge {
  min-width: 48px;
  padding: 4px 8px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed color-mix(in srgb, var(--kt-accent) 42%, var(--kt-border));
  border-radius: 6px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.empty-badge.ok,
.empty-badge.live {
  color: var(--kt-success);
  background: color-mix(in srgb, var(--kt-success) 10%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-success) 40%, var(--kt-border));
}

.panel-empty strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.panel-empty p {
  max-width: 360px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.guide-steps {
  width: min(320px, 100%);
  margin: 4px 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 6px;
  text-align: left;
}

.guide-steps li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-dim);
}

.guide-steps button,
.empty-action-btn {
  min-height: 26px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.empty-action-btn.primary {
  margin-top: 4px;
  min-height: 30px;
  padding: 0 14px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 82%, #000);
  font-weight: 650;
}

.mono {
  font-family: var(--kt-font-mono);
}

button:focus-visible,
input:focus-visible,
select:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

button:disabled {
  opacity: 0.52;
  cursor: not-allowed;
}
</style>
