<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, shallowRef, watch } from "vue";
import { api } from "./api";
import { useSysAiMonitor } from "./composables/useSysAiMonitor";
import { normalizeSettings } from "./lib/settings";
import { formatDuration, formatTime, formatUptime } from "./lib/format";
import type { AppSettings, LanSettings, MobileDisplaySettings, ViewTab } from "./types";
import AiServicesPanel from "./components/AiServicesPanel.vue";
import MobileAccessPanel from "./components/MobileAccessPanel.vue";
import ProcessMonitorPanel from "./components/ProcessMonitorPanel.vue";
import ServiceSettingsPanel from "./components/ServiceSettingsPanel.vue";
import SystemResourcePanel from "./components/SystemResourcePanel.vue";

const monitor = useSysAiMonitor();
const activeTab = shallowRef<ViewTab>("monitor");
const settingsDraft = reactive<AppSettings>(normalizeSettings(null));
const saving = shallowRef(false);
const detecting = shallowRef(false);
const detectionMessage = shallowRef("");
const toast = shallowRef("");
const toastTone = shallowRef<"ok" | "err">("ok");
let toastTimer: number | undefined;

const tabs = [
  { id: "monitor", label: "实时监控" },
  { id: "services", label: "AI 服务" },
  { id: "mobile", label: "手机访问" },
] as const;

const connectedProviders = computed(() => {
  const snapshot = monitor.ai.value;
  if (!snapshot) return 0;
  return [snapshot.deepseek, snapshot.opencode, snapshot.antigravity].filter(
    (provider) => provider.state === "connected",
  ).length;
});

const weatherSummary = computed(() => {
  const weather = monitor.companion.value?.weather;
  if (!weather || weather.state === "disabled") return "天气已关闭";
  if (weather.state !== "ready") return weather.message || "天气同步中";
  const temp =
    weather.temperatureC !== null ? String(Math.round(weather.temperatureC)) + "°C" : "--";
  return [weather.city, temp, weather.condition].filter(Boolean).join(" · ");
});

const mediaSummary = computed(() => {
  const media = monitor.companion.value?.media;
  if (!media || !media.available) return "未在播放媒体";
  const base = [media.title, media.artist].filter(Boolean).join(" - ");
  if (media.durationSeconds && media.positionSeconds !== null) {
    return `${base} (${formatDuration(media.positionSeconds)} / ${formatDuration(media.durationSeconds)})`;
  }
  return base || "正在播放";
});

const statusText = computed(() => {
  if (monitor.hardwareError.value) return "资源采样失败";
  if (!monitor.hardware.value) return "正在连接本机采样器";
  return "监控运行正常";
});

const footerTone = computed<"ok" | "err" | "muted">(() => {
  if (monitor.hardwareError.value || monitor.aiError.value) return "err";
  if (monitor.hardware.value) return "ok";
  return "muted";
});

const footerStatus = computed(() => {
  if (monitor.hardwareError.value) return monitor.hardwareError.value;
  if (monitor.aiError.value) return monitor.aiError.value;
  if (monitor.hardware.value) {
    return statusText.value + " · " + String(connectedProviders.value) + "/3 AI 服务联通";
  }
  return statusText.value;
});

const currentFooterItems = computed(() => {
  if (activeTab.value === "services") {
    return [
      { keys: ["Ctrl", "S"], label: "保存并测试" },
      { keys: ["Ctrl", "1"], label: "返回监控" },
    ];
  }
  if (activeTab.value === "mobile") {
    return [
      { keys: ["Ctrl", "Shift", "C"], label: "复制访问地址" },
      { keys: ["Ctrl", "1"], label: "返回监控" },
    ];
  }
  return [
    { keys: ["Ctrl", "R"], label: "刷新全部" },
    { keys: ["Ctrl", "2"], label: "AI 服务" },
    { keys: ["Ctrl", "3"], label: "手机访问" },
  ];
});

function syncChrome() {
  window.KitovaChrome?.setState({
    title: "系统与 AI 监控",
    badge: monitor.lan.value.running ? "局域网共享中" : "本机数据",
    tabs: tabs.map((tab) => ({ id: tab.id, label: tab.label })),
    activeTab: activeTab.value,
    footerItems: currentFooterItems.value,
    footerStatus: footerStatus.value,
    footerTone: footerTone.value,
  });
}

function setTab(id: string) {
  if (id === "monitor" || id === "services" || id === "mobile") {
    activeTab.value = id;
  }
}

function showToast(message: string, tone: "ok" | "err" = "ok") {
  toast.value = message;
  toastTone.value = tone;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = "";
  }, 3500);
}

async function saveServiceSettings() {
  if (saving.value) return;
  saving.value = true;
  try {
    const response = await monitor.saveSettings(settingsDraft);
    if (response.warnings.length) {
      showToast(response.warnings.join("；"), "err");
    } else {
      showToast("配置已保存，AI 额度已重新检测");
    }
    if (response.antigravityCommand && !settingsDraft.antigravity.command) {
      settingsDraft.antigravity.command = response.antigravityCommand;
    }
  } catch (error) {
    showToast(String(error), "err");
  } finally {
    saving.value = false;
  }
}

async function detectAntigravity(command: string) {
  if (detecting.value) return;
  detecting.value = true;
  detectionMessage.value = "";
  try {
    const result = await monitor.detectAntigravity(command);
    detectionMessage.value = result.message;
    if (result.found && result.command) {
      settingsDraft.antigravity.command = result.command;
      showToast("已检测到 Antigravity CLI");
    } else {
      showToast(result.message, "err");
    }
  } catch (error) {
    detectionMessage.value = String(error);
    showToast(String(error), "err");
  } finally {
    detecting.value = false;
  }
}

async function startLan(port: number) {
  try {
    await monitor.startLan(port);
    settingsDraft.lanPort = port;
    showToast("局域网访问已开启");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function stopLan() {
  try {
    await monitor.stopLan();
    showToast("局域网访问已停止，旧二维码已失效");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function rotateLanToken() {
  try {
    await monitor.rotateLanToken();
    showToast("访问令牌已重置，旧二维码已失效");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function copyLanUrl(text: string) {
  try {
    await api.copyText(text);
    showToast("访问地址已复制");
  } catch (error) {
    showToast(String(error), "err");
  }
}

function copyCurrentLanUrl() {
  const url = monitor.lan.value.url;
  if (url) void copyLanUrl(url);
}

async function updateMobileSettings(next: MobileDisplaySettings) {
  settingsDraft.mobile = { ...next };
  try {
    await monitor.saveSettings(settingsDraft);
    showToast("手机副屏显示设置已同步");
  } catch (error) {
    showToast(String(error), "err");
  }
}

async function updateLanSettings(next: LanSettings) {
  const updated: LanSettings = { ...next };
  if (updated.rememberToken) {
    if (!updated.savedToken && monitor.lan.value.running && monitor.lan.value.token) {
      updated.savedToken = monitor.lan.value.token;
    }
  } else {
    updated.savedToken = "";
  }
  settingsDraft.lan = updated;
  try {
    await monitor.saveSettings(settingsDraft);
    showToast("后台运行与自启设置已保存");
  } catch (error) {
    showToast(String(error), "err");
  }
}

function onKeydown(event: KeyboardEvent) {
  const command = event.ctrlKey || event.metaKey;
  if (command && event.key === "1") {
    event.preventDefault();
    activeTab.value = "monitor";
    return;
  }
  if (command && event.key === "2") {
    event.preventDefault();
    activeTab.value = "services";
    return;
  }
  if (command && event.key === "3") {
    event.preventDefault();
    activeTab.value = "mobile";
    return;
  }
  if (command && event.key.toLocaleLowerCase() === "r") {
    event.preventDefault();
    void monitor.refreshAll();
    return;
  }
  if (
    command &&
    activeTab.value === "services" &&
    event.key.toLocaleLowerCase() === "s"
  ) {
    event.preventDefault();
    void saveServiceSettings();
    return;
  }
  if (
    command &&
    event.shiftKey &&
    activeTab.value === "mobile" &&
    event.key.toLocaleLowerCase() === "c"
  ) {
    event.preventDefault();
    copyCurrentLanUrl();
  }
}

watch(
  [
    activeTab,
    footerStatus,
    footerTone,
    currentFooterItems,
    () => monitor.lan.value.running,
  ],
  syncChrome,
  { immediate: true, flush: "post" },
);

watch(
  monitor.settings,
  (value) => {
    Object.assign(settingsDraft, normalizeSettings(value));
  },
  { immediate: true },
);

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.KitovaChrome?.onTab(setTab);
  void monitor.initialize();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.clearTimeout(toastTimer);
});
</script>

<template>
  <div class="sysai-view">
    <main class="content-scroll">
      <section class="overview-band">
        <div class="brand-block">
          <div class="brand-mark" aria-hidden="true">
            <svg viewBox="0 0 48 48">
              <path d="M15 11h18a4 4 0 0 1 4 4v18a4 4 0 0 1-4 4H15a4 4 0 0 1-4-4V15a4 4 0 0 1 4-4Z" />
              <path d="M17 24h5l3-7 4 14 3-7h3" />
              <path d="M18 7V3M30 7V3M18 45v-4M30 45v-4M7 18H3M7 30H3M45 18h-4M45 30h-4" />
            </svg>
          </div>
          <div class="brand-copy">
            <div class="brand-line">
              <h1>本机运行全景</h1>
              <span class="runtime-state" :class="{ error: monitor.hardwareError.value }">
                <span class="state-dot" aria-hidden="true" />
                {{ statusText }}
              </span>
            </div>
            <p>
              {{ monitor.hardware.value?.host.hostName || "正在读取主机" }}
              <span v-if="monitor.hardware.value">
                · {{ monitor.hardware.value.host.osName }}
                · 已运行 {{ formatUptime(monitor.hardware.value.host.uptimeSeconds) }}
              </span>
            </p>
          </div>
        </div>

        <div class="overview-metrics">
          <div class="overview-metric">
            <span>采样延迟</span>
            <strong>{{ monitor.hardware.value?.sampleDurationMs ?? "—" }} ms</strong>
          </div>
          <div class="overview-metric">
            <span>AI 服务</span>
            <strong>{{ connectedProviders }} / 3</strong>
          </div>
          <div class="overview-metric">
            <span>手机访问</span>
            <strong>{{ monitor.lan.value.running ? "已开启" : "未开启" }}</strong>
          </div>
          <button class="refresh-button" type="button" @click="monitor.refreshAll">
            <span aria-hidden="true">↻</span>
            刷新
          </button>
        </div>
      </section>

      <div v-if="monitor.hardwareError.value" class="error-banner" role="alert">
        <strong>资源采样失败</strong>
        <span>{{ monitor.hardwareError.value }}</span>
        <button type="button" @click="monitor.refreshHardware">重试</button>
      </div>
      <div v-if="monitor.aiError.value" class="warning-banner" role="alert">
        <strong>AI 服务状态读取失败</strong>
        <span>{{ monitor.aiError.value }}</span>
        <button type="button" @click="monitor.refreshAi(true)">重试</button>
      </div>

      <div v-if="monitor.initializing.value && !monitor.hardware.value" class="loading-board">
        <div class="loading-orb" aria-hidden="true" />
        <div>
          <strong>正在启动本机采样器</strong>
          <span>读取 CPU、GPU、内存和 AI 服务配置…</span>
        </div>
      </div>

      <Transition v-else name="page-fade" mode="out-in">
        <div v-if="activeTab === 'monitor'" key="monitor" class="page-stack">
          <section class="companion-strip" aria-label="桌面伴侣状态">
            <div class="companion-pill">
              <span class="companion-tag">天气</span>
              <strong>{{ weatherSummary }}</strong>
            </div>
            <div class="companion-pill">
              <span class="companion-tag" :class="{ playing: monitor.companion.value?.media.status === 'playing' }">
                正在播放
              </span>
              <strong>{{ mediaSummary }}</strong>
            </div>
          </section>
          <SystemResourcePanel
            :snapshot="monitor.hardware.value"
            :loading="monitor.hardwareLoading.value"
          />
          <ProcessMonitorPanel :processes="monitor.hardware.value?.processes ?? null" />
          <AiServicesPanel
            :snapshot="monitor.ai.value"
            :loading="monitor.aiLoading.value"
            @refresh="monitor.refreshAi(true)"
            @configure="activeTab = 'services'"
          />
          <footer class="data-note">
            <span>最后资源采样：{{ formatTime(monitor.hardware.value?.sampledAtMs) }}</span>
            <span>硬件数据仅在本机采集；AI 请求仅发往对应服务官方接口。</span>
          </footer>
        </div>

        <ServiceSettingsPanel
          v-else-if="activeTab === 'services'"
          key="services"
          v-model="settingsDraft"
          :ai="monitor.ai.value"
          :saving="saving"
          :detecting="detecting"
          :detection-message="detectionMessage"
          @save="saveServiceSettings"
          @detect="detectAntigravity"
        />

        <MobileAccessPanel
          v-else
          key="mobile"
          :lan="monitor.lan.value"
          :busy="monitor.lanBusy.value"
          :mobile-settings="settingsDraft.mobile"
          :lan-settings="settingsDraft.lan"
          @start="startLan"
          @stop="stopLan"
          @rotate-token="rotateLanToken"
          @copy="copyLanUrl"
          @refresh="monitor.refreshLan"
          @update-mobile="updateMobileSettings"
          @update-lan="updateLanSettings"
        />
      </Transition>
    </main>

    <Transition name="toast">
      <div v-if="toast" class="toast" :class="'toast-' + toastTone" role="status" aria-live="polite">
        {{ toast }}
      </div>
    </Transition>
  </div>
</template>

<style>
html,
body {
  background: transparent;
}

html[data-skin="acrylic"] .sysai-view {
  background:
    radial-gradient(1100px 680px at 10% -10%, rgba(90, 170, 255, 0.2), transparent 60%),
    radial-gradient(900px 600px at 100% 15%, rgba(110, 220, 214, 0.16), transparent 55%),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="liquid-glass"] .sysai-view {
  background:
    var(--kt-lg-mesh, none),
    color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}

html[data-skin="custom"] .sysai-view {
  background: color-mix(in srgb, var(--kt-bg) calc(var(--kt-standalone-opacity, 1) * 100%), transparent);
}
</style>

<style scoped>
.sysai-view {
  position: relative;
  block-size: 100vh;
  min-block-size: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background:
    radial-gradient(circle at 8% -10%, color-mix(in srgb, #39a8e0 10%, transparent), transparent 32%),
    radial-gradient(circle at 92% 0%, color-mix(in srgb, #9b6cf2 8%, transparent), transparent 28%),
    var(--kt-bg);
}

.content-scroll {
  flex: 1;
  min-block-size: 0;
  overflow: auto;
  padding: var(--kt-space-4) var(--kt-space-5) var(--kt-space-6);
}

.overview-band {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-4);
  min-block-size: 82px;
  margin-block-end: var(--kt-space-4);
  padding: var(--kt-space-3) var(--kt-space-4);
  background:
    linear-gradient(110deg, color-mix(in srgb, #2fa7dc 7%, var(--kt-surface)), transparent 48%),
    var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.brand-block {
  min-inline-size: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}

.brand-mark {
  inline-size: 54px;
  block-size: 54px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: #fff;
  background:
    radial-gradient(circle at 68% 25%, rgb(255 255 255 / 38%), transparent 24%),
    linear-gradient(135deg, #18bcd5, #5c75ef 52%, #a45cf0);
  border-radius: 16px;
  box-shadow: 0 8px 22px color-mix(in srgb, #5c75ef 28%, transparent);
}

.brand-mark svg {
  inline-size: 34px;
  block-size: 34px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-linejoin: round;
  stroke-width: 1.6;
}

.brand-copy {
  min-inline-size: 0;
}

.brand-line {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  flex-wrap: wrap;
}

.brand-line h1 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-2xl);
  font-weight: 720;
  letter-spacing: -0.04em;
}

.brand-copy p {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.runtime-state {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 4px 9px;
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border: 1px solid color-mix(in srgb, var(--kt-success) 22%, var(--kt-border));
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.runtime-state.error {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-color: color-mix(in srgb, var(--kt-danger) 24%, var(--kt-border));
}

.state-dot {
  inline-size: 7px;
  block-size: 7px;
  background: currentColor;
  border-radius: 50%;
  box-shadow: 0 0 0 3px color-mix(in srgb, currentColor 12%, transparent);
}

.overview-metrics {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.overview-metric {
  min-inline-size: 78px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding-inline: var(--kt-space-3);
  border-inline-start: 1px solid var(--kt-border);
}

.overview-metric span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.overview-metric strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-variant-numeric: tabular-nums;
}

.refresh-button {
  min-block-size: 34px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 var(--kt-space-3);
  color: var(--kt-text);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font: inherit;
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

.refresh-button span {
  color: var(--kt-accent);
  font-size: var(--kt-fs-lg);
}

.refresh-button:hover {
  border-color: color-mix(in srgb, var(--kt-accent) 32%, var(--kt-border));
}

.refresh-button:focus-visible {
  outline: 2px solid color-mix(in srgb, var(--kt-accent) 20%, transparent);
  outline-offset: 1px;
}

.error-banner,
.warning-banner {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin-block-end: var(--kt-space-4);
  padding: 9px var(--kt-space-3);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.error-banner {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 30%, var(--kt-border));
}

.warning-banner {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 30%, var(--kt-border));
}

.error-banner span,
.warning-banner span {
  flex: 1;
  min-inline-size: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.error-banner button,
.warning-banner button {
  padding: 2px 8px;
  color: inherit;
  background: transparent;
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-sm);
  font: inherit;
  font-size: var(--kt-fs-xs);
  cursor: pointer;
}

.loading-board {
  min-block-size: 320px;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-4);
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
}

.loading-orb {
  inline-size: 46px;
  block-size: 46px;
  border: 3px solid color-mix(in srgb, var(--kt-accent) 20%, var(--kt-border));
  border-block-start-color: var(--kt-accent);
  border-radius: 50%;
  animation: spin 900ms linear infinite;
}

.loading-board div:last-child {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.loading-board strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.loading-board span {
  font-size: var(--kt-fs-sm);
}

.page-stack {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-6);
}

.companion-strip {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.companion-pill {
  min-inline-size: 0;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 9px var(--kt-space-3);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.companion-tag {
  flex: 0 0 auto;
  padding: 2px 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
}

.companion-tag.playing {
  color: var(--kt-success);
  background: var(--kt-success-soft);
  border-color: color-mix(in srgb, var(--kt-success) 24%, var(--kt-border));
}

.companion-pill strong {
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 560;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.data-note {
  display: flex;
  justify-content: space-between;
  gap: var(--kt-space-3);
  padding-block-start: var(--kt-space-1);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.toast {
  position: fixed;
  inset-inline-end: var(--kt-space-5);
  inset-block-end: var(--kt-space-5);
  z-index: var(--kt-z-toast);
  max-inline-size: min(480px, calc(100vw - 32px));
  padding: 10px 14px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
  font-size: var(--kt-fs-sm);
}

.toast-ok {
  border-inline-start: 3px solid var(--kt-success);
}

.toast-err {
  border-inline-start: 3px solid var(--kt-danger);
}

.page-fade-enter-active,
.page-fade-leave-active,
.toast-enter-active,
.toast-leave-active {
  transition:
    opacity var(--kt-dur) var(--kt-ease),
    transform var(--kt-dur) var(--kt-ease);
}

.page-fade-enter-from,
.page-fade-leave-to {
  opacity: 0;
  transform: translateY(4px);
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(8px);
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 1120px) {
  .overview-band {
    align-items: flex-start;
    flex-direction: column;
  }

  .overview-metrics {
    inline-size: 100%;
    justify-content: flex-end;
  }

  .overview-metric:first-child {
    margin-inline-start: auto;
  }
}

@media (max-width: 760px) {
  .content-scroll {
    padding: var(--kt-space-3);
  }

  .brand-line h1 {
    font-size: var(--kt-fs-xl);
  }

  .brand-copy p {
    white-space: normal;
  }

  .overview-metrics {
    justify-content: flex-start;
    flex-wrap: wrap;
  }

  .overview-metric {
    min-inline-size: 0;
  }

  .overview-metric:first-child {
    margin-inline-start: 0;
  }

  .data-note {
    flex-direction: column;
  }

  .companion-strip {
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .loading-orb {
    animation: none;
  }

  .page-fade-enter-active,
  .page-fade-leave-active,
  .toast-enter-active,
  .toast-leave-active {
    transition: none;
  }
}
</style>
