<script setup lang="ts">
import { computed } from "vue";
import type { EverythingHealth } from "../types";

const props = defineProps<{
  health: EverythingHealth | null;
  loading: boolean;
  clientStarting: boolean;
  matchPath: boolean;
}>();

const emit = defineEmits<{
  refresh: [];
  start: [];
  open: [];
  close: [];
  toggleMatchPath: [];
}>();

const meta = computed(() => {
  switch (props.health?.state) {
    case "ready":
      return { label: "已连接", tone: "ok", detail: "Everything 索引可以被 Kitova 即时查询。" };
    case "databaseLoading":
      return { label: "加载中", tone: "run", detail: "客户端已连接，正在加载文件名索引。" };
    case "notInstalled":
      return { label: "未安装", tone: "err", detail: "需要完整版 Everything，Lite 版不提供 SDK/IPC。" };
    case "sdkMissing":
      return { label: "SDK 缺失", tone: "err", detail: "插件包内的 Everything64.dll 无法加载。" };
    case "clientUnavailable":
      return { label: "未连接", tone: "warn", detail: "Everything 客户端未运行，或 IPC 被禁用。" };
    default:
      return { label: "检查中", tone: "muted", detail: "正在读取 Everything 连接状态。" };
  }
});

const canLaunch = computed(() => props.health?.installed === true && props.health.state !== "ready");
const clientPath = computed(() => props.health?.clientPath ?? "未检测到");
</script>

<template>
  <div class="settings-view">
    <section class="status-hero" :class="meta.tone">
      <button class="sheet-close" type="button" aria-label="关闭设置" @click="emit('close')">×</button>
      <div class="status-copy">
        <span class="status-kicker">Everything Provider</span>
        <div class="status-title-row">
          <span class="status-dot" aria-hidden="true" />
          <h2>{{ meta.label }}</h2>
        </div>
        <p>{{ health?.message ?? meta.detail }}</p>
      </div>
      <div class="status-actions">
        <button class="secondary-action" type="button" :disabled="loading" @click="emit('refresh')">
          {{ loading ? "检测中…" : "重新检测" }}
        </button>
        <button
          v-if="canLaunch"
          class="primary-action"
          type="button"
          :disabled="clientStarting"
          @click="emit('start')"
        >
          {{ clientStarting ? "正在启动…" : "启动 Everything" }}
        </button>
        <button
          v-else-if="health?.state === 'ready'"
          class="primary-action"
          type="button"
          @click="emit('open')"
        >
          打开 Everything
        </button>
      </div>
    </section>

    <section class="diagnostics-card">
      <div class="section-heading">
        <span>连接状态</span>
        <span class="error-code">Error {{ health?.errorCode ?? 0 }}</span>
      </div>
      <dl class="diagnostic-grid">
        <div class="diagnostic-item">
          <dt>客户端版本</dt>
          <dd>{{ health?.clientVersion ?? "—" }}</dd>
        </div>
        <div class="diagnostic-item">
          <dt>SDK API</dt>
          <dd>v{{ health?.sdkApiVersion ?? "—" }}</dd>
        </div>
        <div class="diagnostic-item">
          <dt>数据库</dt>
          <dd>{{ health?.dbLoaded ? "已加载" : "未加载" }}</dd>
        </div>
        <div class="diagnostic-item">
          <dt>IPC</dt>
          <dd>{{ health?.ipcReady ? "可用" : "不可用" }}</dd>
        </div>
        <div class="diagnostic-item">
          <dt>权限</dt>
          <dd>{{ health?.isAdmin == null ? "—" : health.isAdmin ? "管理员" : "标准用户" }}</dd>
        </div>
        <div class="diagnostic-item">
          <dt>索引范围</dt>
          <dd>由 Everything 管理</dd>
        </div>
      </dl>
      <div class="path-card">
        <span>客户端路径</span>
        <code>{{ clientPath }}</code>
      </div>
    </section>

    <section class="preference-card">
      <div>
        <strong>匹配完整路径</strong>
        <p>开启后，关键词也能命中父目录和完整路径；关闭时优先匹配文件名。</p>
      </div>
      <label class="preference-switch">
        <input :checked="matchPath" type="checkbox" @change="emit('toggleMatchPath')" />
        <span aria-hidden="true" />
      </label>
    </section>

    <section class="notes-card">
      <div>
        <strong>轻量适配器</strong>
        <p>Kitova 不建立第二份索引，也不修改 Everything 的 NTFS 服务、索引目录或排除规则。</p>
      </div>
      <div>
        <strong>V1 搜索范围</strong>
        <p>支持文件名、通配符、完整路径、文件/文件夹和扩展名筛选；暂不包含拼音与正文搜索。</p>
      </div>
      <div>
        <strong>排障提示</strong>
        <p>如果客户端已运行但仍未连接，请确认使用完整版 Everything，并启用 IPC，而不是 Lite 版。</p>
      </div>
    </section>
  </div>
</template>

<style scoped>
.settings-view {
  height: 100%;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  padding-right: 2px;
}

.status-hero {
  position: relative;
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--kt-space-5);
  padding: var(--kt-space-6);
  background:
    radial-gradient(circle at 12% 0%, color-mix(in srgb, var(--kt-accent) 13%, transparent), transparent 42%),
    var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-card);
}

.status-kicker {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.status-title-row {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-2);
}

.status-title-row h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-2xl);
  font-weight: 650;
}

.status-dot {
  width: 10px;
  height: 10px;
  border-radius: var(--kt-radius-full);
  background: var(--kt-text-dim);
  box-shadow: 0 0 0 5px var(--kt-surface-2);
}

.status-hero.ok .status-dot {
  background: var(--kt-success);
  box-shadow: 0 0 0 5px var(--kt-success-soft);
}

.status-hero.run .status-dot {
  background: var(--kt-running);
  box-shadow: 0 0 0 5px var(--kt-running-soft);
  animation: status-pulse 1.2s ease-in-out infinite;
}

.status-hero.warn .status-dot {
  background: var(--kt-warning);
  box-shadow: 0 0 0 5px var(--kt-warning-soft);
}

.status-hero.err .status-dot {
  background: var(--kt-danger);
  box-shadow: 0 0 0 5px var(--kt-danger-soft);
}

.status-copy p {
  max-width: 590px;
  margin: var(--kt-space-2) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}

.status-actions {
  flex: 0 0 auto;
  display: flex;
  gap: var(--kt-space-2);
}

.primary-action,
.secondary-action {
  min-height: 34px;
  padding: 0 var(--kt-space-4);
  border-radius: var(--kt-radius-md);
  font: inherit;
  font-size: var(--kt-fs-sm);
  cursor: pointer;
}

.primary-action {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid var(--kt-accent);
  font-weight: 600;
}

.secondary-action {
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border-strong);
}

.primary-action:disabled,
.secondary-action:disabled {
  opacity: 0.55;
  cursor: wait;
}

.diagnostics-card,
.notes-card {
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.diagnostics-card {
  padding: var(--kt-space-5);
}

.section-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 600;
}

.error-code {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 400;
}

.diagnostic-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
  margin: var(--kt-space-4) 0 0;
}

.diagnostic-item {
  padding: var(--kt-space-3);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-md);
}

.diagnostic-item dt {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.diagnostic-item dd {
  margin: 4px 0 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.path-card {
  display: grid;
  grid-template-columns: 82px minmax(0, 1fr);
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-3);
  padding: var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.path-card span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.path-card code {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  overflow-wrap: anywhere;
}

.preference-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-4);
  padding: var(--kt-space-4);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.preference-card strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.preference-card p {
  margin: var(--kt-space-1) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.preference-switch {
  position: relative;
  flex: 0 0 auto;
  cursor: pointer;
}

.preference-switch input {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.preference-switch span {
  position: relative;
  display: block;
  width: 32px;
  height: 18px;
  background: var(--kt-border-strong);
  border-radius: var(--kt-radius-full);
}

.preference-switch span::after {
  content: "";
  position: absolute;
  left: 2px;
  top: 2px;
  width: 14px;
  height: 14px;
  background: var(--kt-surface);
  border-radius: var(--kt-radius-full);
  transition: transform var(--kt-dur-fast) var(--kt-ease);
}

.preference-switch input:checked + span {
  background: var(--kt-accent);
}

.preference-switch input:checked + span::after {
  transform: translateX(14px);
}

.preference-switch input:focus-visible + span {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

.notes-card {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 1px;
  overflow: hidden;
  background: var(--kt-border);
}

.notes-card > div {
  padding: var(--kt-space-4);
  background: var(--kt-surface);
}

.notes-card strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.notes-card p {
  margin: var(--kt-space-2) 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.6;
}

.sheet-close {
  position: absolute;
  right: 12px;
  top: 10px;
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  font: inherit;
  font-size: 20px;
  cursor: pointer;
}

.sheet-close:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

@keyframes status-pulse {
  0%,
  100% {
    opacity: 0.45;
  }
  50% {
    opacity: 1;
  }
}

@media (max-width: 980px) {
  .status-hero {
    align-items: flex-start;
    flex-direction: column;
  }

  .diagnostic-grid,
  .notes-card {
    grid-template-columns: 1fr;
  }
}
</style>