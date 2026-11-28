<script setup lang="ts">
import type { WorkspaceAction } from "../../lib/workbenchActions";

defineProps<{
  projectName: string;
  contextLabel: string;
  projectPath: string;
  kindLabel: string;
  branch: string;
  sdkLabel: string;
  deviceLabel: string;
  statusLabel: string;
  statusTone: "idle" | "running" | "success" | "warning" | "error";
  primaryAction: WorkspaceAction | null;
}>();

const emit = defineEmits<{
  primary: [];
  refresh: [];
}>();
</script>

<template>
  <header class="workspace-toolbar">
    <div class="context-identity">
      <div class="context-line">
        <span>Flutter</span>
        <span aria-hidden="true">/</span>
        <strong>{{ contextLabel }}</strong>
      </div>
      <div class="title-line">
        <h1 :title="projectName">{{ projectName }}</h1>
        <span class="kind-pill">{{ kindLabel }}</span>
        <span v-if="branch" class="branch-pill" :title="branch">
          {{ branch }}
        </span>
      </div>
    </div>

    <div class="context-meta" aria-label="当前项目状态">
      <span class="meta-item" :title="projectPath">
        <b>SDK</b>
        <span>{{ sdkLabel }}</span>
      </span>
      <span class="meta-item" :title="deviceLabel">
        <b>设备</b>
        <span>{{ deviceLabel }}</span>
      </span>
      <span class="status-pill" :class="statusTone">{{ statusLabel }}</span>
    </div>

    <div class="toolbar-actions">
      <button type="button" class="refresh-action" title="刷新当前项目状态" @click="emit('refresh')">
        刷新
      </button>
      <button
        v-if="primaryAction"
        type="button"
        class="primary-action"
        :class="primaryAction.tone ?? 'accent'"
        :disabled="primaryAction.disabled || primaryAction.busy"
        :title="primaryAction.title"
        @click="emit('primary')"
      >
        {{
          primaryAction.busy
            ? (primaryAction.busyLabel ?? primaryAction.label)
            : primaryAction.label
        }}
      </button>
    </div>
  </header>
</template>

<style scoped>
.workspace-toolbar {
  min-width: 0;
  min-height: 58px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 7px 9px 7px 13px;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.context-identity {
  min-width: 150px;
  flex: 0 1 270px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: hidden;
}

.context-line,
.title-line {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
}

.context-line {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.context-line strong {
  color: var(--kt-text-dim);
  font-weight: 600;
}

.title-line h1 {
  min-width: 0;
  max-width: 230px;
  margin: 0;
  overflow: hidden;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.kind-pill,
.branch-pill,
.status-pill {
  flex: 0 0 auto;
  padding: 1px 5px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.branch-pill {
  max-width: 94px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.context-meta {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
  overflow: hidden;
}

.meta-item {
  min-width: 0;
  max-width: 190px;
  display: flex;
  align-items: center;
  gap: 4px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.meta-item b {
  color: var(--kt-text-muted);
  font-weight: 500;
}

.meta-item span {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.status-pill.idle {
  color: var(--kt-text-muted);
}

.status-pill.running {
  color: var(--kt-running);
  border-color: color-mix(in srgb, var(--kt-running) 28%, var(--kt-border));
}

.status-pill.success {
  color: var(--kt-success);
  border-color: color-mix(in srgb, var(--kt-success) 28%, var(--kt-border));
}

.status-pill.warning {
  color: var(--kt-warning);
  border-color: color-mix(in srgb, var(--kt-warning) 28%, var(--kt-border));
}

.status-pill.error {
  color: var(--kt-danger);
  border-color: color-mix(in srgb, var(--kt-danger) 35%, var(--kt-border));
}

.toolbar-actions {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 6px;
}

.refresh-action,
.primary-action {
  min-height: 29px;
  padding: 0 10px;
  white-space: nowrap;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.refresh-action {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.primary-action.accent {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 82%, #000);
  font-weight: 650;
}

.primary-action.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 8%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
  font-weight: 650;
}

.refresh-action:hover:not(:disabled) {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

button:disabled {
  cursor: default;
  opacity: 0.45;
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1120px) {
  .workspace-toolbar {
    gap: 8px;
  }

  .context-identity {
    flex-basis: 220px;
  }

  .title-line h1 {
    max-width: 180px;
  }

  .meta-item {
    max-width: 140px;
  }
}

@media (max-width: 1180px) {
  .context-meta .meta-item:first-child {
    display: none;
  }

  .context-identity {
    flex-basis: 190px;
  }
}
</style>
