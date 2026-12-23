<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "./api";
import SpeedTestPanel from "./SpeedTestPanel.vue";
import {
  THROTTLE_PRESETS,
  calculateThroughput,
  clampThrottleMbps,
  errorText,
  formatBytes,
  formatDuration,
  formatLinkSpeed,
  formatRate,
  primaryAdapter,
  type Throughput,
} from "./lib/network";
import type {
  AdapterInfo,
  ConnectivityReport,
  ControlStateResponse,
  DnsMode,
  NetworkSettings,
  NetworkSnapshot,
  NetworkTab,
  SettingsLogEntry,
} from "./types";

interface DnsPreset {
  id: string;
  label: string;
  caption: string;
  addresses: string[];
}

interface SpeedPanelHandle {
  start(): Promise<void>;
  cancel(): Promise<void>;
}

interface SpeedPanelSummary {
  running: boolean;
  text: string;
  tone: "ok" | "err" | "muted";
}

const TABS: { id: NetworkTab; label: string }[] = [
  { id: "control", label: "控制台" },
  { id: "adapters", label: "适配器" },
  { id: "diagnostics", label: "诊断与 DNS" },
  { id: "speed", label: "测速" },
];

const DNS_PRESETS: DnsPreset[] = [
  { id: "automatic", label: "自动获取", caption: "恢复 DHCP / 系统默认 DNS", addresses: [] },
  { id: "cloudflare", label: "Cloudflare", caption: "1.1.1.1 · 1.0.0.1", addresses: ["1.1.1.1", "1.0.0.1"] },
  { id: "aliyun", label: "阿里 DNS", caption: "223.5.5.5 · 223.6.6.6", addresses: ["223.5.5.5", "223.6.6.6"] },
  { id: "google", label: "Google", caption: "8.8.8.8 · 8.8.4.4", addresses: ["8.8.8.8", "8.8.4.4"] },
  { id: "custom", label: "自定义", caption: "最多 4 个 IPv4 / IPv6 地址", addresses: [] },
];

type BusyAction = "block" | "throttle" | "reset" | "dns" | "diagnostics" | "refresh" | null;

const win = getCurrentWindow();
const tab = ref<NetworkTab>("control");
const snapshot = shallowRef<NetworkSnapshot | null>(null);
const connectivity = shallowRef<ConnectivityReport | null>(null);
const loading = ref(true);
const controlLoading = ref(false);
const actionBusy = ref<BusyAction>(null);
const error = ref("");
const notice = ref("");
const noticeTone = ref<"ok" | "warn" | "err" | "muted">("muted");
const throttleMbps = ref(10);
const selectedAdapterId = ref<number | null>(null);
const selectedDnsPreset = ref("automatic");
const customDns = ref("");
const logs = ref<SettingsLogEntry[]>([]);
const throughputs = ref<Record<number, Throughput>>({});
const speedPanel = ref<SpeedPanelHandle | null>(null);
const speedSummary = ref<SpeedPanelSummary>({
  running: false,
  text: "测速就绪 · 单连接下载",
  tone: "muted",
});
let previousSample: {
  sampledAtMs: number;
  adapters: Map<number, { receivedBytes: number; sentBytes: number }>;
} | null = null;
let pollTimer: number | undefined;
let noticeTimer: number | undefined;
let snapshotInFlight = false;
let controlRefresh: Promise<void> | null = null;
let initialization: Promise<void> | null = null;

const adapters = computed(() => snapshot.value?.adapters ?? []);
const activeAdapter = computed(() => primaryAdapter(adapters.value, snapshot.value?.defaultAdapterId ?? null));
const selectedAdapter = computed(
  () => adapters.value.find((adapter) => adapter.id === selectedAdapterId.value) ?? activeAdapter.value,
);
const activeThroughput = computed<Throughput>(
  () => throughputs.value[activeAdapter.value?.id ?? -1] ?? { receivedBytesPerSec: 0, sentBytesPerSec: 0 },
);
const blocked = computed(() => snapshot.value?.internetBlocked ?? false);
const throttled = computed(() => snapshot.value?.throttleEnabled ?? false);
const controlReady = computed(() => snapshot.value?.controlStateKnown ?? false);
const isBusy = computed(() => actionBusy.value !== null);
const networkStateLabel = computed(() => {
  if (isBusy.value) return "正在应用变更";
  if (controlLoading.value) return "正在检测系统策略";
  if (blocked.value) return "断网保护已开启";
  if (!activeAdapter.value) return "未发现活动连接";
  if (!connectivity.value) return "链路已连接 · 等待体检";
  return connectivity.value.internetOk ? "互联网可达" : "互联网不可达";
});
const networkStateClass = computed(() => {
  if (isBusy.value || controlLoading.value || !activeAdapter.value) return "muted";
  if (blocked.value) return "danger";
  if (connectivity.value && !connectivity.value.internetOk) return "danger";
  return "ok";
});
const dnsPreset = computed(() => DNS_PRESETS.find((preset) => preset.id === selectedDnsPreset.value) ?? DNS_PRESETS[0]);
const customDnsAddresses = computed(() =>
  customDns.value.split(/[\s,;]+/).map((item) => item.trim()).filter(Boolean),
);
const customDnsError = computed(() => {
  if (selectedDnsPreset.value !== "custom") return "";
  if (customDnsAddresses.value.length === 0) return "请输入至少一个 DNS 地址";
  if (customDnsAddresses.value.length > 4) return "最多输入 4 个 DNS 地址";
  const invalid = customDnsAddresses.value.find((address) => !isIpAddress(address));
  return invalid ? `地址格式无效：${invalid}` : "";
});
const dnsApplyDisabled = computed(
  () => !selectedAdapter.value || !controlReady.value || isBusy.value || customDnsError.value !== "",
);
const footerStatus = computed(() => {
  if (tab.value === "speed") return speedSummary.value.text;
  if (actionBusy.value === "block") return "正在切换断网状态…";
  if (actionBusy.value === "throttle") return "正在应用带宽策略…";
  if (actionBusy.value === "reset") return "正在恢复系统网络设置…";
  if (actionBusy.value === "dns") return "正在应用 DNS 配置…";
  if (actionBusy.value === "diagnostics") return "正在执行网络体检…";
  if (controlLoading.value) return "正在读取防火墙与 QoS 状态…";
  if (blocked.value) return "已断网 · 网络流量被 Windows 防火墙阻断";
  if (throttled.value) return `全机上行限速 ${snapshot.value?.throttleMbps ?? throttleMbps.value} Mbps`;
  if (!activeAdapter.value) return "未发现活动网络适配器";
  return `${activeAdapter.value.name} · ${api.adapterSummary(activeAdapter.value)}`;
});
const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (tab.value === "speed") return speedSummary.value.running ? "muted" : speedSummary.value.tone;
  if (actionBusy.value || controlLoading.value) return "muted";
  if (blocked.value) return "err";
  return activeAdapter.value ? "ok" : "muted";
});

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "网络工具箱",
    badge: controlReady.value ? "系统级网络控制" : "检测权限",
    tabs: TABS,
    activeTab: tab.value,
    footerItems: [
      { keys: ["Ctrl", "1-4"], label: "切换页面" },
      { keys: ["Ctrl", "Shift", "B"], label: blocked.value ? "恢复联网" : "一键断网" },
      { keys: ["Ctrl", "Shift", "L"], label: throttled.value ? "解除限速" : "一键限速" },
      { keys: ["Ctrl", "Shift", "S"], label: speedSummary.value.running ? "停止测速" : "网络测速" },
      { keys: ["Esc"], label: "关闭" },
    ],
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

function applyControlState(state: ControlStateResponse) {
  const current = snapshot.value;
  if (!current) return;
  snapshot.value = {
    ...current,
    internetBlocked: state.internetBlocked,
    throttleEnabled: state.throttleEnabled,
    throttleMbps: state.throttleMbps,
    firewallAvailable: state.firewallAvailable,
    qosAvailable: state.qosAvailable,
    controlStateKnown: state.controlStateKnown,
  };
  if (state.throttleMbps !== null) throttleMbps.value = state.throttleMbps;
}

function applySnapshot(next: NetworkSnapshot) {
  const previous = previousSample;
  const nextRates: Record<number, Throughput> = {};
  const nextAdapters = new Map<number, { receivedBytes: number; sentBytes: number }>();
  const elapsedMs = previous ? next.sampledAtMs - previous.sampledAtMs : 0;
  for (const adapter of next.adapters) {
    nextRates[adapter.id] = calculateThroughput(previous?.adapters.get(adapter.id), adapter, elapsedMs);
    nextAdapters.set(adapter.id, {
      receivedBytes: adapter.receivedBytes,
      sentBytes: adapter.sentBytes,
    });
  }
  throughputs.value = nextRates;
  previousSample = { sampledAtMs: next.sampledAtMs, adapters: nextAdapters };
  snapshot.value = next;
  const availableIds = new Set(next.adapters.map((adapter) => adapter.id));
  if (!selectedAdapterId.value || !availableIds.has(selectedAdapterId.value)) {
    selectedAdapterId.value = next.defaultAdapterId ?? next.adapters[0]?.id ?? null;
  }
}

async function loadSnapshot() {
  if (snapshotInFlight) return;
  snapshotInFlight = true;
  try {
    applySnapshot(await api.snapshot());
  } catch (reason) {
    error.value = errorText(reason);
  } finally {
    snapshotInFlight = false;
    loading.value = false;
  }
}

async function refreshControlState() {
  if (controlRefresh) return controlRefresh;
  controlLoading.value = true;
  controlRefresh = (async () => {
    try {
      applyControlState(await api.refreshControlState());
    } catch (reason) {
      error.value = errorText(reason);
    } finally {
      controlLoading.value = false;
    }
  })();
  try {
    await controlRefresh;
  } finally {
    controlRefresh = null;
  }
}

async function initialize() {
  try {
    const stored = await api.loadSettings().catch(() => null);
    applyStoredSettings(stored);
    await loadSnapshot();
    if (snapshot.value) void refreshControlState();
  } finally {
    loading.value = false;
  }
}

function applyStoredSettings(stored: NetworkSettings | null) {
  if (!stored) return;
  if (typeof stored.throttleMbps === "number") throttleMbps.value = clampThrottleMbps(stored.throttleMbps);
  if (typeof stored.selectedAdapterId === "number") selectedAdapterId.value = stored.selectedAdapterId;
  if (Array.isArray(stored.logs)) logs.value = stored.logs.slice(0, 20);
}

async function persistSettings() {
  await api.saveSettings({
    throttleMbps: throttleMbps.value,
    selectedAdapterId: selectedAdapterId.value,
    logs: logs.value.slice(0, 20),
  }).catch(() => undefined);
}

function addLog(label: string, detail: string, tone: SettingsLogEntry["tone"]) {
  logs.value = [{ at: Date.now(), label, detail, tone }, ...logs.value].slice(0, 20);
  void persistSettings();
}

function showNotice(message: string, tone: "ok" | "warn" | "err" | "muted" = "muted") {
  notice.value = message;
  noticeTone.value = tone;
  if (noticeTimer !== undefined) window.clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => {
    notice.value = "";
  }, 3600);
}

async function toggleBlock(force?: boolean) {
  if (!controlReady.value || isBusy.value) return;
  const next = force ?? !blocked.value;
  actionBusy.value = "block";
  error.value = "";
  try {
    await api.setInternetBlock(next);
    if (snapshot.value) snapshot.value = { ...snapshot.value, internetBlocked: next, controlStateKnown: true };
    addLog(next ? "一键断网" : "恢复联网", next ? "Windows 防火墙已阻断全部流量" : "已移除断网防火墙规则", next ? "warn" : "ok");
    showNotice(next ? "断网已开启，再点一次即可恢复" : "网络连接已恢复", next ? "warn" : "ok");
    await loadSnapshot();
  } catch (reason) {
    error.value = errorText(reason);
    addLog("断网操作失败", error.value, "err");
  } finally {
    actionBusy.value = null;
  }
}

async function toggleThrottle(force?: boolean) {
  if (!controlReady.value || isBusy.value) return;
  const next = force ?? !throttled.value;
  const value = clampThrottleMbps(throttleMbps.value);
  throttleMbps.value = value;
  actionBusy.value = "throttle";
  error.value = "";
  try {
    await api.setThrottle(next, value);
    if (snapshot.value) snapshot.value = { ...snapshot.value, throttleEnabled: next, throttleMbps: next ? value : null, controlStateKnown: true };
    addLog(next ? "启用上行限速" : "解除上行限速", next ? `Windows QoS 上限 ${value} Mbps` : "已移除 QoS 限速策略", next ? "warn" : "ok");
    showNotice(next ? `全机上行速度已限制为 ${value} Mbps` : "带宽限制已解除", next ? "warn" : "ok");
    void persistSettings();
    await loadSnapshot();
  } catch (reason) {
    error.value = errorText(reason);
    addLog("限速操作失败", error.value, "err");
  } finally {
    actionBusy.value = null;
  }
}

async function restoreAll() {
  if (!controlReady.value || isBusy.value) return;
  actionBusy.value = "reset";
  error.value = "";
  try {
    await api.resetNetworkControls();
    if (snapshot.value) snapshot.value = { ...snapshot.value, internetBlocked: false, throttleEnabled: false, throttleMbps: null, controlStateKnown: true };
    addLog("恢复全部网络设置", "断网规则与 QoS 限速策略均已移除", "ok");
    showNotice("网络设置已全部恢复", "ok");
    await loadSnapshot();
  } catch (reason) {
    error.value = errorText(reason);
    addLog("恢复网络设置失败", error.value, "err");
  } finally {
    actionBusy.value = null;
  }
}

async function applyDns() {
  if (dnsApplyDisabled.value || !selectedAdapter.value) return;
  const preset = dnsPreset.value;
  const mode: DnsMode = preset.id === "automatic" ? "automatic" : "static";
  const addresses = preset.id === "custom" ? customDnsAddresses.value : preset.addresses;
  actionBusy.value = "dns";
  error.value = "";
  try {
    await api.setDns(selectedAdapter.value.id, mode, addresses);
    addLog("应用 DNS 配置", mode === "automatic" ? `${selectedAdapter.value.name} · 自动获取` : `${selectedAdapter.value.name} · ${addresses.join(" / ")}`, "ok");
    showNotice("DNS 配置已应用", "ok");
    await loadSnapshot();
  } catch (reason) {
    error.value = errorText(reason);
    addLog("DNS 配置失败", error.value, "err");
  } finally {
    actionBusy.value = null;
  }
}

async function runDiagnostics() {
  if (isBusy.value) return;
  actionBusy.value = "diagnostics";
  error.value = "";
  try {
    connectivity.value = await api.testConnectivity();
    addLog("网络体检完成", connectivity.value.internetOk ? `互联网可达 · DNS ${connectivity.value.dnsOk ? "正常" : "异常"}` : "互联网不可达", connectivity.value.internetOk ? "ok" : "warn");
  } catch (reason) {
    error.value = errorText(reason);
    addLog("网络体检失败", error.value, "err");
  } finally {
    actionBusy.value = null;
  }
}

async function refreshAll() {
  if (isBusy.value) return;
  actionBusy.value = "refresh";
  error.value = "";
  try {
    await loadSnapshot();
    await refreshControlState();
    showNotice("网络状态已刷新", "ok");
  } finally {
    actionBusy.value = null;
  }
}

function selectTab(next: NetworkTab) {
  tab.value = next;
}

function selectPreset(value: number) {
  throttleMbps.value = value;
  void persistSettings();
}

function normalizeThrottle() {
  throttleMbps.value = clampThrottleMbps(throttleMbps.value);
  void persistSettings();
}

function selectAdapter(adapter: AdapterInfo) {
  selectedAdapterId.value = adapter.id;
  void persistSettings();
}

function onDnsAdapterChange(event: Event) {
  const value = Number((event.target as HTMLSelectElement).value);
  if (Number.isInteger(value) && value > 0) {
    selectedAdapterId.value = value;
    void persistSettings();
  }
}

function closeWindow() {
  if (isBusy.value) {
    showNotice("网络设置正在应用，完成后再关闭窗口", "warn");
    return;
  }
  if (window.KitovaChrome) window.KitovaChrome.requestClose();
  else win.close().catch(() => undefined);
}

async function handleFeature(featureId: string) {
  await initialization;
  if (!snapshot.value) await loadSnapshot();
  const needsNetworkControl = featureId !== "network-diagnostics" && featureId !== "network-speed-test";
  if (!controlReady.value && needsNetworkControl) await refreshControlState();
  if (!controlReady.value && needsNetworkControl) {
    showNotice("无法读取系统网络控制能力，请先完成管理员状态检测", "err");
    return;
  }
  if (featureId === "block-network") {
    tab.value = "control";
    if (controlReady.value && !blocked.value) await toggleBlock(true);
  } else if (featureId === "throttle-network") {
    tab.value = "control";
    if (controlReady.value && !throttled.value) await toggleThrottle(true);
  } else if (featureId === "network-diagnostics") {
    tab.value = "diagnostics";
    if (!isBusy.value) await runDiagnostics();
  } else if (featureId === "network-speed-test") {
    await openSpeedTest(true);
  }
}

async function openSpeedTest(autoStart: boolean) {
  tab.value = "speed";
  await nextTick();
  if (autoStart && !speedSummary.value.running) await speedPanel.value?.start();
}

async function toggleSpeedTest() {
  tab.value = "speed";
  await nextTick();
  if (speedSummary.value.running) await speedPanel.value?.cancel();
  else await speedPanel.value?.start();
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && ["1", "2", "3", "4"].includes(event.key)) {
    event.preventDefault();
    const next = TABS[Number(event.key) - 1];
    if (next) selectTab(next.id);
  } else if (command && event.shiftKey && event.key.toLocaleLowerCase() === "b") {
    event.preventDefault();
    void toggleBlock();
  } else if (command && event.shiftKey && event.key.toLocaleLowerCase() === "l") {
    event.preventDefault();
    void toggleThrottle();
  } else if (command && event.shiftKey && event.key.toLocaleLowerCase() === "s") {
    event.preventDefault();
    void toggleSpeedTest();
  } else if (command && !event.shiftKey && event.key.toLocaleLowerCase() === "r") {
    event.preventDefault();
    void refreshAll();
  } else if (event.key === "Escape") {
    closeWindow();
  }
}

function isIpAddress(value: string): boolean {
  if (/^(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}$/.test(value)) return true;
  return value.includes(":") && /^[0-9a-f:]+$/i.test(value);
}

function statusLabel(adapter: AdapterInfo): string {
  if (adapter.isDefault) return "当前主连接";
  if (adapter.ipv4.length > 0) return "已连接";
  return "虚拟 / 无地址";
}

function formatTime(timestamp: number): string {
  return new Date(timestamp).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

watch(
  [tab, snapshot, connectivity, actionBusy, notice, throttleMbps, controlLoading, speedSummary],
  syncChrome,
  { deep: true, flush: "post" },
);

onMounted(() => {
  initialization = initialize();
  window.addEventListener("keydown", onKeydown);
  window.KitovaChrome?.onTab((id) => {
    if (TABS.some((item) => item.id === id)) selectTab(id as NetworkTab);
  });
  window.KitovaAction?.onRun(handleFeature);
  window.KitovaFeature?.onOpen((featureId) => {
    if (featureId === "workspace") tab.value = "control";
  });
  pollTimer = window.setInterval(() => {
    if (!document.hidden && !snapshotInFlight) void loadSnapshot();
  }, 3000);
  syncChrome();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  if (pollTimer !== undefined) window.clearInterval(pollTimer);
  if (noticeTimer !== undefined) window.clearTimeout(noticeTimer);
});
</script>

<template>
  <div class="network-toolbox" :aria-busy="isBusy || controlLoading">
    <div v-if="error" class="error-banner" role="alert">
      <svg viewBox="0 0 20 20" aria-hidden="true">
        <path d="M10 2.8 17.2 16H2.8L10 2.8Z" />
        <path d="M10 7v4.3M10 14.1v.1" />
      </svg>
      <span>{{ error }}</span>
      <button type="button" @click="refreshAll">重新检测</button>
      <button type="button" class="close" aria-label="关闭错误提示" @click="error = ''">×</button>
    </div>

    <main v-if="loading && !snapshot" class="loading-panel" aria-live="polite">
      <div class="loading-orb" />
      <div>
        <strong>正在读取网络状态</strong>
        <p>枚举活动适配器、流量计数与默认路由…</p>
      </div>
    </main>

    <main v-else class="tab-panel">
      <section v-if="tab === 'control'" class="control-page" aria-label="网络控制台">
        <div class="control-grid">
          <article class="hero-card">
            <header class="hero-head">
              <div>
                <span class="eyebrow">CURRENT CONNECTION</span>
                <h1>当前网络</h1>
              </div>
              <button type="button" class="refresh-button" :disabled="isBusy" @click="refreshAll">
                <svg viewBox="0 0 20 20" aria-hidden="true">
                  <path d="M15.7 7.1A6.3 6.3 0 1 0 16.2 12" />
                  <path d="M15.7 3.8v3.7h-3.8" />
                </svg>
                <span>{{ actionBusy === "refresh" ? "刷新中" : "刷新" }}</span>
              </button>
            </header>

            <div v-if="activeAdapter" class="hero-body">
              <div class="signal-visual" :class="networkStateClass" aria-hidden="true">
                <span class="ring ring-a" />
                <span class="ring ring-b" />
                <span class="orb">
                  <svg viewBox="0 0 36 36">
                    <path v-if="blocked" d="M8 8 28 28M28 8 8 28" />
                    <template v-else>
                      <path d="M8.5 14.2a13 13 0 0 1 19 0M12 18.1a8.2 8.2 0 0 1 12 0M15.5 22a3.5 3.5 0 0 1 5 0" />
                      <circle cx="18" cy="25.6" r="1.1" />
                    </template>
                  </svg>
                </span>
              </div>

              <div class="hero-copy">
                <div class="connection-title">
                  <h2>{{ activeAdapter.name }}</h2>
                  <span class="state-pill" :class="networkStateClass">
                    <i aria-hidden="true" />
                    {{ networkStateLabel }}
                  </span>
                </div>
                <p>{{ activeAdapter.description }}</p>
                <div class="address-line">
                  <span>{{ api.adapterSummary(activeAdapter) }}</span>
                  <span v-if="activeAdapter.gateways[0]">网关 {{ activeAdapter.gateways[0] }}</span>
                  <span v-if="activeAdapter.dns[0]">DNS {{ activeAdapter.dns[0] }}</span>
                </div>
              </div>
            </div>

            <div v-else class="hero-empty">
              <strong>没有活动网络适配器</strong>
              <p>请连接 Wi-Fi、以太网或 VPN 后刷新。</p>
            </div>

            <div class="hero-metrics">
              <div class="metric">
                <span class="metric-icon download" aria-hidden="true">
                  <svg viewBox="0 0 18 18"><path d="M9 2.5v9M5.5 8 9 11.5 12.5 8M3 15h12" /></svg>
                </span>
                <div>
                  <span>实时下载</span>
                  <strong>{{ formatRate(activeThroughput.receivedBytesPerSec) }}</strong>
                </div>
              </div>
              <div class="metric">
                <span class="metric-icon upload" aria-hidden="true">
                  <svg viewBox="0 0 18 18"><path d="M9 15V6M5.5 9.5 9 6l3.5 3.5M3 3h12" /></svg>
                </span>
                <div>
                  <span>实时上传</span>
                  <strong>{{ formatRate(activeThroughput.sentBytesPerSec) }}</strong>
                </div>
              </div>
              <div class="metric">
                <span class="metric-icon link" aria-hidden="true">
                  <svg viewBox="0 0 18 18"><path d="M6.2 11.8 11.8 6.2M7.2 4.8l1.2-1.2a3.2 3.2 0 0 1 4.5 4.5l-1.2 1.2M10.8 13.2l-1.2 1.2a3.2 3.2 0 0 1-4.5-4.5l1.2-1.2" /></svg>
                </span>
                <div>
                  <span>链路速率</span>
                  <strong>{{ formatLinkSpeed(activeAdapter?.linkSpeedMbps ?? null) }}</strong>
                </div>
              </div>
            </div>

            <footer class="hero-foot">
              <span><i class="live-dot" :class="networkStateClass" aria-hidden="true" />3 秒实时采样</span>
              <span v-if="connectivity">最近体检 {{ formatTime(connectivity.checkedAtMs) }}</span>
              <span v-else>尚未执行网络体检</span>
            </footer>
          </article>

          <aside class="guard-card">
            <header class="card-head">
              <div>
                <span class="eyebrow">QUICK GUARD</span>
                <h2>网络护栏</h2>
              </div>
              <span v-if="controlLoading" class="mini-busy"><i aria-hidden="true" />检测中</span>
              <span v-else-if="controlReady" class="mini-ready">系统能力就绪</span>
            </header>

            <section class="guard-action block-action" :class="{ active: blocked }">
              <div class="guard-title">
                <span class="guard-icon" aria-hidden="true">
                  <svg viewBox="0 0 22 22"><path d="M11 2.7v8.1M6.3 5.4a7.4 7.4 0 1 0 9.4 0" /></svg>
                </span>
                <div>
                  <strong>一键断网</strong>
                  <p>Windows 防火墙阻断全部 IPv4 / IPv6 流量</p>
                </div>
              </div>
              <button
                type="button"
                class="primary-toggle"
                :class="{ danger: !blocked, restore: blocked }"
                :disabled="!controlReady || isBusy"
                :aria-pressed="blocked"
                @click="toggleBlock()"
              >
                <span>{{ actionBusy === "block" ? "正在应用…" : blocked ? "恢复联网" : "立即断网" }}</span>
                <kbd>Ctrl Shift B</kbd>
              </button>
            </section>

            <section class="guard-action limit-action" :class="{ active: throttled }">
              <div class="guard-title">
                <span class="guard-icon" aria-hidden="true">
                  <svg viewBox="0 0 22 22"><path d="M3.2 14.8a8 8 0 0 1 15.6 0M11 12.4l3.5-4.3" /><circle cx="11" cy="13.3" r="1.4" /></svg>
                </span>
                <div>
                  <strong>全机上行限速</strong>
                  <p>{{ throttled ? `当前上限 ${snapshot?.throttleMbps ?? throttleMbps} Mbps` : "通过 Windows QoS 限制本机发送流量" }}</p>
                </div>
                <span v-if="throttled" class="active-badge">限速中</span>
              </div>

              <div class="limit-picker" role="group" aria-label="限速档位">
                <button
                  v-for="preset in THROTTLE_PRESETS"
                  :key="preset"
                  type="button"
                  :class="{ selected: throttleMbps === preset }"
                  :disabled="isBusy"
                  @click="selectPreset(preset)"
                >
                  {{ preset }}<small>Mbps</small>
                </button>
                <label class="custom-limit">
                  <span>自定义</span>
                  <input v-model.number="throttleMbps" type="number" min="0.1" max="10000" step="0.1" :disabled="isBusy" @change="normalizeThrottle" />
                </label>
              </div>

              <button
                type="button"
                class="limit-toggle"
                :class="{ active: throttled }"
                :disabled="!controlReady || isBusy || !snapshot?.qosAvailable"
                :aria-pressed="throttled"
                @click="toggleThrottle()"
              >
                <span>{{ actionBusy === "throttle" ? "正在应用…" : throttled ? "解除限速" : "立即限速" }}</span>
                <kbd>Ctrl Shift L</kbd>
              </button>
              <p v-if="!snapshot?.qosAvailable && controlReady" class="capability-warning">当前系统未安装 NetQos PowerShell 模块。</p>
            </section>

            <footer class="guard-foot">
              <div>
                <span>系统策略需要管理员授权</span>
                <p>首次执行会弹出 UAC；断网规则会保留，QoS 重启后自动清除；限速只约束上行发送流量。</p>
              </div>
              <button type="button" class="restore-button" :disabled="!controlReady || isBusy || (!blocked && !throttled)" @click="restoreAll">
                {{ actionBusy === "reset" ? "恢复中…" : "全部恢复" }}
              </button>
            </footer>
          </aside>
        </div>

        <div class="bottom-grid">
          <article class="quick-diagnostics">
            <div class="mini-card-head">
              <div>
                <span class="eyebrow">CONNECTIVITY</span>
                <h2>连接体检</h2>
              </div>
              <button type="button" class="text-action" :disabled="isBusy" @click="runDiagnostics">
                {{ actionBusy === "diagnostics" ? "检测中…" : "开始体检" }}
              </button>
            </div>
            <div v-if="connectivity" class="diagnostic-strip">
              <div>
                <span class="check-mark" :class="{ pass: connectivity.gatewayOk }" aria-hidden="true" />
                <strong>网关</strong>
                <small>{{ connectivity.gatewayOk ? "可达" : "不可达" }}</small>
              </div>
              <div>
                <span class="check-mark" :class="{ pass: connectivity.internetOk }" aria-hidden="true" />
                <strong>互联网</strong>
                <small>{{ connectivity.internetOk ? "可达" : "不可达" }}</small>
              </div>
              <div>
                <span class="check-mark" :class="{ pass: connectivity.dnsOk }" aria-hidden="true" />
                <strong>DNS</strong>
                <small>{{ connectivity.dnsOk ? "解析正常" : "解析失败" }}</small>
              </div>
              <div>
                <span class="latency-glyph" aria-hidden="true">↯</span>
                <strong>延迟</strong>
                <small>{{ formatDuration(connectivity.latencyMs) }}</small>
              </div>
            </div>
            <div v-else class="diagnostic-empty">
              <span>检查默认网关、互联网 TCP 连接与公共 DNS 解析。</span>
              <button type="button" @click="runDiagnostics">运行体检</button>
            </div>
          </article>

          <article class="recent-log">
            <div class="mini-card-head">
              <div>
                <span class="eyebrow">LOCAL ACTIVITY</span>
                <h2>最近操作</h2>
              </div>
              <span>{{ logs.length }} 条</span>
            </div>
            <ol v-if="logs.length">
              <li v-for="entry in logs.slice(0, 4)" :key="`${entry.at}-${entry.label}`">
                <i :class="entry.tone" aria-hidden="true" />
                <div>
                  <strong>{{ entry.label }}</strong>
                  <span>{{ entry.detail }}</span>
                </div>
                <time>{{ formatTime(entry.at) }}</time>
              </li>
            </ol>
            <p v-else class="log-empty">尚无网络策略变更。断网和限速记录只保存在本机插件存储中。</p>
          </article>
        </div>
      </section>

      <section v-else-if="tab === 'adapters'" class="adapters-page" aria-label="网络适配器">
        <aside class="adapter-list">
          <header>
            <span class="eyebrow">ACTIVE ADAPTERS</span>
            <h1>活动适配器</h1>
            <p>{{ adapters.length }} 个网络接口正在工作</p>
          </header>
          <div class="adapter-items">
            <button
              v-for="adapter in adapters"
              :key="adapter.id"
              type="button"
              :class="{ active: selectedAdapter?.id === adapter.id }"
              @click="selectAdapter(adapter)"
            >
              <span class="adapter-glyph" aria-hidden="true">
                <svg viewBox="0 0 22 22"><rect x="3" y="7" width="16" height="10" rx="2" /><path d="M7 5v2M11 5v2M15 5v2M7 14h.1M11 14h.1M15 14h.1" /></svg>
              </span>
              <span class="adapter-copy">
                <strong>{{ adapter.name }}</strong>
                <small>{{ statusLabel(adapter) }} · {{ api.adapterSummary(adapter) }}</small>
              </span>
              <span v-if="adapter.isDefault" class="default-mark">主连接</span>
            </button>
          </div>
        </aside>

        <article v-if="selectedAdapter" class="adapter-detail">
          <header class="detail-head">
            <div class="detail-identity">
              <span class="detail-icon" aria-hidden="true">
                <svg viewBox="0 0 30 30"><rect x="4" y="9" width="22" height="14" rx="3" /><path d="M9 6v3M15 6v3M21 6v3M9 19h.1M15 19h.1M21 19h.1" /></svg>
              </span>
              <div>
                <span class="eyebrow">ADAPTER #{{ selectedAdapter.id }}</span>
                <h1>{{ selectedAdapter.name }}</h1>
                <p>{{ selectedAdapter.description }}</p>
              </div>
            </div>
            <span class="state-pill ok"><i aria-hidden="true" />{{ selectedAdapter.status }}</span>
          </header>

          <div class="adapter-rate-grid">
            <div>
              <span>实时下载</span>
              <strong>{{ formatRate(throughputs[selectedAdapter.id]?.receivedBytesPerSec ?? 0) }}</strong>
            </div>
            <div>
              <span>实时上传</span>
              <strong>{{ formatRate(throughputs[selectedAdapter.id]?.sentBytesPerSec ?? 0) }}</strong>
            </div>
            <div>
              <span>链路速率</span>
              <strong>{{ formatLinkSpeed(selectedAdapter.linkSpeedMbps) }}</strong>
            </div>
            <div>
              <span>介质类型</span>
              <strong>{{ selectedAdapter.mediaType }}</strong>
            </div>
          </div>

          <div class="detail-sections">
            <section>
              <h2>IPv4 地址</h2>
              <div v-if="selectedAdapter.ipv4.length" class="value-list">
                <code v-for="address in selectedAdapter.ipv4" :key="address">{{ address }}</code>
              </div>
              <p v-else class="empty-value">未分配 IPv4 地址</p>
            </section>
            <section>
              <h2>IPv6 地址</h2>
              <div v-if="selectedAdapter.ipv6.length" class="value-list">
                <code v-for="address in selectedAdapter.ipv6.slice(0, 4)" :key="address">{{ address }}</code>
              </div>
              <p v-else class="empty-value">未分配 IPv6 地址</p>
            </section>
            <section>
              <h2>默认网关</h2>
              <div v-if="selectedAdapter.gateways.length" class="value-list">
                <code v-for="address in selectedAdapter.gateways" :key="address">{{ address }}</code>
              </div>
              <p v-else class="empty-value">无默认网关</p>
            </section>
            <section>
              <h2>DNS 服务器</h2>
              <div v-if="selectedAdapter.dns.length" class="value-list">
                <code v-for="address in selectedAdapter.dns" :key="address">{{ address }}</code>
              </div>
              <p v-else class="empty-value">使用系统自动配置</p>
            </section>
          </div>

          <footer class="detail-foot">
            <span>累计接收 {{ formatBytes(selectedAdapter.receivedBytes) }} · 本次系统启动后累计</span>
            <button type="button" :disabled="isBusy" @click="refreshAll">重新采样</button>
          </footer>
        </article>

        <div v-else class="empty-adapter">
          <strong>没有可展示的适配器</strong>
          <p>连接网络后点击刷新，或检查 Windows 网络适配器是否被禁用。</p>
          <button type="button" @click="refreshAll">刷新适配器</button>
        </div>
      </section>

      <section v-else-if="tab === 'diagnostics'" class="diagnostics-page" aria-label="网络诊断与 DNS">
        <article class="diagnostic-report">
          <header class="diagnostic-head">
            <div>
              <span class="eyebrow">NETWORK CHECKUP</span>
              <h1>网络体检</h1>
              <p>从网关、互联网连接与 DNS 解析三层定位问题。</p>
            </div>
            <button type="button" class="run-button" :disabled="isBusy" @click="runDiagnostics">
              <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M7.2 3.2v6.1M12.8 3.2v6.1M5.2 9.3h9.6v1.5a4.8 4.8 0 0 1-9.6 0V9.3ZM10 15.6v2" /></svg>
              {{ actionBusy === "diagnostics" ? "体检中…" : connectivity ? "重新体检" : "开始体检" }}
            </button>
          </header>

          <div v-if="connectivity" class="report-body">
            <div class="report-summary" :class="{ pass: connectivity.internetOk && connectivity.dnsOk && connectivity.gatewayOk }">
              <span class="summary-icon" aria-hidden="true">
                <svg v-if="connectivity.internetOk && connectivity.dnsOk && connectivity.gatewayOk" viewBox="0 0 30 30"><path d="m7.5 15.2 5 5 10-11" /></svg>
                <svg v-else viewBox="0 0 30 30"><path d="M15 4.5 26 25H4L15 4.5Z" /><path d="M15 11v6M15 21v.2" /></svg>
              </span>
              <div>
                <strong>{{ connectivity.internetOk && connectivity.dnsOk && connectivity.gatewayOk ? "网络链路完整" : "发现连接问题" }}</strong>
                <p>默认网关{{ connectivity.gatewayOk ? "可达" : "不可达" }} · 互联网{{ connectivity.internetOk ? "可达" : "不可达" }} · DNS {{ connectivity.dnsOk ? "正常" : "异常" }} · 最低延迟 {{ formatDuration(connectivity.latencyMs) }}</p>
              </div>
              <time>{{ formatTime(connectivity.checkedAtMs) }}</time>
            </div>

            <div class="target-table">
              <header><span>检测项</span><span>目标</span><span>结果</span><span>耗时</span></header>
              <div v-for="target in connectivity.targets" :key="target.name" class="target-row">
                <span class="target-name"><i :class="{ pass: target.ok }" aria-hidden="true" />{{ target.name }}</span>
                <code>{{ target.host }}</code>
                <span :class="target.ok ? 'result-pass' : 'result-fail'">{{ target.ok ? "通过" : "失败" }}</span>
                <span>{{ formatDuration(target.latencyMs) }}</span>
              </div>
            </div>
          </div>

          <div v-else class="report-empty">
            <span class="report-empty-icon" aria-hidden="true">
              <svg viewBox="0 0 40 40"><path d="M7 17a20 20 0 0 1 26 0M12 23a13 13 0 0 1 16 0M17 29a5 5 0 0 1 6 0" /><circle cx="20" cy="33" r="1.4" /></svg>
            </span>
            <strong>还没有体检记录</strong>
            <p>体检只发起短时 TCP 与 DNS 探测，不会下载测速文件。</p>
            <button type="button" @click="runDiagnostics">开始网络体检</button>
          </div>

          <footer class="diagnostic-note">
            <strong>断网状态下体检会失败</strong>
            <span>这是预期结果。先恢复联网，再重新执行检测。</span>
          </footer>
        </article>

        <aside class="dns-card">
          <header class="dns-head">
            <div>
              <span class="eyebrow">DNS ASSIST</span>
              <h2>DNS 助手</h2>
              <p>按适配器切换公共 DNS，或恢复自动获取。</p>
            </div>
            <span class="admin-chip">需要 UAC</span>
          </header>

          <label class="adapter-select">
            <span>目标适配器</span>
            <select :value="selectedAdapter?.id ?? ''" :disabled="isBusy" @change="onDnsAdapterChange">
              <option v-for="adapter in adapters" :key="adapter.id" :value="adapter.id">
                {{ adapter.name }} · {{ api.adapterSummary(adapter) }}
              </option>
            </select>
          </label>

          <div class="current-dns">
            <span>当前 DNS</span>
            <div>
              <code v-for="address in selectedAdapter?.dns ?? []" :key="address">{{ address }}</code>
              <small v-if="!selectedAdapter?.dns.length">自动获取</small>
            </div>
          </div>

          <div class="dns-presets" role="radiogroup" aria-label="DNS 预设">
            <button
              v-for="preset in DNS_PRESETS"
              :key="preset.id"
              type="button"
              role="radio"
              :aria-checked="selectedDnsPreset === preset.id"
              :class="{ active: selectedDnsPreset === preset.id }"
              :disabled="isBusy"
              @click="selectedDnsPreset = preset.id"
            >
              <span class="radio-dot" aria-hidden="true" />
              <span><strong>{{ preset.label }}</strong><small>{{ preset.caption }}</small></span>
            </button>
          </div>

          <label v-if="selectedDnsPreset === 'custom'" class="custom-dns-field">
            <span>DNS 地址</span>
            <input v-model="customDns" type="text" class="input" placeholder="例如 1.1.1.1, 1.0.0.1" spellcheck="false" />
            <small :class="{ invalid: customDnsError }">{{ customDnsError || "用逗号、空格或分号分隔" }}</small>
          </label>

          <button type="button" class="dns-apply" :disabled="dnsApplyDisabled" @click="applyDns">
            {{ actionBusy === "dns" ? "正在应用…" : selectedDnsPreset === "automatic" ? "恢复自动 DNS" : "应用 DNS" }}
          </button>

          <div class="dns-warning">
            <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 2.8 17.2 16H2.8L10 2.8Z" /><path d="M10 7v4.3M10 14.1v.1" /></svg>
            <p>错误或不可达的 DNS 会导致网页无法打开。应用后如无法访问网络，请立即切回“自动获取”。</p>
          </div>
        </aside>
      </section>

      <SpeedTestPanel v-else ref="speedPanel" @state="speedSummary = $event" />
    </main>

    <Transition name="toast">
      <div v-if="notice" class="toast" :class="noticeTone" role="status">{{ notice }}</div>
    </Transition>
  </div>
</template>

<style>
html,
body {
  background: transparent;
}

html[data-skin="acrylic"] .network-toolbox {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .network-toolbox {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="custom"] .network-toolbox {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.network-toolbox {
  position: relative;
  height: 100%;
  min-height: 0;
  padding: var(--kt-space-4);
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  overflow: hidden;
  background:
    radial-gradient(circle at 95% 0%, color-mix(in srgb, var(--kt-accent-soft) 45%, transparent), transparent 30%),
    var(--kt-bg);
}

.eyebrow {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  letter-spacing: 0.08em;
}

.error-banner {
  flex: 0 0 auto;
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 7px 10px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.error-banner svg,
.dns-warning svg {
  width: 18px;
  height: 18px;
  flex: 0 0 18px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.error-banner span {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.error-banner button {
  border: 0;
  background: transparent;
  color: currentColor;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.error-banner .close {
  width: 26px;
  height: 26px;
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xl);
}

.error-banner button:hover {
  background: color-mix(in srgb, var(--kt-danger) 10%, transparent);
}

.loading-panel {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-4);
  color: var(--kt-text-dim);
}

.loading-panel strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
}

.loading-panel p {
  margin-top: 3px;
  font-size: var(--kt-fs-sm);
}

.loading-orb {
  width: 38px;
  height: 38px;
  border: 2px solid var(--kt-border);
  border-top-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

.tab-panel {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-right: 2px;
}

.control-page,
.adapters-page,
.diagnostics-page {
  min-height: 100%;
}

.control-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.35fr) minmax(330px, 0.78fr);
  gap: var(--kt-space-3);
  align-items: stretch;
}

.hero-card,
.guard-card,
.quick-diagnostics,
.recent-log,
.adapter-list,
.adapter-detail,
.diagnostic-report,
.dns-card,
.empty-adapter {
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-card);
}

.hero-card {
  position: relative;
  min-height: 330px;
  display: flex;
  flex-direction: column;
  padding: var(--kt-space-5);
  overflow: hidden;
  background:
    linear-gradient(142deg, color-mix(in srgb, var(--kt-surface) 92%, var(--kt-accent-soft)), var(--kt-surface) 72%),
    var(--kt-surface);
}

.hero-card::after {
  content: "";
  position: absolute;
  inset: 0;
  pointer-events: none;
  opacity: 0.25;
  background-image:
    linear-gradient(var(--kt-border) 1px, transparent 1px),
    linear-gradient(90deg, var(--kt-border) 1px, transparent 1px);
  background-size: 32px 32px;
  mask-image: linear-gradient(to bottom left, #000, transparent 50%);
}

.hero-head,
.hero-body,
.hero-metrics,
.hero-foot,
.hero-empty {
  position: relative;
  z-index: 1;
}

.hero-head,
.card-head,
.mini-card-head,
.detail-head,
.diagnostic-head,
.dns-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-3);
}

.hero-head h1,
.guard-card h2,
.quick-diagnostics h2,
.recent-log h2,
.adapter-list h1,
.adapter-detail h1,
.diagnostic-report h1,
.dns-card h2 {
  margin: 2px 0 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 650;
  line-height: 1.25;
}

.refresh-button,
.run-button,
.text-action,
.detail-foot button,
.diagnostic-empty button,
.report-empty button,
.empty-adapter button {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 9px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  background: var(--kt-surface);
  color: var(--kt-text-dim);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.refresh-button:hover,
.run-button:hover,
.text-action:hover,
.detail-foot button:hover,
.diagnostic-empty button:hover,
.report-empty button:hover,
.empty-adapter button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
  border-color: var(--kt-border-strong);
}

.refresh-button svg,
.run-button svg {
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.hero-body {
  min-height: 156px;
  flex: 1;
  display: flex;
  align-items: center;
  gap: var(--kt-space-4);
  padding: var(--kt-space-3) 0 var(--kt-space-2);
}

.signal-visual {
  position: relative;
  width: 124px;
  height: 124px;
  flex: 0 0 124px;
  display: grid;
  place-items: center;
}

.signal-visual .ring {
  position: absolute;
  border: 1px solid color-mix(in srgb, currentColor 20%, var(--kt-border));
  border-radius: 50%;
}

.signal-visual .ring-a {
  inset: 0;
  animation: breathe 3s ease-in-out infinite;
}

.signal-visual .ring-b {
  inset: 13px;
  border-style: dashed;
  opacity: 0.7;
}

.signal-visual .orb {
  width: 78px;
  height: 78px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 50%;
  box-shadow: 0 8px 24px color-mix(in srgb, var(--kt-text) 10%, transparent);
}

.signal-visual .orb svg {
  width: 36px;
  height: 36px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.signal-visual.ok { color: var(--kt-success); }
.signal-visual.danger { color: var(--kt-danger); }
.signal-visual.muted { color: var(--kt-text-muted); }

.hero-copy { min-width: 0; }

.connection-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--kt-space-2);
}

.connection-title h2 {
  margin: 0;
  font-size: clamp(1.45rem, 2.1vw, 2rem);
  font-weight: 680;
  letter-spacing: -0.02em;
}

.hero-copy > p {
  margin: 4px 0 11px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.address-line {
  display: flex;
  flex-wrap: wrap;
  gap: 5px 10px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.address-line span {
  padding: 2px 6px;
  background: color-mix(in srgb, var(--kt-surface-2) 82%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
}

.state-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  font-weight: 550;
  white-space: nowrap;
}

.state-pill i,
.live-dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: currentColor;
}

.state-pill.ok,
.live-dot.ok {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: color-mix(in srgb, var(--kt-success) 30%, var(--kt-border));
}

.live-dot.ok { background: var(--kt-success); }
.state-pill.danger,
.live-dot.danger { color: var(--kt-danger); background: var(--kt-danger-soft); border-color: color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border)); }
.live-dot.danger { background: var(--kt-danger); }
.state-pill.muted,
.live-dot.muted { color: var(--kt-text-muted); background: var(--kt-running-soft); }
.live-dot.muted { background: var(--kt-text-muted); }

.hero-metrics {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  border-top: 1px solid var(--kt-border);
  border-bottom: 1px solid var(--kt-border);
}

.metric {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 11px 12px;
  border-right: 1px solid var(--kt-border);
}

.metric:last-child { border-right: 0; }

.metric-icon {
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-sm);
}

.metric-icon svg {
  width: 17px;
  height: 17px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.metric > div {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.metric span:not(.metric-icon) {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.metric strong {
  overflow: hidden;
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-lg);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hero-foot {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-3);
  padding-top: 9px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.hero-foot span { display: inline-flex; align-items: center; gap: 5px; }

.hero-empty {
  min-height: 208px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 5px;
  color: var(--kt-text-muted);
}

.hero-empty strong { color: var(--kt-text); }

.guard-card {
  min-height: 330px;
  padding: var(--kt-space-4);
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
}

.card-head h2 { font-size: var(--kt-fs-lg); }

.mini-busy,
.mini-ready,
.admin-chip,
.active-badge,
.default-mark {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.mini-busy i {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--kt-running);
  animation: pulse 1s ease-in-out infinite;
}

.mini-ready {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: color-mix(in srgb, var(--kt-success) 28%, var(--kt-border));
}

.guard-action {
  padding: 11px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.guard-action.active.block-action { background: color-mix(in srgb, var(--kt-danger-soft) 65%, var(--kt-surface)); border-color: color-mix(in srgb, var(--kt-danger) 32%, var(--kt-border)); }
.guard-action.active.limit-action { background: color-mix(in srgb, var(--kt-accent-soft) 68%, var(--kt-surface)); border-color: color-mix(in srgb, var(--kt-accent) 32%, var(--kt-border)); }

.guard-title {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  margin-bottom: 9px;
}

.guard-icon {
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.guard-icon svg {
  width: 19px;
  height: 19px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.guard-title > div { min-width: 0; flex: 1; }
.guard-title strong { font-size: var(--kt-fs-sm); }
.guard-title p { margin-top: 1px; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); line-height: 1.4; }
.active-badge { color: var(--kt-accent); background: var(--kt-accent-soft); border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border)); }

.primary-toggle,
.limit-toggle {
  width: 100%;
  min-height: 34px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  padding: 6px 10px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.primary-toggle.danger { color: var(--kt-danger); background: var(--kt-surface); border-color: color-mix(in srgb, var(--kt-danger) 42%, var(--kt-border)); }
.primary-toggle.danger:hover:not(:disabled) { background: var(--kt-danger-soft); }
.primary-toggle.restore,
.limit-toggle.active { color: var(--kt-text); background: var(--kt-surface); border-color: var(--kt-border-strong); }
.primary-toggle.restore:hover:not(:disabled),
.limit-toggle.active:hover:not(:disabled) { background: var(--kt-surface-hover); }
.primary-toggle:disabled,
.limit-toggle:disabled,
.dns-apply:disabled,
.restore-button:disabled { opacity: 0.46; cursor: default; }
.primary-toggle kbd,
.limit-toggle kbd { color: inherit; font-family: var(--kt-font-mono); font-size: var(--kt-fs-xs); font-weight: 500; opacity: 0.62; }

.limit-picker {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 5px;
  margin-bottom: 7px;
}

.limit-picker > button {
  min-height: 30px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.limit-picker > button small { margin-left: 2px; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.limit-picker > button:hover:not(:disabled) { background: var(--kt-surface-hover); }
.limit-picker > button.selected { color: var(--kt-accent); background: var(--kt-accent-soft); border-color: var(--kt-accent); }

.custom-limit {
  grid-column: 1 / -1;
  min-height: 30px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-xs);
}

.custom-limit > span {
  flex: 0 0 auto;
  white-space: nowrap;
}

.custom-limit input {
  width: auto;
  min-width: 0;
  flex: 1;
  padding: 0;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font-family: var(--kt-font-mono);
  text-align: right;
}

.capability-warning { margin-top: 5px; color: var(--kt-warning); font-size: var(--kt-fs-xs); }

.guard-foot {
  margin-top: auto;
  display: flex;
  align-items: flex-end;
  gap: var(--kt-space-3);
  padding-top: 2px;
}

.guard-foot > div { min-width: 0; flex: 1; }
.guard-foot span { color: var(--kt-text-dim); font-size: var(--kt-fs-xs); font-weight: 600; }
.guard-foot p { margin-top: 2px; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); line-height: 1.4; }

.restore-button {
  min-height: 30px;
  padding: 4px 10px;
  color: var(--kt-danger);
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--kt-danger) 32%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.restore-button:hover:not(:disabled) { background: var(--kt-danger-soft); }

.bottom-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(320px, 0.78fr);
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-3);
}

.quick-diagnostics,
.recent-log { min-height: 144px; padding: var(--kt-space-4); }
.mini-card-head h2 { font-size: var(--kt-fs-md); }
.mini-card-head > span { color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.text-action { color: var(--kt-accent); border-color: color-mix(in srgb, var(--kt-accent) 30%, var(--kt-border)); background: var(--kt-accent-soft); }

.diagnostic-strip {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  margin-top: var(--kt-space-3);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  overflow: hidden;
}

.diagnostic-strip > div {
  min-width: 0;
  display: grid;
  grid-template-columns: 12px minmax(0, 1fr);
  gap: 0 6px;
  padding: 9px 10px;
  border-right: 1px solid var(--kt-border);
}

.diagnostic-strip > div:last-child { border-right: 0; }
.diagnostic-strip strong { font-size: var(--kt-fs-xs); }
.diagnostic-strip small { grid-column: 2; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }

.check-mark {
  width: 9px;
  height: 9px;
  margin-top: 4px;
  border: 1px solid var(--kt-text-muted);
  border-radius: 50%;
}

.check-mark.pass { background: var(--kt-success); border-color: var(--kt-success); }
.latency-glyph { color: var(--kt-text-muted); font-size: var(--kt-fs-sm); line-height: 1.15; }

.diagnostic-empty {
  min-height: 76px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-3);
  padding: 12px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px dashed var(--kt-border-strong);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.diagnostic-empty button { flex: 0 0 auto; color: var(--kt-accent); background: var(--kt-accent-soft); border-color: color-mix(in srgb, var(--kt-accent) 30%, var(--kt-border)); }
.recent-log ol { margin-top: var(--kt-space-3); list-style: none; }

.recent-log li {
  display: grid;
  grid-template-columns: 7px minmax(0, 1fr) auto;
  gap: 7px;
  padding: 6px 0;
  border-top: 1px solid var(--kt-border);
}

.recent-log li:first-child { border-top: 0; }
.recent-log li > i { width: 5px; height: 5px; margin-top: 6px; border-radius: 50%; background: var(--kt-text-muted); }
.recent-log li > i.ok { background: var(--kt-success); }
.recent-log li > i.warn { background: var(--kt-warning); }
.recent-log li > i.err { background: var(--kt-danger); }
.recent-log li > div { min-width: 0; display: flex; flex-direction: column; }
.recent-log li strong { font-size: var(--kt-fs-xs); }
.recent-log li span { overflow: hidden; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); text-overflow: ellipsis; white-space: nowrap; }
.recent-log time { color: var(--kt-text-muted); font-family: var(--kt-font-mono); font-size: var(--kt-fs-xs); }

.log-empty {
  margin-top: var(--kt-space-3);
  padding: 13px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
  line-height: 1.5;
}

.adapters-page {
  display: grid;
  grid-template-columns: minmax(280px, 0.76fr) minmax(0, 1.6fr);
  gap: var(--kt-space-3);
}

.adapter-list { min-height: 520px; padding: var(--kt-space-4); }
.adapter-list header p { margin-top: 3px; color: var(--kt-text-muted); font-size: var(--kt-fs-sm); }
.adapter-items { display: flex; flex-direction: column; gap: 6px; margin-top: var(--kt-space-4); }

.adapter-items button {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 9px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  text-align: left;
}

.adapter-items button:hover { background: var(--kt-surface-hover); }
.adapter-items button.active { background: var(--kt-accent-soft); border-color: color-mix(in srgb, var(--kt-accent) 44%, var(--kt-border)); }

.adapter-glyph {
  width: 30px;
  height: 30px;
  flex: 0 0 30px;
  display: grid;
  place-items: center;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.adapter-glyph svg {
  width: 18px;
  height: 18px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.adapter-copy { min-width: 0; flex: 1; display: flex; flex-direction: column; }
.adapter-copy strong { overflow: hidden; font-size: var(--kt-fs-sm); text-overflow: ellipsis; white-space: nowrap; }
.adapter-copy small { overflow: hidden; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); text-overflow: ellipsis; white-space: nowrap; }
.default-mark { color: var(--kt-accent); background: var(--kt-accent-soft); }
.adapter-detail { min-height: 520px; padding: var(--kt-space-5); }
.detail-identity { display: flex; align-items: center; gap: var(--kt-space-3); }

.detail-icon {
  width: 54px;
  height: 54px;
  flex: 0 0 54px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: var(--kt-radius-lg);
}

.detail-icon svg {
  width: 32px;
  height: 32px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.adapter-detail h1 { font-size: var(--kt-fs-2xl); }
.detail-identity p { margin-top: 2px; color: var(--kt-text-muted); font-size: var(--kt-fs-sm); }

.adapter-rate-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  margin: var(--kt-space-5) 0;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  overflow: hidden;
}

.adapter-rate-grid > div { min-width: 0; padding: 12px; border-right: 1px solid var(--kt-border); }
.adapter-rate-grid > div:last-child { border-right: 0; }
.adapter-rate-grid span { display: block; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.adapter-rate-grid strong { display: block; margin-top: 3px; overflow: hidden; font-family: var(--kt-font-mono); font-size: var(--kt-fs-md); font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }

.detail-sections { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: var(--kt-space-3); }

.detail-sections section {
  min-width: 0;
  padding: 12px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.detail-sections h2 { margin-bottom: 7px; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); font-weight: 600; }
.value-list { display: flex; flex-wrap: wrap; gap: 5px; }
.value-list code { max-width: 100%; overflow: hidden; padding: 2px 6px; color: var(--kt-text-dim); background: var(--kt-surface); border: 1px solid var(--kt-border); text-overflow: ellipsis; white-space: nowrap; font-size: var(--kt-fs-xs); }
.empty-value { color: var(--kt-text-muted); font-size: var(--kt-fs-sm); }

.detail-foot {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-5);
  padding-top: var(--kt-space-3);
  color: var(--kt-text-muted);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.detail-foot button { flex: 0 0 auto; }

.empty-adapter {
  grid-column: 2;
  min-height: 520px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: var(--kt-text-muted);
}

.empty-adapter strong { color: var(--kt-text); }
.empty-adapter button { margin-top: 7px; color: var(--kt-accent); background: var(--kt-accent-soft); }
.diagnostics-page { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(320px, 0.8fr); gap: var(--kt-space-3); }
.diagnostic-report,
.dns-card { min-height: 560px; padding: var(--kt-space-5); }
.diagnostic-head p,
.dns-head p { margin-top: 3px; color: var(--kt-text-muted); font-size: var(--kt-fs-sm); }
.run-button { color: var(--kt-accent-fg); background: var(--kt-accent); border-color: var(--kt-accent); }
.run-button:hover:not(:disabled) { color: var(--kt-accent-fg); background: var(--kt-accent-hover); border-color: var(--kt-accent-hover); }
.report-body { margin-top: var(--kt-space-4); }

.report-summary {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  padding: 13px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 30%, var(--kt-border));
  border-radius: var(--kt-radius-md);
}

.report-summary.pass { color: var(--kt-success); background: var(--kt-success-soft); border-color: color-mix(in srgb, var(--kt-success) 30%, var(--kt-border)); }

.summary-icon {
  width: 38px;
  height: 38px;
  flex: 0 0 38px;
  display: grid;
  place-items: center;
  background: color-mix(in srgb, currentColor 10%, var(--kt-surface));
  border-radius: 50%;
}

.summary-icon svg {
  width: 24px;
  height: 24px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.9;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.report-summary > div { min-width: 0; flex: 1; }
.report-summary strong { color: var(--kt-text); font-size: var(--kt-fs-md); }
.report-summary p { margin-top: 2px; color: var(--kt-text-dim); font-size: var(--kt-fs-xs); }
.report-summary time { color: var(--kt-text-muted); font-family: var(--kt-font-mono); font-size: var(--kt-fs-xs); }

.target-table { margin-top: var(--kt-space-4); border: 1px solid var(--kt-border); border-radius: var(--kt-radius-md); overflow: hidden; }
.target-table > header,
.target-row { display: grid; grid-template-columns: minmax(130px, 1fr) minmax(150px, 1.3fr) 70px 70px; gap: var(--kt-space-2); align-items: center; padding: 8px 11px; }
.target-table > header { color: var(--kt-text-muted); background: var(--kt-surface-2); border-bottom: 1px solid var(--kt-border); font-size: var(--kt-fs-xs); font-weight: 600; }
.target-row { border-bottom: 1px solid var(--kt-border); font-size: var(--kt-fs-sm); }
.target-row:last-child { border-bottom: 0; }
.target-row code { overflow: hidden; padding: 0; color: var(--kt-text-muted); background: transparent; text-overflow: ellipsis; white-space: nowrap; }
.target-name { display: flex; align-items: center; gap: 7px; font-weight: 550; }
.target-name i { width: 7px; height: 7px; flex: 0 0 7px; background: var(--kt-danger); border-radius: 50%; }
.target-name i.pass { background: var(--kt-success); }
.result-pass { color: var(--kt-success); }
.result-fail { color: var(--kt-danger); }

.report-empty { min-height: 350px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; color: var(--kt-text-muted); text-align: center; }
.report-empty-icon { width: 86px; height: 86px; display: grid; place-items: center; margin-bottom: 7px; color: var(--kt-accent); background: var(--kt-accent-soft); border-radius: 50%; }
.report-empty-icon svg { width: 44px; height: 44px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; }
.report-empty strong { color: var(--kt-text); font-size: var(--kt-fs-md); }
.report-empty p { max-width: 360px; font-size: var(--kt-fs-sm); }
.report-empty button { margin-top: 8px; color: var(--kt-accent); background: var(--kt-accent-soft); border-color: color-mix(in srgb, var(--kt-accent) 32%, var(--kt-border)); }

.diagnostic-note { display: flex; flex-direction: column; gap: 2px; margin-top: var(--kt-space-4); padding-top: var(--kt-space-3); color: var(--kt-text-muted); border-top: 1px solid var(--kt-border); font-size: var(--kt-fs-xs); }
.diagnostic-note strong { color: var(--kt-text-dim); }
.admin-chip { color: var(--kt-warning); background: var(--kt-warning-soft); border-color: color-mix(in srgb, var(--kt-warning) 28%, var(--kt-border)); }

.adapter-select,
.custom-dns-field { display: flex; flex-direction: column; gap: 4px; margin-top: var(--kt-space-4); }
.adapter-select > span,
.custom-dns-field > span { color: var(--kt-text-muted); font-size: var(--kt-fs-xs); font-weight: 600; }

.adapter-select select {
  width: 100%;
  height: 33px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.adapter-select select:focus,
.custom-dns-field .input:focus { border-color: var(--kt-accent); }
.current-dns { margin-top: var(--kt-space-3); padding: 9px; background: var(--kt-surface-2); border: 1px solid var(--kt-border); border-radius: var(--kt-radius-md); }
.current-dns > span { display: block; margin-bottom: 5px; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.current-dns > div { display: flex; flex-wrap: wrap; gap: 4px; }
.current-dns code { padding: 1px 5px; color: var(--kt-text-dim); background: var(--kt-surface); border: 1px solid var(--kt-border); font-size: var(--kt-fs-xs); }
.current-dns small { color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.dns-presets { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; margin-top: var(--kt-space-4); }

.dns-presets button {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  text-align: left;
}

.dns-presets button:hover:not(:disabled) { background: var(--kt-surface-hover); }
.dns-presets button.active { background: var(--kt-accent-soft); border-color: color-mix(in srgb, var(--kt-accent) 44%, var(--kt-border)); }
.radio-dot { width: 11px; height: 11px; flex: 0 0 11px; border: 1px solid var(--kt-border-strong); border-radius: 50%; }
.dns-presets button.active .radio-dot { border: 3px solid var(--kt-accent); background: var(--kt-surface); }
.dns-presets button > span:last-child { min-width: 0; display: flex; flex-direction: column; }
.dns-presets strong { font-size: var(--kt-fs-xs); }
.dns-presets small { overflow: hidden; color: var(--kt-text-muted); font-size: var(--kt-fs-xs); text-overflow: ellipsis; white-space: nowrap; }
.custom-dns-field .input { height: 32px; }
.custom-dns-field small { color: var(--kt-text-muted); font-size: var(--kt-fs-xs); }
.custom-dns-field small.invalid { color: var(--kt-danger); }

.dns-apply {
  width: 100%;
  min-height: 35px;
  margin-top: var(--kt-space-4);
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid var(--kt-accent);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.dns-apply:hover:not(:disabled) { background: var(--kt-accent-hover); }

.dns-warning {
  display: flex;
  gap: 7px;
  margin-top: var(--kt-space-3);
  padding: 9px;
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 26%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
}

.dns-warning svg { width: 16px; height: 16px; flex-basis: 16px; }
.dns-warning p { font-size: var(--kt-fs-xs); line-height: 1.45; }

.toast {
  position: absolute;
  left: 50%;
  bottom: 14px;
  z-index: var(--kt-z-toast);
  max-width: min(520px, calc(100% - 40px));
  transform: translateX(-50%);
  padding: 7px 12px;
  color: var(--kt-text);
  background: color-mix(in srgb, var(--kt-surface) 94%, transparent);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  box-shadow: var(--kt-shadow-pop);
  font-size: var(--kt-fs-sm);
  text-align: center;
  backdrop-filter: blur(10px);
  pointer-events: none;
}

.toast.ok { border-color: color-mix(in srgb, var(--kt-success) 46%, var(--kt-border)); }
.toast.warn { border-color: color-mix(in srgb, var(--kt-warning) 52%, var(--kt-border)); }
.toast.err { border-color: color-mix(in srgb, var(--kt-danger) 52%, var(--kt-border)); }

button:focus-visible,
select:focus-visible,
input:focus-visible { outline: 2px solid var(--kt-accent); outline-offset: 1px; }

@keyframes spin { to { transform: rotate(360deg); } }
@keyframes pulse { 0%, 100% { opacity: 0.4; } 50% { opacity: 1; } }
@keyframes breathe { 0%, 100% { transform: scale(0.96); opacity: 0.5; } 50% { transform: scale(1); opacity: 0.9; } }

@media (max-width: 1040px) {
  .control-grid,
  .bottom-grid,
  .diagnostics-page { grid-template-columns: minmax(0, 1fr); }
  .guard-card { min-height: auto; }
  .adapters-page { grid-template-columns: 280px minmax(0, 1fr); }
  .hero-body { min-height: 140px; }
  .signal-visual { width: 105px; height: 105px; flex-basis: 105px; }
  .signal-visual .orb { width: 68px; height: 68px; }
}

@media (max-width: 820px) {
  .network-toolbox { padding: 10px; }
  .hero-card,
  .guard-card,
  .quick-diagnostics,
  .recent-log,
  .adapter-list,
  .adapter-detail,
  .diagnostic-report,
  .dns-card { padding: var(--kt-space-3); }
  .adapters-page,
  .detail-sections { grid-template-columns: 1fr; }
  .adapter-list,
  .adapter-detail { min-height: auto; }
  .empty-adapter { grid-column: 1; min-height: 220px; }
  .hero-metrics,
  .adapter-rate-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .metric:nth-child(2),
  .adapter-rate-grid > div:nth-child(2) { border-right: 0; }
  .metric:nth-child(3),
  .adapter-rate-grid > div:nth-child(n + 3) { border-top: 1px solid var(--kt-border); }
  .diagnostic-strip { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .diagnostic-strip > div:nth-child(2) { border-right: 0; }
  .diagnostic-strip > div:nth-child(n + 3) { border-top: 1px solid var(--kt-border); }
}

@media (max-height: 680px) {
  .network-toolbox { padding-top: 10px; padding-bottom: 10px; }
  .hero-card,
  .guard-card { min-height: 300px; }
  .hero-body { min-height: 132px; padding-top: 6px; padding-bottom: 6px; }
  .signal-visual { width: 104px; height: 104px; flex-basis: 104px; }
  .signal-visual .orb { width: 68px; height: 68px; }
  .hero-metrics { padding: 0; }
  .metric { padding-top: 8px; padding-bottom: 8px; }
}

:global(html[data-screen-scale="high"] .hero-foot),
:global(html[data-screen-scale="ultra"] .hero-foot),
:global(html[data-screen-scale="ultra"] .guard-foot p) { display: none; }

@media (prefers-reduced-motion: reduce) {
  .signal-visual .ring-a,
  .mini-busy i { animation: none; }
  .toast-enter-active,
  .toast-leave-active { transition: none; }
}
</style>
