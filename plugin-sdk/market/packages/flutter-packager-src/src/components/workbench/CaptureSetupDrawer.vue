<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import {
  DEBUG_DART_PROXY_TEMPLATE,
  DEBUG_NSC_XML_TEMPLATE,
} from "../../lib/captureFormatting";
import type {
  CaptureCaInfo,
  CaptureDeviceItem,
  CaptureDeviceProbe,
  CaptureDirtyDevice,
  CaptureProjectHooks,
  FlutterProject,
} from "../../types";

export type CaptureDrawerSection = "engine" | "cert" | "device" | "hooks";

const props = defineProps<{
  port: number;
  running: boolean;
  caInfo: CaptureCaInfo | null;
  certBusy: boolean;
  certMessage: string;
  devices: CaptureDeviceItem[];
  selectedSerial: string;
  probe: CaptureDeviceProbe | null;
  probing: boolean;
  dirtyDevices: CaptureDirtyDevice[];
  diagPath: string;
  diagContent: string;
  projects: FlutterProject[];
  projectHooks: CaptureProjectHooks | null;
  initialSection: CaptureDrawerSection;
}>();

const emit = defineEmits<{
  close: [];
  updatePort: [port: number];
  loadCert: [regenerate: boolean];
  pushCert: [installSystem: boolean];
  probeDevice: [];
  cleanupDevice: [serial?: string];
  loadDiagLog: [];
  checkProjectHooks: [projectPath: string];
  copyText: [text: string, label: string];
}>();

const dialog = useTemplateRef<HTMLDialogElement>("dialog");
const portDraft = shallowRef(String(props.port));
const selectedProjectPath = shallowRef("");
const showDiag = shallowRef(false);
const confirmRegenerate = shallowRef(false);

watch(
  () => props.port,
  (val) => {
    portDraft.value = String(val);
  },
);

watch(selectedProjectPath, (path) => {
  emit("checkProjectHooks", path);
});

function applyPort(): void {
  const num = Number(portDraft.value);
  if (!Number.isFinite(num) || num < 1024 || num > 65535) return;
  emit("updatePort", Math.trunc(num));
}

function handleRegenerate(): void {
  if (!confirmRegenerate.value) {
    confirmRegenerate.value = true;
    return;
  }
  confirmRegenerate.value = false;
  emit("loadCert", true);
}

function toggleDiag(): void {
  showDiag.value = !showDiag.value;
  if (showDiag.value) emit("loadDiagLog");
}

function handleKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    emit("close");
  }
}

onMounted(() => {
  const el = dialog.value;
  if (el && !el.open) el.showModal();
  window.addEventListener("keydown", handleKeydown, true);
  if (!props.caInfo) emit("loadCert", false);
  const firstApp = props.projects.find((p) => p.kind === "app");
  if (firstApp) selectedProjectPath.value = firstApp.path;
  void nextTick(() => {
    const target = el?.querySelector<HTMLElement>(`[data-section="${props.initialSection}"]`);
    target?.scrollIntoView({ block: "nearest" });
  });
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown, true);
  const el = dialog.value;
  if (el?.open) el.close();
});
</script>

<template>
  <dialog
    ref="dialog"
    class="capture-drawer"
    aria-label="抓包环境与接入配置"
    @cancel.prevent="emit('close')"
    @click.self="emit('close')"
  >
    <div class="drawer-shell">
      <header class="drawer-header">
        <div>
          <h2>抓包环境与接入配置</h2>
          <p>纯 Rust hudsucker 引擎 · 本地 CA 与证书数据仅保存在系统用户目录</p>
        </div>
        <button type="button" class="icon-close" aria-label="关闭" @click="emit('close')">
          ×
        </button>
      </header>

      <div class="drawer-body">
        <!-- 1. 本机引擎 -->
        <section class="drawer-card" data-section="engine">
          <div class="card-head">
            <h3>1. 本机抓包引擎（hudsucker）</h3>
            <span class="chip" :class="running ? 'ok' : 'muted'">
              {{ running ? `运行中 :${port}` : "未启动" }}
            </span>
          </div>
          <div class="field-row">
            <label for="capture-port-input">本地代理端口</label>
            <input
              id="capture-port-input"
              v-model="portDraft"
              type="number"
              min="1024"
              max="65535"
              :disabled="running"
              @blur="applyPort"
              @keydown.enter="applyPort"
            />
            <button type="button" :disabled="running" @click="applyPort">应用</button>
            <span class="field-hint">透明桥端口自动为 {{ Math.min(65535, Number(portDraft || port) + 1) }}</span>
          </div>
          <p class="card-note">
            记录上限 5,000 条（FIFO 淘汰），单方向 Body 最多保留 2 MB（超出保留前 256 KB）；未开启抓包时不监听任何端口。
          </p>
        </section>

        <!-- 2. CA 证书 -->
        <section class="drawer-card" data-section="cert">
          <div class="card-head">
            <h3>2. CA 证书（HTTPS 解密）</h3>
            <span class="chip" :class="caInfo ? 'ok' : 'muted'">
              {{ caInfo ? `Hash: ${caInfo.hash}` : "未生成" }}
            </span>
          </div>

          <dl v-if="caInfo" class="meta-grid">
            <div>
              <dt>Subject</dt>
              <dd>{{ caInfo.subject }}</dd>
            </div>
            <div>
              <dt>有效期至</dt>
              <dd>{{ caInfo.notAfter }}</dd>
            </div>
            <div>
              <dt>SHA-1 指纹</dt>
              <dd class="mono">{{ caInfo.sha1 }}</dd>
            </div>
            <div>
              <dt>DER 文件</dt>
              <dd class="mono">{{ caInfo.cerPath }}</dd>
            </div>
          </dl>

          <div class="button-row">
            <button
              type="button"
              :disabled="certBusy || !selectedSerial"
              @click="emit('pushCert', false)"
            >
              推送用户证书到手机
            </button>
            <button
              type="button"
              class="primary-soft"
              :disabled="certBusy || !selectedSerial"
              @click="emit('pushCert', true)"
            >
              安装系统证书（Root）
            </button>
            <button
              v-if="caInfo"
              type="button"
              @click="emit('copyText', caInfo.cerPath, '已复制 .cer 证书路径')"
            >
              复制证书路径
            </button>
            <button
              type="button"
              class="danger-soft"
              :disabled="certBusy || running"
              @click="handleRegenerate"
            >
              {{ confirmRegenerate ? "确认重新生成 CA" : "重新生成 CA" }}
            </button>
          </div>
          <p v-if="certMessage" class="inline-feedback">{{ certMessage }}</p>
          <p class="card-note">
            未 Root 手机点击「推送用户证书到手机」后，需在手机「设置 → 安全 → 加密与凭据 → 安装证书 → CA 证书」手动选择
            <code>/sdcard/Download/kitova-ca.cer</code>。
          </p>
        </section>

        <!-- 3. 设备权限与异常残留 -->
        <section class="drawer-card" data-section="device">
          <div class="card-head">
            <h3>3. 设备权限与异常残留清理</h3>
            <span class="chip" :class="dirtyDevices.length ? 'warn' : 'ok'">
              {{ dirtyDevices.length ? `${dirtyDevices.length} 台有残留` : "无代理残留" }}
            </span>
          </div>

          <dl v-if="probe" class="meta-grid">
            <div>
              <dt>当前设备</dt>
              <dd>{{ probe.brand }} {{ probe.model }} · Android {{ probe.release }} (API {{ probe.sdk }})</dd>
            </div>
            <div>
              <dt>Root 权限</dt>
              <dd>{{ probe.rootMode ? `已获取（${probe.rootMode}）` : "未获取" }}</dd>
            </div>
            <div>
              <dt>系统证书</dt>
              <dd>
                {{ probe.hasSystemCert ? "已安装" : "未安装" }}
                {{ probe.hasApexCacerts ? "（APEX）" : "（Legacy）" }}
              </dd>
            </div>
            <div>
              <dt>当前代理 / 规则</dt>
              <dd class="mono">
                {{ probe.currentProxy || "无代理" }} ·
                {{ probe.hasTransparentChain ? "存在 iptables 链" : "无 iptables 链" }} ·
                reverse: {{ probe.activeReverses.length ? probe.activeReverses.join(", ") : "无" }}
              </dd>
            </div>
          </dl>
          <p v-else class="card-note">请先在抓包主界面选择一台在线 Android 设备。</p>

          <div class="button-row">
            <button type="button" :disabled="probing || !selectedSerial" @click="emit('probeDevice')">
              {{ probing ? "探测中…" : "重新探测" }}
            </button>
            <button
              type="button"
              class="warn-btn"
              :disabled="!selectedSerial && !dirtyDevices.length"
              @click="emit('cleanupDevice', selectedSerial || dirtyDevices[0]?.serial)"
            >
              一键恢复设备网络
            </button>
            <button type="button" @click="toggleDiag">
              {{ showDiag ? "隐藏证书诊断日志" : "查看证书诊断日志" }}
            </button>
          </div>

          <div v-if="dirtyDevices.length" class="dirty-list">
            <div v-for="item in dirtyDevices" :key="item.serial" class="dirty-item">
              <span>{{ item.serial }} · 代理 :{{ item.proxyPort }}</span>
              <button type="button" @click="emit('cleanupDevice', item.serial)">恢复此设备</button>
            </div>
          </div>

          <div v-if="showDiag" class="diag-box">
            <div class="diag-head">
              <code>{{ diagPath || "cert-install.log" }}</code>
              <button type="button" @click="emit('loadDiagLog')">刷新</button>
            </div>
            <pre>{{ diagContent || "暂无证书安装诊断记录。" }}</pre>
          </div>
        </section>

        <!-- 4. 自家 Flutter Debug 接入助手（可选） -->
        <section class="drawer-card" data-section="hooks">
          <div class="card-head">
            <h3>4. 自家 Flutter Debug 接入助手（可选）</h3>
            <span class="chip muted">仅未 Root 真机抓 HTTPS 需要</span>
          </div>
          <div class="field-row">
            <label for="hook-project-select">检测工程</label>
            <select id="hook-project-select" v-model="selectedProjectPath">
              <option value="">不关联工程</option>
              <option
                v-for="proj in projects.filter((p) => p.kind === 'app')"
                :key="proj.path"
                :value="proj.path"
              >
                {{ proj.name }}
              </option>
            </select>
          </div>

          <ul v-if="projectHooks" class="hook-list">
            <li :class="{ done: projectHooks.hasNetworkSecurityConfig }">
              {{ projectHooks.hasNetworkSecurityConfig ? "☑" : "☐" }}
              <code>android/app/src/debug/res/xml/network_security_config.xml</code>（允许用户 CA）
            </li>
            <li :class="{ done: projectHooks.hasDebugManifestAttr }">
              {{ projectHooks.hasDebugManifestAttr ? "☑" : "☐" }}
              <code>android/app/src/debug/AndroidManifest.xml</code> 引用 <code>networkSecurityConfig</code>
            </li>
            <li :class="{ done: projectHooks.hasDartProxyHook }">
              {{ projectHooks.hasDartProxyHook ? "☑" : "☐" }}
              <code>lib/main.dart</code> Debug <code>HttpOverrides</code> 代理注入
            </li>
          </ul>

          <div class="button-row">
            <button
              type="button"
              @click="emit('copyText', DEBUG_NSC_XML_TEMPLATE, '已复制 Debug network_security_config.xml 模板')"
            >
              复制 XML 模板
            </button>
            <button
              type="button"
              @click="emit('copyText', DEBUG_DART_PROXY_TEMPLATE, '已复制 Debug HttpOverrides Dart 模板')"
            >
              复制 Dart 模板
            </button>
          </div>
          <p class="card-note">
            配置完成后，仅在 Debug 启动参数追加 <code>--dart-define=KITOVA_HTTP_PROXY=127.0.0.1:{{ port }}</code>，Release 构建不受影响。
          </p>
        </section>
      </div>
    </div>
  </dialog>
</template>

<style scoped>
.capture-drawer {
  width: min(740px, calc(100vw - 32px));
  max-height: calc(100vh - 48px);
  padding: 0;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
}

.capture-drawer::backdrop {
  background: rgba(15, 23, 42, 0.42);
}

.drawer-shell {
  max-height: calc(100vh - 50px);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.drawer-header {
  flex: 0 0 auto;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--kt-border);
}

.drawer-header h2 {
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 650;
}

.drawer-header p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.icon-close {
  width: 30px;
  height: 30px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: 18px;
  line-height: 1;
}

.icon-close:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.drawer-body {
  min-height: 0;
  flex: 1;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 16px 16px;
}

.drawer-card {
  padding: 12px 14px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 10px;
}

.card-head h3 {
  margin: 0;
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}

.chip {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  border: 1px solid var(--kt-border);
  background: var(--kt-surface);
  color: var(--kt-text-muted);
}

.chip.ok {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 32%, var(--kt-border));
}

.chip.warn {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 35%, var(--kt-border));
}

.field-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
}

.field-row label {
  font-size: var(--kt-fs-sm);
  color: var(--kt-text-dim);
}

.field-row input,
.field-row select {
  min-height: 30px;
  padding: 0 9px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
}

.field-row input {
  width: 110px;
  font-family: var(--kt-font-mono);
}

.field-row select {
  min-width: 220px;
}

.field-hint,
.card-note {
  margin: 6px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.meta-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 14px;
  margin: 0 0 10px;
}

.meta-grid dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.meta-grid dd {
  margin: 2px 0 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  overflow-wrap: anywhere;
}

.mono {
  font-family: var(--kt-font-mono);
}

.button-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.button-row button,
.field-row button,
.dirty-item button,
.diag-head button {
  min-height: 30px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.button-row button:hover:not(:disabled),
.field-row button:hover:not(:disabled),
.dirty-item button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.button-row button.primary-soft {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 35%, var(--kt-border));
}

.button-row button.warn-btn {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 36%, var(--kt-border));
}

.button-row button.danger-soft {
  color: var(--kt-danger);
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
}

button:disabled {
  opacity: 0.45;
  cursor: default;
}

.inline-feedback {
  margin: 8px 0 0;
  color: var(--kt-accent);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.dirty-list {
  margin-top: 8px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.dirty-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 10px;
  background: var(--kt-surface);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 34%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.diag-box {
  margin-top: 10px;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  overflow: hidden;
}

.diag-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

.diag-box pre {
  max-height: 180px;
  overflow: auto;
  margin: 0;
  padding: 8px 10px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  color: var(--kt-text-dim);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.hook-list {
  list-style: none;
  margin: 6px 0 10px;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: var(--kt-fs-xs);
  color: var(--kt-text-muted);
}

.hook-list li.done {
  color: var(--kt-success);
}

@media (max-width: 680px) {
  .meta-grid {
    grid-template-columns: 1fr;
  }
}
</style>
