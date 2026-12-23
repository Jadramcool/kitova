<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { formatTime } from "../lib/format";
import type {
  LanSettings,
  LanSnapshot,
  MobileDisplaySettings,
  OledProtectionMode,
  ProcessLayoutMode,
} from "../types";

const props = defineProps<{
  lan: LanSnapshot;
  busy: boolean;
  mobileSettings: MobileDisplaySettings;
  lanSettings: LanSettings;
}>();

const emit = defineEmits<{
  start: [port: number];
  stop: [];
  rotateToken: [];
  copy: [text: string];
  refresh: [];
  updateMobile: [settings: MobileDisplaySettings];
  updateLan: [settings: LanSettings];
}>();

function patchMobile(patch: Partial<MobileDisplaySettings>) {
  emit("updateMobile", { ...props.mobileSettings, ...patch });
}

function patchLan(patch: Partial<LanSettings>) {
  emit("updateLan", { ...props.lanSettings, ...patch });
}

function setProcessLayout(event: Event) {
  const value = (event.target as HTMLSelectElement).value as ProcessLayoutMode;
  patchMobile({ processLayout: value });
}

function setOledProtection(event: Event) {
  const value = (event.target as HTMLSelectElement).value as OledProtectionMode;
  patchMobile({ oledProtection: value });
}

const port = shallowRef(props.lan.port || 19288);

watch(
  () => props.lan.port,
  (value) => {
    if (value) port.value = value;
  },
);

const lastAccess = computed(() => formatTime(props.lan.lastAccessAtMs));
const startedAt = computed(() => formatTime(props.lan.startedAtMs));

function start() {
  emit("start", Math.min(65535, Math.max(1024, Math.round(port.value))));
}

function stop() {
  emit("stop");
}

function copyUrl() {
  if (props.lan.url) emit("copy", props.lan.url);
}
</script>

<template>
  <section class="mobile-page" aria-labelledby="mobile-title">
    <header class="page-head">
      <div>
        <p class="eyebrow">LAN COMPANION VIEW</p>
        <h2 id="mobile-title">手机局域网访问</h2>
        <p>
          将同一 Wi-Fi 下的手机变成实时监控副屏。开启后台保活后，关闭本窗口仍可在后台持续服务，直到手动停止或退出
          Kitova。
        </p>
      </div>
      <button
        v-if="lan.running"
        class="secondary-button danger-outline"
        type="button"
        :disabled="busy"
        @click="stop"
      >
        {{ busy ? "正在停止…" : "停止访问" }}
      </button>
    </header>

    <div v-if="lan.error" class="error-banner" role="alert">
      <strong>局域网服务未就绪</strong>
      <span>{{ lan.error }}</span>
      <button type="button" @click="emit('refresh')">重新检查</button>
    </div>

    <article v-if="!lan.running" class="access-empty">
      <div class="device-illustration" aria-hidden="true">
        <svg class="laptop" viewBox="0 0 96 72">
          <rect x="9" y="8" width="78" height="50" rx="7" />
          <path d="M3 64h90M35 58h26" />
          <path class="chart-line" d="M20 46l12-12 10 7 13-18 12 9 9-13" />
        </svg>
        <svg class="phone" viewBox="0 0 42 72">
          <rect x="4" y="3" width="34" height="66" rx="8" />
          <path d="M16 8h10M14 62h14" />
          <path class="phone-line" d="M11 45l7-8 6 5 7-10" />
        </svg>
        <span class="signal signal-one" />
        <span class="signal signal-two" />
      </div>

      <div class="empty-copy">
        <h3>无需安装手机 App</h3>
        <p>开启后生成一次性访问地址与二维码，用手机相机扫码即可打开实时大屏。</p>
      </div>

      <div class="security-grid">
        <div>
          <span class="check-mark" aria-hidden="true">01</span>
          <strong>只在局域网内</strong>
          <p>服务监听本机地址，不经过云端，也不上传任何监控数据。</p>
        </div>
        <div>
          <span class="check-mark" aria-hidden="true">02</span>
          <strong>独立访问令牌</strong>
          <p>支持每次随机令牌，或本地加密记住令牌以实现重启免扫码，随时可一键重置。</p>
        </div>
        <div>
          <span class="check-mark" aria-hidden="true">03</span>
          <strong>敏感信息不下发</strong>
          <p>手机端只能看到资源和额度摘要，不会收到 API Key 或原始配置。</p>
        </div>
      </div>

      <div class="start-row">
        <label class="port-field">
          <span>访问端口</span>
          <input v-model.number="port" type="number" min="1024" max="65535" step="1" />
        </label>
        <button class="primary-button" type="button" :disabled="busy" @click="start">
          {{ busy ? "正在启动…" : "开启局域网访问" }}
        </button>
      </div>
    </article>

    <div v-else class="access-online">
      <article class="qr-card">
        <header>
          <span class="online-pill">
            <span class="online-dot" />
            正在共享
          </span>
          <span class="port-label">:{{ lan.port }}</span>
        </header>
        <div class="qr-frame">
          <img v-if="lan.qrDataUrl" :src="lan.qrDataUrl" alt="手机访问二维码" />
        </div>
        <strong>使用手机相机扫码</strong>
        <span>二维码包含本次访问令牌，请勿公开转发。</span>
      </article>

      <article class="connection-card">
        <header>
          <div>
            <p class="eyebrow">DIRECT URL</p>
            <h3>局域网地址</h3>
          </div>
          <div class="connection-actions">
            <button type="button" class="secondary-inline" :disabled="busy" @click="emit('rotateToken')">
              重置令牌
            </button>
            <button type="button" @click="copyUrl">复制地址</button>
          </div>
        </header>

        <div class="url-field">
          <input :value="lan.url || ''" readonly aria-label="手机访问地址" />
        </div>

        <div class="ip-list">
          <span>本机地址</span>
          <code v-for="ip in lan.localIps" :key="ip">{{ ip }}</code>
        </div>

        <div class="activity-grid">
          <div>
            <span>API 请求</span>
            <strong>{{ lan.requestCount }}</strong>
          </div>
          <div>
            <span>最近访问</span>
            <strong>{{ lan.lastAccessAtMs ? lastAccess : "等待手机连接" }}</strong>
          </div>
          <div>
            <span>启动时间</span>
            <strong>{{ startedAt }}</strong>
          </div>
        </div>

        <div class="network-note">
          <strong>首次连接被拦截？</strong>
          <span>请在 Windows 防火墙提示中允许“专用网络”，并确认手机与电脑连接同一 Wi-Fi。</span>
        </div>
      </article>
    </div>

    <article class="display-card">
      <header>
        <div>
          <p class="eyebrow">BACKGROUND & AUTOSTART</p>
          <h3>后台运行与自启</h3>
        </div>
        <span>仅保留约 15 MB 原生采样服务，关闭桌面窗口不占用 WebView 内存</span>
      </header>
      <div class="background-grid">
        <label class="display-toggle">
          <input
            type="checkbox"
            :checked="lanSettings.keepAliveOnClose"
            @change="patchLan({ keepAliveOnClose: ($event.target as HTMLInputElement).checked })"
          />
          <span>关闭窗口后后台保持手机访问</span>
        </label>
        <label class="display-toggle">
          <input
            type="checkbox"
            :checked="lanSettings.autoStart"
            @change="patchLan({ autoStart: ($event.target as HTMLInputElement).checked })"
          />
          <span>随 Kitova 启动自动开启手机访问</span>
        </label>
        <label class="display-toggle">
          <input
            type="checkbox"
            :checked="lanSettings.rememberToken"
            @change="patchLan({ rememberToken: ($event.target as HTMLInputElement).checked })"
          />
          <span>记住访问令牌（重启免重扫码）</span>
        </label>
      </div>
      <p class="background-note">
        开启 Kitova 托盘「开机自启」后，电脑开机即可直接由手机连入；令牌保存在本机 DPAPI
        加密存储中，可随时点「重置令牌」作废旧二维码。
      </p>
    </article>

    <article class="display-card">
      <header>
        <div>
          <p class="eyebrow">OLED COMPANION DISPLAY</p>
          <h3>手机副屏显示与防烧屏</h3>
        </div>
        <span>修改后自动同步到手机局域网视图</span>
      </header>
      <div class="display-grid">
        <label class="display-field">
          <span>进程榜布局</span>
          <select :value="mobileSettings.processLayout" @change="setProcessLayout">
            <option value="split">双列并排（CPU | 内存）</option>
            <option value="merged">单卡切换（CPU / 内存）</option>
          </select>
        </label>
        <label class="display-field">
          <span>OLED 防烧屏强度</span>
          <select :value="mobileSettings.oledProtection" @change="setOledProtection">
            <option value="standard">标准（30s 位移 + 60s 降亮）</option>
            <option value="strict">强效（30s 位移 + 30s 深降亮）</option>
          </select>
        </label>
        <label class="display-toggle">
          <input
            type="checkbox"
            :checked="mobileSettings.showWeather"
            @change="patchMobile({ showWeather: ($event.target as HTMLInputElement).checked })"
          />
          <span>显示实时天气</span>
        </label>
        <label class="display-toggle">
          <input
            type="checkbox"
            :checked="mobileSettings.showMedia"
            @change="patchMobile({ showMedia: ($event.target as HTMLInputElement).checked })"
          />
          <span>显示正在播放音乐</span>
        </label>
      </div>
    </article>
  </section>
</template>

<style scoped>
.mobile-page {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
}

.page-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-5);
}

.eyebrow {
  margin: 0 0 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.08em;
}

.page-head h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 700;
  letter-spacing: -0.02em;
}

.page-head p {
  max-inline-size: 720px;
  margin: 6px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.primary-button,
.secondary-button,
.error-banner button,
.connection-card header button {
  min-block-size: 36px;
  padding: 0 var(--kt-space-4);
  border-radius: var(--kt-radius-md);
  font: inherit;
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

.primary-button {
  color: var(--kt-accent-contrast);
  background: var(--kt-accent);
  border: 1px solid var(--kt-accent);
  font-weight: 650;
}

.secondary-button {
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
}

.danger-outline {
  color: var(--kt-danger);
  border-color: color-mix(in srgb, var(--kt-danger) 35%, var(--kt-border));
}

.primary-button:disabled,
.secondary-button:disabled {
  opacity: 0.55;
  cursor: wait;
}

.error-banner {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 9px var(--kt-space-3);
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 30%, var(--kt-border));
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.error-banner span {
  flex: 1;
}

.error-banner button {
  min-block-size: 28px;
  padding: 0 8px;
  color: inherit;
  background: transparent;
  border: 1px solid currentColor;
}

.access-empty,
.qr-card,
.connection-card {
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.access-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--kt-space-5);
  padding: 36px var(--kt-space-6) var(--kt-space-6);
  text-align: center;
}

.device-illustration {
  position: relative;
  inline-size: 184px;
  block-size: 120px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--kt-accent);
}

.laptop {
  inline-size: 126px;
  block-size: 96px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.chart-line {
  fill: none;
  stroke: #33c98a;
  stroke-width: 2.3;
}

.phone {
  position: absolute;
  inset-block-end: 0;
  inset-inline-end: 4px;
  inline-size: 45px;
  block-size: 77px;
  padding: 3px;
  color: #9b6cf2;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 11px;
  fill: none;
  stroke: currentColor;
  stroke-width: 2;
  box-shadow: var(--kt-shadow-pop);
}

.phone-line {
  fill: none;
  stroke: #33c98a;
  stroke-width: 2.2;
}

.signal {
  position: absolute;
  inline-size: 8px;
  block-size: 8px;
  background: var(--kt-success);
  border-radius: 50%;
  box-shadow: 0 0 0 4px color-mix(in srgb, var(--kt-success) 14%, transparent);
}

.signal-one {
  inset-block-start: 16px;
  inset-inline-start: 37%;
}

.signal-two {
  inset-block-start: 31px;
  inset-inline-start: 45%;
  opacity: 0.42;
}

.empty-copy h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
}

.empty-copy p {
  max-inline-size: 520px;
  margin: 5px auto 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.security-grid {
  inline-size: 100%;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-3);
  text-align: start;
}

.security-grid > div {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 3px var(--kt-space-2);
  padding: var(--kt-space-3);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.check-mark {
  grid-row: span 2;
  align-self: start;
  display: grid;
  place-items: center;
  inline-size: 28px;
  block-size: 28px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: 50%;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.security-grid strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.security-grid p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.start-row {
  display: flex;
  align-items: end;
  gap: var(--kt-space-3);
}

.port-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  inline-size: 150px;
  text-align: start;
}

.port-field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.port-field input,
.url-field input {
  inline-size: 100%;
  block-size: 36px;
  padding: 0 10px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  outline: none;
  font: inherit;
  font-size: var(--kt-fs-sm);
}

.port-field input:focus,
.url-field input:focus {
  border-color: var(--kt-accent);
  outline: 2px solid color-mix(in srgb, var(--kt-accent) 20%, transparent);
}

.access-online {
  display: grid;
  grid-template-columns: minmax(280px, 0.82fr) minmax(0, 1.55fr);
  gap: var(--kt-space-3);
}

.qr-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--kt-space-3);
  padding: var(--kt-space-5);
}

.qr-card header {
  inline-size: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.online-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-success);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.online-dot {
  inline-size: 7px;
  block-size: 7px;
  background: var(--kt-success);
  border-radius: 50%;
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--kt-success) 15%, transparent);
}

.port-label {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.qr-frame {
  inline-size: min(100%, 260px);
  aspect-ratio: 1;
  display: grid;
  place-items: center;
  padding: 14px;
  background: #fff;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
}

.qr-frame img {
  inline-size: 100%;
  block-size: 100%;
  display: block;
}

.qr-card > strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
}

.qr-card > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.connection-card {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
  padding: var(--kt-space-5);
}

.connection-card header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
}

.connection-card header h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
}

.connection-card header button {
  min-block-size: 30px;
  padding: 0 10px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.connection-actions {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}

.connection-card header button.secondary-inline {
  color: var(--kt-text);
  background: var(--kt-surface-subtle);
  border-color: var(--kt-border);
}

.url-field input {
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.ip-list {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.ip-list code {
  padding: 2px 6px;
  color: var(--kt-text);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-full);
  font-family: var(--kt-font-mono);
}

.activity-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
}

.activity-grid > div {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: var(--kt-space-3);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.activity-grid span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.activity-grid strong {
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.network-note {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: var(--kt-space-3);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 24%, var(--kt-border));
  border-radius: var(--kt-radius-lg);
}

.network-note strong {
  color: var(--kt-warning);
  font-size: var(--kt-fs-sm);
}

.network-note span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.display-card {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4) var(--kt-space-5);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.display-card header {
  display: flex;
  align-items: end;
  justify-content: space-between;
  gap: var(--kt-space-3);
}

.display-card header h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
}

.display-card header span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.display-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: var(--kt-space-3);
  align-items: end;
}

.background-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.background-note {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.display-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.display-field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.display-field select {
  inline-size: 100%;
  block-size: 36px;
  padding: 0 10px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font: inherit;
  font-size: var(--kt-fs-sm);
}

.display-toggle {
  block-size: 36px;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 0 12px;
  color: var(--kt-text);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

@media (max-width: 900px) {
  .access-online {
    grid-template-columns: 1fr;
  }

  .security-grid {
    grid-template-columns: 1fr;
  }

  .display-grid,
  .background-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 620px) {
  .page-head,
  .start-row {
    flex-direction: column;
    align-items: stretch;
  }

  .activity-grid {
    grid-template-columns: 1fr;
  }

  .display-grid,
  .background-grid {
    grid-template-columns: 1fr;
  }
}
</style>
