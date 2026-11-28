<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import LaunchConfigsPanel from "./LaunchConfigsPanel.vue";
import type { LaunchConfigImport } from "../../types";

defineProps<{
  importData: LaunchConfigImport | null;
  selectedId: string;
  loading: boolean;
  error: string;
}>();

const emit = defineEmits<{
  close: [];
  import: [];
  apply: [id: string];
  reveal: [];
}>();

const dialog = useTemplateRef<HTMLDialogElement>("dialog");

onMounted(async () => {
  dialog.value?.showModal();
  await nextTick();
  dialog.value
    ?.querySelector<HTMLButtonElement>("[data-drawer-close]")
    ?.focus();
});

onBeforeUnmount(() => {
  if (dialog.value?.open) dialog.value.close();
});

function requestClose() {
  if (dialog.value?.open) dialog.value.close();
  emit("close");
}

function handleBackdropClick(event: MouseEvent) {
  if (event.target !== event.currentTarget) return;
  const rect = (event.currentTarget as HTMLDialogElement).getBoundingClientRect();
  const outside =
    event.clientX < rect.left ||
    event.clientX > rect.right ||
    event.clientY < rect.top ||
    event.clientY > rect.bottom;
  if (outside) requestClose();
}
</script>

<template>
  <Teleport to="body">
    <dialog
      ref="dialog"
      class="launch-dialog"
      aria-labelledby="launch-dialog-title"
      @cancel.prevent="requestClose"
      @click="handleBackdropClick"
    >
      <h2 id="launch-dialog-title" class="visually-hidden">VS Code Launch 配置</h2>
      <LaunchConfigsPanel
        class="launch-dialog-panel"
        :import-data="importData"
        :selected-id="selectedId"
        :loading="loading"
        :error="error"
        dismissible
        @close="requestClose"
        @import="emit('import')"
        @apply="emit('apply', $event)"
        @reveal="emit('reveal')"
      />
    </dialog>
  </Teleport>
</template>

<style scoped>
.launch-dialog {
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

.launch-dialog[open] {
  animation: launch-dialog-in 160ms ease-out;
}

.launch-dialog::backdrop {
  background: color-mix(in srgb, var(--kt-board-bg) 72%, transparent);
}

.launch-dialog-panel {
  width: min(760px, 100%);
  height: 100%;
  box-shadow: var(--kt-shadow-board);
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

@keyframes launch-dialog-in {
  from {
    opacity: 0;
    transform: translateX(12px);
  }

  to {
    opacity: 1;
    transform: translateX(0);
  }
}

@media (max-height: 760px) {
  .launch-dialog {
    padding: 8px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .launch-dialog[open] {
    animation: none;
  }
}
</style>
