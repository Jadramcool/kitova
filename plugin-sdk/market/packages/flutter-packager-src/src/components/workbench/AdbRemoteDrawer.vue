<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import {
  adbDeviceLabel,
  adbEndpointHost,
  isNetworkEndpoint,
  parseAdbEndpoint,
} from "../../lib/adb";
import type {
  AdbDevice,
  AdbMdnsService,
  AdbQrPairingSession,
  AdbStatusResponse,
} from "../../types";
import type { AdbPairRequest, AdbQrState } from "../../composables/useFlutterAdb";

const props = defineProps<{
  status: AdbStatusResponse | null;
  busy: boolean;
  busyAction: string;
  error: string;
  message: string;
  output: string;
  initialAddress: string;
  projectName: string;
  qrSession: AdbQrPairingSession | null;
  qrState: AdbQrState;
  qrService: AdbMdnsService | null;
}>();

const emit = defineEmits<{
  close: [];
  refresh: [];
  pair: [request: AdbPairRequest];
  connect: [address: string];
  disconnect: [address: string];
  restart: [];
  tcpip: [serial: string, port: number];
  useDevice: [serial: string];
  startQr: [];
  cancelQr: [];
}>();

const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const pairHost = shallowRef("");
const pairingPort = shallowRef("");
const pairingCode = shallowRef("");
const connectAddress = shallowRef("");
const tcpipSerial = shallowRef("");
const tcpipPort = shallowRef("5555");

const devices = computed(() => props.status?.devices ?? []);
const networkDevices = computed(() => devices.value.filter((device) => device.network));
const usbDevices = computed(() =>
  devices.value.filter(
    (device) => !device.network && !isLocalEmulator(device) && device.state === "device",
  ),
);
const mdnsServices = computed(() => props.status?.mdnsServices ?? []);
const connectedDevices = computed(() =>
  devices.value.filter((device) => device.state === "device"),
);
const statusLabel = computed(() => {
  if (props.busyAction) return actionLabel(props.busyAction);
  if (!props.status) return "正在检测";
  if (!props.status.available) return "未找到 ADB";
  if (props.status.error) return "需要处理";
  if (connectedDevices.value.length) return `${connectedDevices.value.length} 台在线`;
  return "ADB 就绪";
});
const statusTone = computed(() => {
  if (!props.status || props.busy) return "pending";
  if (!props.status.available || props.status.error) return "error";
  if (connectedDevices.value.length) return "ok";
  return "idle";
});
const canPair = computed(() => {
  const port = Number(pairingPort.value);
  return (
    pairHost.value.trim().length > 0 &&
    Number.isInteger(port) &&
    port > 0 &&
    port <= 65535 &&
    /^\d{6}$/.test(pairingCode.value)
  );
});
const canConnect = computed(() => isNetworkEndpoint(connectAddress.value));
const qrImageUrl = computed(() =>
  props.qrSession
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(props.qrSession.qrSvg)}`
    : "",
);
const qrStateLabel = computed(() => {
  if (props.qrState === "waiting") return "等待手机扫描二维码";
  if (props.qrState === "pairing") return "已发现手机，正在完成配对";
  if (props.qrState === "paired") return "扫码配对成功";
  if (props.qrState === "expired") return "二维码已过期";
  if (props.qrState === "error") return "扫码配对失败";
  return "用手机扫描二维码完成配对";
});
const qrStateTone = computed(() => {
  if (props.qrState === "paired") return "ok";
  if (props.qrState === "error" || props.qrState === "expired") return "error";
  if (props.qrState === "pairing") return "pending";
  return "idle";
});
const actionText = computed(() => {
  if (props.busyAction === "pair") return "正在配对并查找连接端口…";
  if (props.busyAction === "qr_start") return "正在生成扫码配对二维码…";
  if (props.busyAction === "qr_pair") return "手机已扫码，正在完成无线配对…";
  if (props.busyAction === "connect") return "正在建立 ADB 连接…";
  if (props.busyAction === "disconnect") return "正在断开 ADB 连接…";
  if (props.busyAction === "restart") return "正在重启 ADB 服务…";
  if (props.busyAction === "tcpip") return "正在启用 USB TCP/IP…";
  if (props.busyAction === "refresh") return "正在刷新 ADB 状态…";
  return connectedDevices.value.length ? "无线调试通道已建立" : "等待设备进入调试状态";
});

watch(
  () => props.initialAddress,
  (value) => {
    if (!isNetworkEndpoint(value)) return;
    connectAddress.value = value;
    if (!pairHost.value) pairHost.value = adbEndpointHost(value);
  },
  { immediate: true },
);

watch(
  () => props.status?.devices.map((device) => `${device.serial}:${device.state}`).join("|"),
  () => {
    const preferred = networkDevices.value.find((device) => device.state === "device");
    if (!connectAddress.value && preferred) {
      connectAddress.value = preferred.serial;
      if (!pairHost.value) pairHost.value = adbEndpointHost(preferred.serial);
    }
    if (!tcpipSerial.value && usbDevices.value[0]) {
      tcpipSerial.value = usbDevices.value[0].serial;
    }
  },
  { immediate: true },
);

watch(connectAddress, (value) => {
  const host = adbEndpointHost(value);
  if (host && !pairHost.value) pairHost.value = host;
});

onMounted(async () => {
  dialog.value?.showModal();
  emit("refresh");
  await nextTick();
  dialog.value
    ?.querySelector<HTMLButtonElement>("[data-dialog-close]")
    ?.focus();
});

onBeforeUnmount(() => {
  if (dialog.value?.open) dialog.value.close();
});

function requestClose() {
  if (props.busy) return;
  if (dialog.value?.open) dialog.value.close();
  emit("close");
}

function handleBackdropClick(event: MouseEvent) {
  if (event.target !== event.currentTarget) return;
  const panel = (event.currentTarget as HTMLDialogElement).querySelector<HTMLElement>(
    ".adb-panel",
  );
  if (!panel) return;
  const rect = panel.getBoundingClientRect();
  const outside =
    event.clientX < rect.left ||
    event.clientX > rect.right ||
    event.clientY < rect.top ||
    event.clientY > rect.bottom;
  if (outside) requestClose();
}

function submitPair() {
  if (!canPair.value || props.busy) return;
  emit("pair", {
    host: pairHost.value.trim(),
    pairingPort: Number(pairingPort.value),
    pairingCode: pairingCode.value,
  });
  pairingCode.value = "";
}

function submitConnect() {
  if (!canConnect.value || props.busy) return;
  emit("connect", connectAddress.value.trim());
}

function disconnect(address: string) {
  if (!props.busy) emit("disconnect", address);
}

function connectTo(address: string) {
  connectAddress.value = address;
  if (!props.busy) emit("connect", address);
}

function useDevice(serial: string) {
  emit("useDevice", serial);
}

function fillPairingService(service: AdbMdnsService) {
  const endpoint = parseAdbEndpoint(service.address);
  if (!endpoint) return;
  pairHost.value = endpoint.host;
  pairingPort.value = String(endpoint.port);
}

function submitTcpip() {
  const port = Number(tcpipPort.value);
  if (
    props.busy ||
    !tcpipSerial.value ||
    !Number.isInteger(port) ||
    port <= 0 ||
    port > 65535
  ) {
    return;
  }
  emit("tcpip", tcpipSerial.value, port);
}

function actionLabel(action: string): string {
  if (action === "refresh") return "刷新中";
  if (action === "pair") return "配对中";
  if (action === "qr_start") return "生成中";
  if (action === "qr_pair") return "扫码配对中";
  if (action === "connect") return "连接中";
  if (action === "disconnect") return "断开中";
  if (action === "restart") return "重启中";
  if (action === "tcpip") return "切换中";
  return "处理中";
}

function transportLabel(device: AdbDevice): string {
  if (device.network) return "Wi-Fi";
  if (isLocalEmulator(device)) return "LOCAL";
  return "USB";
}

function isLocalEmulator(device: AdbDevice): boolean {
  return device.serial.startsWith("emulator-") || device.serial.startsWith("localhost:");
}

function deviceStateLabel(state: string): string {
  if (state === "device") return "在线";
  if (state === "offline") return "离线";
  if (state === "unauthorized") return "待授权";
  if (state === "connecting") return "连接中";
  if (state === "no permissions") return "无权限";
  return state;
}

function serviceLabel(service: AdbMdnsService): string {
  if (service.kind === "connect") return "连接端口";
  if (service.kind === "pairing") return "配对端口";
  return "mDNS 服务";
}
</script>

<template>
  <Teleport to="body">
    <dialog
      ref="dialog"
      class="adb-dialog"
      aria-labelledby="adb-dialog-title"
      @cancel.prevent="requestClose"
      @click="handleBackdropClick"
    >
      <h2 id="adb-dialog-title" class="visually-hidden">ADB 无线调试</h2>
      <section class="adb-panel" :aria-busy="busy">
        <header class="adb-header">
          <div class="title-block">
            <span class="eyebrow">ADB REMOTE</span>
            <div class="title-line">
              <strong>无线调试</strong>
              <span class="status-chip" :class="statusTone">{{ statusLabel }}</span>
            </div>
            <small v-if="status?.available" :title="status.adbPath || ''">
              {{ status.version ? `ADB ${status.version}` : "ADB 已找到" }} · {{ projectName }}
            </small>
            <small v-else>{{ projectName }}</small>
          </div>
          <div class="header-actions">
            <button type="button" :disabled="busy" @click="emit('refresh')">刷新</button>
            <button
              type="button"
              class="icon-button"
              data-dialog-close
              aria-label="关闭 ADB 无线调试"
              title="关闭"
              :disabled="busy"
              @click="requestClose"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M4 4l8 8M12 4l-8 8" />
              </svg>
            </button>
          </div>
        </header>

        <div class="adb-body">
          <div v-if="error" class="alert" role="alert">
            <strong>ADB 操作需要处理</strong>
            <p>{{ error }}</p>
            <div class="alert-actions">
              <button type="button" :disabled="busy || !status?.available" @click="emit('restart')">
                重启 ADB 服务
              </button>
              <button type="button" :disabled="busy" @click="emit('refresh')">重新检测</button>
            </div>
          </div>
          <div v-else-if="message" class="notice" aria-live="polite">
            <span aria-hidden="true"></span>
            <p>{{ message }}</p>
          </div>

          <section class="panel-section devices-section">
            <header class="section-head">
              <div>
                <strong>ADB 设备</strong>
                <span>USB 与无线调试目标</span>
              </div>
              <span class="count">{{ devices.length }}</span>
            </header>

            <div v-if="!status" class="empty-state compact">
              <strong>正在读取 ADB</strong>
              <p>检测 Android SDK Platform-Tools、已连接设备和 mDNS 服务。</p>
            </div>
            <div v-else-if="!status.available" class="empty-state compact">
              <strong>未找到 adb</strong>
              <p>
                安装 Android SDK Platform-Tools，并配置
                <code>ANDROID_HOME</code>、<code>ANDROID_SDK_ROOT</code> 或工程的
                <code>android/local.properties</code>。
              </p>
            </div>
            <div v-else-if="!devices.length" class="empty-state compact">
              <strong>当前没有 ADB 设备</strong>
              <p>用 USB 连接手机，或在下方通过配对码接入 Android 11+ 无线调试。</p>
            </div>
            <div v-else class="device-list">
              <article
                v-for="device in devices"
                :key="device.serial"
                class="device-row"
                :class="{ offline: device.state !== 'device' }"
              >
                <span class="transport-badge" :class="{ wireless: device.network }">
                  {{ transportLabel(device) }}
                </span>
                <div class="device-copy">
                  <strong :title="device.model || device.serial">
                    {{ adbDeviceLabel(device) }}
                  </strong>
                  <small :title="device.serial">{{ device.serial }}</small>
                </div>
                <span class="device-state" :class="device.state.replaceAll(' ', '-')">
                  {{ deviceStateLabel(device.state) }}
                </span>
                <div class="device-actions">
                  <button
                    v-if="device.state === 'device'"
                    type="button"
                    :disabled="busy"
                    @click="useDevice(device.serial)"
                  >
                    用于 Flutter
                  </button>
                  <button
                    v-if="device.network && device.state === 'device'"
                    type="button"
                    class="quiet"
                    :disabled="busy"
                    @click="disconnect(device.serial)"
                  >
                    断开
                  </button>
                </div>
              </article>
            </div>
          </section>

          <section class="panel-section qr-section">
            <header class="section-head">
              <div>
                <strong>扫码配对</strong>
                <span>Android 11+ 官方无线调试二维码</span>
              </div>
              <span class="recommended">推荐</span>
              <button
                v-if="qrSession"
                type="button"
                :disabled="busy"
                @click="emit('startQr')"
              >
                重新生成
              </button>
            </header>

            <div v-if="qrSession" class="qr-body">
              <div class="qr-frame" :class="qrStateTone">
                <img :src="qrImageUrl" alt="ADB 无线调试配对二维码" />
                <div v-if="qrState === 'paired'" class="qr-overlay">已使用</div>
                <div v-else-if="qrState === 'expired'" class="qr-overlay">已过期</div>
                <div v-else-if="qrState === 'error'" class="qr-overlay">需重试</div>
              </div>
              <div class="qr-copy">
                <div class="qr-status" :class="qrStateTone">
                  <span aria-hidden="true"></span>
                  <strong>{{ qrStateLabel }}</strong>
                </div>
                <p>手机：设置 → 开发者选项 → 无线调试 → 使用二维码配对设备</p>
                <small v-if="qrState === 'waiting'">
                  二维码约 2 分钟有效。请确保手机和电脑处于同一局域网。
                </small>
                <small v-else-if="qrState === 'pairing'">
                  已发现 {{ qrService?.address || "手机配对服务" }}，正在验证一次性密钥。
                </small>
                <small v-else-if="qrState === 'paired'">
                  无线调试已连接，Flutter 设备列表会自动刷新并选中该真机。
                </small>
                <small v-else-if="qrState === 'expired'">
                  请重新生成二维码，再使用手机重新扫描。
                </small>
                <small v-else-if="qrState === 'error'">
                  请检查配对端口、局域网连接和 ADB mDNS 状态后重试。
                </small>
                <button
                  v-if="['paired', 'expired', 'error'].includes(qrState)"
                  type="button"
                  class="primary"
                  :disabled="busy"
                  @click="emit('startQr')"
                >
                  生成新二维码
                </button>
              </div>
            </div>

            <div v-else class="qr-empty">
              <span class="qr-placeholder" aria-hidden="true">QR</span>
              <div>
                <strong>用手机直接扫码配对</strong>
                <p>无需手动输入配对端口和配对码，生成后使用 Android 无线调试扫描。</p>
              </div>
              <button type="button" class="primary" :disabled="busy" @click="emit('startQr')">
                {{ busyAction === "qr_start" ? "生成中" : "生成二维码" }}
              </button>
            </div>
          </section>

          <div class="forms-grid">
            <form class="panel-section form-section" @submit.prevent="submitConnect">
              <header class="section-head">
                <div>
                  <strong>连接无线设备</strong>
                  <span>已配对或传统 TCP/IP 地址</span>
                </div>
              </header>
              <label class="field">
                <span>IP 地址与端口</span>
                <input
                  v-model="connectAddress"
                  placeholder="192.168.1.32:40283"
                  inputmode="url"
                  autocomplete="off"
                  spellcheck="false"
                />
                <small>配对端口不能用于连接；这里填“无线调试”主页面的连接端口。</small>
              </label>
              <div class="form-actions">
                <button type="submit" class="primary" :disabled="busy || !canConnect">
                  {{ busyAction === "connect" ? "连接中" : "连接" }}
                </button>
                <button
                  type="button"
                  :disabled="busy || !canConnect"
                  @click="disconnect(connectAddress.trim())"
                >
                  断开
                </button>
              </div>
            </form>

            <form class="panel-section form-section" @submit.prevent="submitPair">
              <header class="section-head">
                <div>
                  <strong>配对 Android 11+</strong>
                  <span>手机“使用配对码配对设备”</span>
                </div>
              </header>
              <div class="pair-grid">
                <label class="field host-field">
                  <span>手机 IP</span>
                  <input
                    v-model="pairHost"
                    placeholder="192.168.1.32"
                    inputmode="url"
                    autocomplete="off"
                    spellcheck="false"
                  />
                </label>
                <label class="field">
                  <span>配对端口</span>
                  <input
                    v-model="pairingPort"
                    type="number"
                    min="1"
                    max="65535"
                    placeholder="44771"
                    inputmode="numeric"
                    autocomplete="off"
                    spellcheck="false"
                  />
                </label>
                <label class="field code-field">
                  <span>6 位配对码</span>
                  <input
                    v-model="pairingCode"
                    type="password"
                    placeholder="189541"
                    inputmode="numeric"
                    maxlength="6"
                    autocomplete="one-time-code"
                  />
                </label>
              </div>
              <div class="form-actions">
                <button type="submit" class="primary" :disabled="busy || !canPair">
                  {{ busyAction === "pair" ? "配对中" : "配对并连接" }}
                </button>
              </div>
              <small class="security-note">配对码只用于本次操作，不会保存。</small>
            </form>
          </div>

          <section v-if="mdnsServices.length" class="panel-section mdns-section">
            <header class="section-head">
              <div>
                <strong>ADB mDNS 发现</strong>
                <span>配对成功后自动使用同 IP 的连接端口</span>
              </div>
              <span class="count">{{ mdnsServices.length }}</span>
            </header>
            <div class="service-list">
              <div v-for="service in mdnsServices" :key="service.name + service.address" class="service-row">
                <span class="service-kind">{{ serviceLabel(service) }}</span>
                <code>{{ service.address }}</code>
                <button
                  v-if="service.kind === 'connect'"
                  type="button"
                  :disabled="busy"
                  @click="connectTo(service.address)"
                >
                  连接
                </button>
                <button
                  v-else-if="service.kind === 'pairing'"
                  type="button"
                  :disabled="busy"
                  @click="fillPairingService(service)"
                >
                  填入端口
                </button>
              </div>
            </div>
          </section>

          <details class="panel-section legacy-section">
            <summary>
              <div>
                <strong>USB 兼容模式</strong>
                <span>Android 10 及更早设备可切换为 TCP 5555</span>
              </div>
              <span>展开</span>
            </summary>
            <div class="legacy-body">
              <label class="field">
                <span>USB 设备</span>
                <select v-model="tcpipSerial" :disabled="busy || !usbDevices.length">
                  <option value="" disabled>请选择已授权的 USB 设备</option>
                  <option v-for="device in usbDevices" :key="device.serial" :value="device.serial">
                    {{ adbDeviceLabel(device) }} · {{ device.serial }}
                  </option>
                </select>
              </label>
              <label class="field port-field">
                <span>TCP 端口</span>
                <input
                  v-model="tcpipPort"
                  type="number"
                  min="1"
                  max="65535"
                  inputmode="numeric"
                  autocomplete="off"
                  spellcheck="false"
                />
              </label>
              <button
                type="button"
                :disabled="busy || !tcpipSerial || Number(tcpipPort) <= 0"
                @click="submitTcpip"
              >
                启用 TCP/IP
              </button>
              <p>
                执行后仍需在上方填写手机局域网 IP 与该端口。该方式通常在手机重启后失效。
              </p>
            </div>
          </details>

          <details v-if="output" class="panel-section output-section">
            <summary>
              <strong>最近一次 ADB 输出</strong>
              <span>展开</span>
            </summary>
            <pre>{{ output }}</pre>
          </details>
        </div>

        <footer class="adb-footer">
          <span>{{ actionText }}</span>
          <span>推荐扫码配对；配对完成后自动刷新并选中 Flutter 设备。</span>
        </footer>
      </section>
    </dialog>
  </Teleport>
</template>

<style scoped>
.adb-dialog {
  position: fixed;
  inset: 0;
  width: 100vw;
  height: 100vh;
  max-width: none;
  max-height: none;
  box-sizing: border-box;
  display: flex;
  justify-content: flex-end;
  margin: 0;
  padding: 12px;
  overflow: hidden;
  color: var(--kt-text);
  background: transparent;
  border: 0;
}

.adb-dialog[open] {
  animation: adb-dialog-in 160ms ease-out;
}

.adb-dialog::backdrop {
  background: color-mix(in srgb, var(--kt-board-bg) 72%, transparent);
}

.adb-panel {
  width: min(800px, 100%);
  height: 100%;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-board);
}

.adb-header {
  min-height: 64px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--kt-border);
}

.title-block {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.eyebrow {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.08em;
}

.title-line {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
}

.title-line strong {
  font-size: var(--kt-fs-lg);
}

.title-block small {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.status-chip {
  padding: 2px 7px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.status-chip.ok {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 44%, var(--kt-border));
}

.status-chip.error {
  color: var(--kt-danger);
  border-color: color-mix(in srgb, var(--kt-danger) 44%, var(--kt-border));
}

.status-chip.pending {
  color: var(--kt-warning);
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

button,
input,
select {
  font: inherit;
}

button {
  min-height: 32px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

button:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

button.primary {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-weight: 650;
}

button.quiet {
  color: var(--kt-text-muted);
  background: transparent;
}

button:disabled {
  cursor: default;
  opacity: 0.42;
}

.icon-button {
  width: 32px;
  padding: 0;
  display: grid;
  place-items: center;
}

.icon-button svg {
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-linecap: round;
  stroke-width: 1.5;
}

.adb-body {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 10px;
  overflow: auto;
}

.alert,
.notice {
  flex: 0 0 auto;
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 9px 11px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
  line-height: 1.5;
}

.alert {
  flex-direction: column;
  color: var(--kt-text-dim);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
}

.alert strong {
  color: var(--kt-danger);
}

.alert p,
.notice p {
  margin: 0;
  white-space: pre-wrap;
}

.alert-actions {
  display: flex;
  gap: 6px;
}

.notice {
  color: var(--kt-text-dim);
  background: color-mix(in srgb, var(--kt-accent) 6%, var(--kt-surface));
}

.notice > span {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  margin-top: 6px;
  background: var(--kt-accent);
  border-radius: 50%;
}

.panel-section {
  flex: 0 0 auto;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.section-head {
  min-height: 39px;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--kt-border);
}

.section-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 7px;
}

.section-head strong {
  font-size: var(--kt-fs-sm);
}

.section-head span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.count {
  min-width: 22px;
  padding: 1px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  text-align: center;
}

.empty-state {
  padding: 14px;
}

.empty-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.empty-state p {
  margin: 5px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
}

.empty-state code {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
}

.device-list {
  display: flex;
  flex-direction: column;
}

.device-row {
  min-height: 50px;
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 9px;
  padding: 7px 10px;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 72%, transparent);
}

.device-row:last-child {
  border-bottom: 0;
}

.device-row.offline {
  opacity: 0.7;
}

.transport-badge {
  padding: 3px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-align: center;
}

.transport-badge.wireless {
  color: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 36%, var(--kt-border));
}

.device-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.device-copy strong,
.device-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.device-copy strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.device-copy small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.device-state {
  padding: 2px 6px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
}

.device-state.device {
  color: var(--kt-success);
}

.device-state.unauthorized,
.device-state.offline {
  color: var(--kt-warning);
}

.device-actions {
  display: flex;
  gap: 5px;
}

.device-actions button {
  min-height: 28px;
  padding: 0 7px;
  font-size: var(--kt-fs-xs);
}

.recommended {
  padding: 1px 7px;
  color: var(--kt-success);
  background: color-mix(in srgb, var(--kt-success) 9%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-success) 34%, var(--kt-border));
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  font-weight: 650;
}

.qr-body {
  display: grid;
  grid-template-columns: 190px minmax(0, 1fr);
  align-items: center;
  gap: 16px;
  padding: 12px;
}

.qr-frame {
  position: relative;
  width: 190px;
  aspect-ratio: 1;
  box-sizing: border-box;
  padding: 8px;
  overflow: hidden;
  background: #ffffff;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.qr-frame.ok {
  border-color: color-mix(in srgb, var(--kt-success) 58%, var(--kt-border));
}

.qr-frame.error {
  border-color: color-mix(in srgb, var(--kt-danger) 58%, var(--kt-border));
}

.qr-frame img {
  width: 100%;
  height: 100%;
  display: block;
  image-rendering: pixelated;
}

.qr-overlay {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: #ffffff;
  background: rgba(12, 15, 17, 0.72);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.qr-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 7px;
}

.qr-status {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-dim);
}

.qr-status > span {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  background: var(--kt-text-muted);
  border-radius: 50%;
}

.qr-status.pending > span {
  background: var(--kt-warning);
}

.qr-status.ok > span {
  background: var(--kt-success);
}

.qr-status.error > span {
  background: var(--kt-danger);
}

.qr-copy p,
.qr-empty p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.qr-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.qr-copy button {
  margin-top: 2px;
}

.qr-empty {
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr) auto;
  align-items: center;
  gap: 12px;
  padding: 12px;
}

.qr-placeholder {
  width: 52px;
  height: 52px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.qr-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.forms-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 9px;
}

.form-section {
  min-width: 0;
  padding-bottom: 10px;
}

.form-section .field,
.security-note {
  margin: 9px 10px 0;
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field input,
.field select {
  min-width: 0;
  height: 34px;
  box-sizing: border-box;
  padding: 0 9px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
}

.field small,
.security-note {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.pair-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 96px;
  gap: 8px;
  padding: 9px 10px 0;
}

.pair-grid .field {
  margin: 0;
}

.code-field {
  grid-column: 1 / -1;
}

.form-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 9px 10px 0;
}

.security-note {
  display: block;
}

.service-list {
  display: flex;
  flex-direction: column;
}

.service-row {
  min-height: 36px;
  display: grid;
  grid-template-columns: 76px minmax(0, 1fr) auto;
  align-items: center;
  gap: 8px;
  padding: 5px 9px;
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 72%, transparent);
}

.service-row:last-child {
  border-bottom: 0;
}

.service-kind {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.service-row code {
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.service-row button {
  min-height: 27px;
  padding: 0 7px;
  font-size: var(--kt-fs-xs);
}

.legacy-section summary,
.output-section summary {
  min-height: 40px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  cursor: pointer;
  list-style: none;
}

.legacy-section summary::-webkit-details-marker,
.output-section summary::-webkit-details-marker {
  display: none;
}

.legacy-section summary > div {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.legacy-section summary strong,
.output-section summary strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.legacy-section summary span,
.output-section summary span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.legacy-section summary > span,
.output-section summary > span {
  margin-left: auto;
}

.legacy-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 100px auto;
  align-items: end;
  gap: 8px;
  padding: 9px 10px 10px;
  border-top: 1px solid var(--kt-border);
}

.legacy-body p {
  grid-column: 1 / -1;
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.output-section pre {
  max-height: 180px;
  margin: 0;
  padding: 9px 10px;
  overflow: auto;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border-top: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  white-space: pre-wrap;
}

.adb-footer {
  min-height: 31px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 12px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.adb-footer span:first-child {
  flex: 1;
}

.visually-hidden {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
summary:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@keyframes adb-dialog-in {
  from {
    opacity: 0;
    transform: translateX(12px);
  }

  to {
    opacity: 1;
    transform: translateX(0);
  }
}

@media (max-width: 900px) {
  .recommended {
  padding: 1px 7px;
  color: var(--kt-success);
  background: color-mix(in srgb, var(--kt-success) 9%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--kt-success) 34%, var(--kt-border));
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  font-weight: 650;
}

.qr-body {
  display: grid;
  grid-template-columns: 190px minmax(0, 1fr);
  align-items: center;
  gap: 16px;
  padding: 12px;
}

.qr-frame {
  position: relative;
  width: 190px;
  aspect-ratio: 1;
  box-sizing: border-box;
  padding: 8px;
  overflow: hidden;
  background: #ffffff;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.qr-frame.ok {
  border-color: color-mix(in srgb, var(--kt-success) 58%, var(--kt-border));
}

.qr-frame.error {
  border-color: color-mix(in srgb, var(--kt-danger) 58%, var(--kt-border));
}

.qr-frame img {
  width: 100%;
  height: 100%;
  display: block;
  image-rendering: pixelated;
}

.qr-overlay {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: #ffffff;
  background: rgba(12, 15, 17, 0.72);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.qr-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 7px;
}

.qr-status {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--kt-text-dim);
}

.qr-status > span {
  width: 8px;
  height: 8px;
  flex: 0 0 auto;
  background: var(--kt-text-muted);
  border-radius: 50%;
}

.qr-status.pending > span {
  background: var(--kt-warning);
}

.qr-status.ok > span {
  background: var(--kt-success);
}

.qr-status.error > span {
  background: var(--kt-danger);
}

.qr-copy p,
.qr-empty p {
  margin: 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.qr-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.qr-copy button {
  margin-top: 2px;
}

.qr-empty {
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr) auto;
  align-items: center;
  gap: 12px;
  padding: 12px;
}

.qr-placeholder {
  width: 52px;
  height: 52px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 700;
}

.qr-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.forms-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .device-row {
    grid-template-columns: 52px minmax(0, 1fr) auto;
  }

  .device-actions {
    grid-column: 2 / -1;
    justify-content: flex-end;
  }
}

@media (max-height: 760px) {
  .adb-dialog {
    padding: 8px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .adb-dialog[open] {
    animation: none;
  }
}
</style>