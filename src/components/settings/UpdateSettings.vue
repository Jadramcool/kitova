<script setup lang="ts">
import { computed, onMounted } from "vue";

import { useUpdater } from "../../composables/useUpdater";
import { formatBytes } from "../../lib/systemInfo";

const props = defineProps<{ currentVersion: string }>();
const {
  status,
  busy,
  progressPercent,
  check,
  download,
  cancel,
  install,
  refreshStatus,
  deferCheck,
} = useUpdater(props.currentVersion);

onMounted(() => {
  void refreshStatus();
});

const progressLabel = computed(() => {
  const downloaded = formatBytes(status.value.downloadedBytes, { compact: false });
  const total = status.value.contentLength;
  return total ? `${downloaded} / ${formatBytes(total, { compact: false })}` : downloaded;
});

const canRetryDownload = computed(
  () => status.value.stage === "error" && Boolean(status.value.version),
);
</script>

<template>
  <section class="update-settings" aria-live="polite">
    <div class="card block">
      <div class="update-head">
        <div class="update-title-copy">
          <h2 class="block-title"><span class="block-ico">&#xe895;</span>应用更新</h2>
          <p class="tips">
            当前版本 <strong>v{{ currentVersion }}</strong> · Beta 更新通道
          </p>
        </div>
        <button
          class="btn ghost sm"
          type="button"
          :disabled="busy || status.stage === 'downloaded'"
          @click="check"
        >
          {{ status.stage === "checking" ? "检查中…" : "检查更新" }}
        </button>
      </div>

      <div v-if="status.stage === 'idle'" class="update-state update-state-muted">
        准备检查是否有新的 Beta 版本。
      </div>

      <div v-else-if="status.stage === 'checking'" class="update-state">
        <span class="update-spinner" aria-hidden="true"></span>
        正在连接 GitHub Releases…
      </div>

      <div v-else-if="status.stage === 'up-to-date'" class="update-state update-state-ok">
        <span class="update-state-icon">✓</span>
        当前已经是最新版本。
      </div>

      <div v-else-if="status.stage === 'available'" class="update-state update-state-available">
        <div class="update-version-line">
          <strong>发现新版本 v{{ status.version }}</strong>
          <span v-if="status.date" class="update-date">{{ status.date }}</span>
        </div>
        <p v-if="status.notes" class="update-notes">{{ status.notes }}</p>
        <div class="row-actions">
          <button class="btn" type="button" @click="download">下载更新</button>
          <button class="btn ghost" type="button" @click="deferCheck">稍后再检查</button>
        </div>
      </div>

      <div v-else-if="status.stage === 'downloading'" class="update-state update-state-downloading">
        <div class="update-version-line">
          <strong>正在下载 v{{ status.version }}</strong>
          <span>{{ progressPercent === null ? "准备中…" : `${progressPercent}%` }}</span>
        </div>
        <div
          class="update-progress"
          :class="{ indeterminate: progressPercent === null }"
          role="progressbar"
          aria-label="更新下载进度"
          :aria-valuemin="0"
          :aria-valuemax="100"
          :aria-valuenow="progressPercent ?? undefined"
        >
          <span :style="{ width: progressPercent === null ? '35%' : `${progressPercent}%` }"></span>
        </div>
        <div class="update-progress-meta">
          <span>{{ progressLabel }}</span>
          <button class="btn ghost sm" type="button" @click="cancel">取消下载</button>
        </div>
      </div>

      <div v-else-if="status.stage === 'downloaded'" class="update-state update-state-downloaded">
        <div class="update-version-line">
          <strong>v{{ status.version }} 已下载</strong>
          <span>{{ progressLabel }}</span>
        </div>
        <p class="tips">安装后 Kitova 会自动重启，当前配置、插件和本地数据会保留。</p>
        <div class="row-actions">
          <button class="btn" type="button" @click="install">安装并重启</button>
          <button class="btn ghost" type="button" @click="cancel">取消安装</button>
        </div>
      </div>

      <div v-else-if="status.stage === 'installing'" class="update-state update-state-installing">
        <span class="update-spinner" aria-hidden="true"></span>
        正在安装更新，Kitova 即将重启…
      </div>

      <div
        v-else-if="status.stage === 'error'"
        class="update-state update-state-error"
        role="alert"
      >
        <strong>更新未完成</strong>
        <p>{{ status.error || "发生未知错误，请稍后重试。" }}</p>
        <div class="row-actions">
          <button class="btn" type="button" @click="check">重新检查</button>
          <button v-if="canRetryDownload" class="btn ghost" type="button" @click="download">
            重试下载
          </button>
        </div>
      </div>
    </div>

    <div class="card block">
      <h2 class="block-title"><span class="block-ico">&#xe897;</span>更新说明</h2>
      <p class="tips">
        更新包由 Tauri 更新签名校验。当前 Beta 通道发布在 GitHub Releases；Windows 安装包未配置
        Authenticode 证书，可能显示“未知发布者”。
      </p>
      <p class="tips muted">自动更新只面向 NSIS 安装版，便携版请手动下载新版本。</p>
    </div>
  </section>
</template>

<style scoped>
.update-settings {
  max-width: 680px;
}
.block {
  margin-bottom: var(--kt-space-6);
}
.block:last-child {
  margin-bottom: 0;
}
.block-title {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  margin-bottom: var(--kt-space-4);
  font-size: var(--kt-fs-lg);
  font-weight: 700;
}
.block-ico {
  color: var(--kt-text-dim);
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
  line-height: 1;
}
.tips {
  margin: var(--kt-space-3) 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  line-height: 1.7;
}
.tips.muted {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.update-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-4);
}
.update-title-copy {
  min-width: 0;
}
.update-title-copy .block-title {
  margin-bottom: var(--kt-space-1);
}
.update-title-copy .tips {
  margin: 0;
}
.update-title-copy strong {
  color: var(--kt-text);
}
.update-state {
  margin-top: var(--kt-space-5);
  padding: var(--kt-space-4);
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
}
.update-state-ok,
.update-state-available,
.update-state-downloading,
.update-state-downloaded {
  color: var(--kt-text);
}
.update-state-ok {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
}
.update-state-error {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border-color: color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
}
.update-state-error p {
  margin: var(--kt-space-2) 0 0;
  white-space: pre-wrap;
}
.update-state-icon {
  color: var(--kt-success, var(--kt-accent));
  font-weight: 700;
}
.update-version-line {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--kt-space-3);
}
.update-version-line strong {
  font-size: var(--kt-fs-md);
}
.update-date {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.update-notes {
  margin: var(--kt-space-3) 0 0;
  color: var(--kt-text-dim);
  white-space: pre-wrap;
}
.update-state .row-actions {
  margin-top: var(--kt-space-4);
}
.update-progress {
  height: 8px;
  overflow: hidden;
  margin-top: var(--kt-space-3);
  background: var(--kt-surface);
  border-radius: var(--kt-radius-full);
}
.update-progress > span {
  display: block;
  height: 100%;
  background: var(--kt-accent);
  border-radius: inherit;
  transition: width 180ms linear;
}
.update-progress.indeterminate > span {
  animation: update-indeterminate 1.1s ease-in-out infinite;
}
.update-progress-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-3);
  margin-top: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.update-spinner {
  display: inline-block;
  width: 14px;
  height: 14px;
  margin-right: var(--kt-space-2);
  vertical-align: -2px;
  border: 2px solid var(--kt-border-strong);
  border-top-color: var(--kt-accent);
  border-radius: var(--kt-radius-full);
  animation: update-spin 700ms linear infinite;
}
@keyframes update-spin {
  to {
    transform: rotate(360deg);
  }
}
@keyframes update-indeterminate {
  0% {
    transform: translateX(-120%);
  }
  100% {
    transform: translateX(320%);
  }
}
@media (max-width: 760px) {
  .update-head {
    flex-direction: column;
  }
  .update-version-line {
    align-items: flex-start;
    flex-direction: column;
    gap: 4px;
  }
}
</style>
