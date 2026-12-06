<script setup lang="ts">
import { computed } from "vue";
import { primaryWorkflows } from "../../lib/workflows";
import type { WorkspaceAction } from "../../lib/workbenchActions";
import type { PackagerTab } from "../../types";

const props = defineProps<{
  activeWorkflow: PackagerTab;
  projectName: string;
  projectPath: string;
  kindLabel: string;
  branch: string;
  statusLabel: string;
  statusTone: "idle" | "running" | "success" | "warning" | "error";
  primaryAction: WorkspaceAction | null;
}>();

const emit = defineEmits<{
  selectWorkflow: [workflow: PackagerTab];
  refresh: [];
  primary: [];
}>();

const projectMeta = computed(() =>
  [props.kindLabel, props.branch].filter((item) => item.trim()).join(" · "),
);
</script>

<template>
  <header class="workflow-bar">
    <div class="project-context" :title="projectPath">
      <h1>{{ projectName }}</h1>
      <span v-if="projectMeta">{{ projectMeta }}</span>
    </div>

    <nav class="workflow-switch" role="tablist" aria-label="Flutter 工作流">
      <button
        v-for="workflow in primaryWorkflows"
        :key="workflow.id"
        type="button"
        role="tab"
        class="workflow-option"
        :class="{ active: activeWorkflow === workflow.id }"
        :aria-selected="activeWorkflow === workflow.id"
        @click="emit('selectWorkflow', workflow.id)"
      >
        {{ workflow.label }}
      </button>
    </nav>

    <span class="bar-spacer" />

    <span class="status-pill" :class="statusTone">
      <span class="status-dot" aria-hidden="true" />
      {{ statusLabel }}
    </span>

    <button
      type="button"
      class="refresh-action"
      title="刷新当前工作流状态"
      @click="emit('refresh')"
    >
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
  </header>
</template>

<style scoped>
.workflow-bar {
  min-width: 0;
  min-height: 60px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.workflow-switch {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 3px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.workflow-option {
  min-width: 106px;
  height: 38px;
  padding: 0 17px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  font-weight: 500;
  white-space: nowrap;
}

.workflow-option:hover:not(.active) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.workflow-option.active {
  color: var(--kt-bg);
  background: var(--kt-text);
  font-weight: 650;
}

.project-context {
  min-width: 130px;
  max-width: 280px;
  flex: 0 1 280px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: hidden;
  padding: 0 3px;
}

.project-context h1,
.project-context span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.project-context h1 {
  margin: 0;
  color: var(--kt-text);
  font-size: 18px;
  font-weight: 650;
  letter-spacing: -0.02em;
  line-height: 1.15;
}

.project-context span {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.bar-spacer {
  min-width: 8px;
  flex: 1;
}

.status-pill {
  flex: 0 0 auto;
  min-height: 27px;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 9px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.status-dot {
  width: 7px;
  height: 7px;
  flex: 0 0 7px;
  background: currentColor;
  border-radius: 50%;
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
  border-color: color-mix(in srgb, var(--kt-warning) 30%, var(--kt-border));
}

.status-pill.error {
  color: var(--kt-danger);
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
}

.refresh-action,
.primary-action {
  min-height: 32px;
  flex: 0 0 auto;
  padding: 0 11px;
  white-space: nowrap;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.refresh-action {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
}

.refresh-action:hover:not(:disabled) {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.primary-action {
  min-width: 96px;
  border: 1px solid transparent;
  font-weight: 650;
}

.primary-action.accent {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 82%, #000);
}

.primary-action.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 8%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 36%, var(--kt-border));
}

button:disabled {
  cursor: default;
  opacity: 0.45;
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1180px) {
  .workflow-bar {
    gap: 7px;
  }

  .workflow-option {
    min-width: 88px;
    padding: 0 13px;
  }

  .project-context {
    max-width: 190px;
    flex-basis: 190px;
  }

  .status-pill {
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
}

@media (max-width: 1080px) {
  .project-context span {
    display: none;
  }

  .project-context {
    min-width: 110px;
    flex-basis: 140px;
  }

  .status-pill {
    max-width: 118px;
  }
}
</style>
