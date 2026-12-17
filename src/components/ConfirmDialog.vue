<script setup lang="ts">
import { nextTick, onBeforeUnmount, onDeactivated, ref, useId, watch } from "vue";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    message: string;
    confirmLabel: string;
    tone?: "danger" | "warning";
    details?: string;
    busy?: boolean;
    showDataOption?: boolean;
    keepData?: boolean;
  }>(),
  {
    tone: "danger",
    details: "",
    busy: false,
    showDataOption: false,
    keepData: true,
  },
);

const emit = defineEmits<{
  confirm: [];
  cancel: [];
  "update:keepData": [keepData: boolean];
}>();

const id = useId();
const titleId = `${id}-title`;
const messageId = `${id}-message`;
const dialog = ref<HTMLDialogElement | null>(null);
const cancelButton = ref<HTMLButtonElement | null>(null);
let returnFocus: HTMLElement | null = null;

async function syncOpen(open: boolean) {
  const element = dialog.value;
  if (!element) return;

  if (open && !element.open) {
    returnFocus = document.activeElement as HTMLElement | null;
    element.showModal();
    await nextTick();
    cancelButton.value?.focus();
  } else if (!open && element.open) {
    element.close();
    returnFocus?.focus();
    returnFocus = null;
  }
}

function cancel() {
  if (!props.busy) emit("cancel");
}

function onCancel(event: Event) {
  event.preventDefault();
  cancel();
}

function onBackdropClick(event: MouseEvent) {
  if (event.target === dialog.value) cancel();
}

function onKeepDataChange(event: Event) {
  emit("update:keepData", (event.target as HTMLInputElement).checked);
}

watch(() => props.open, syncOpen);

onBeforeUnmount(() => {
  dialog.value?.close();
  returnFocus?.focus();
});

onDeactivated(() => {
  if (props.open) {
    dialog.value?.close();
    returnFocus = null;
    if (!props.busy) emit("cancel");
  }
});
</script>

<template>
  <Teleport to="body">
    <dialog
      ref="dialog"
      class="confirm-dialog"
      role="alertdialog"
      aria-modal="true"
      :aria-labelledby="titleId"
      :aria-describedby="messageId"
      @cancel="onCancel"
      @click="onBackdropClick"
    >
      <div class="confirm-card">
        <div class="confirm-copy">
          <span class="confirm-symbol" :class="tone" aria-hidden="true">
            <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.6">
              <path d="M10 3.2 17 15.4H3z" stroke-linejoin="round" />
              <path d="M10 7.2v4.1M10 13.7v.1" stroke-linecap="round" />
            </svg>
          </span>
          <div class="confirm-text">
            <h2 :id="titleId">{{ title }}</h2>
            <p :id="messageId">{{ message }}</p>
            <p v-if="details" class="confirm-details">{{ details }}</p>
          </div>
        </div>

        <label v-if="showDataOption" class="confirm-option">
          <input type="checkbox" :checked="keepData" :disabled="busy" @change="onKeepDataChange" />
          <span class="confirm-option-copy">
            <span class="confirm-option-label">保留插件数据</span>
            <span class="confirm-option-desc">
              {{
                keepData
                  ? "保留插件存储和工具箱配置，重新安装后可恢复。"
                  : "将永久删除插件存储和工具箱配置，无法恢复。"
              }}
            </span>
          </span>
        </label>

        <footer class="confirm-actions">
          <button
            ref="cancelButton"
            type="button"
            class="btn ghost"
            :disabled="busy"
            @click="cancel"
          >
            取消
          </button>
          <button
            type="button"
            class="btn confirm-submit"
            :class="tone"
            :disabled="busy"
            @click="emit('confirm')"
          >
            {{ busy ? "处理中…" : confirmLabel }}
          </button>
        </footer>
      </div>
    </dialog>
  </Teleport>
</template>

<style scoped>
.confirm-dialog {
  position: fixed;
  inset: 0;
  width: min(430px, calc(100vw - 32px));
  height: fit-content;
  max-height: calc(100vh - 32px);
  margin: auto;
  padding: 0;
  box-sizing: border-box;
  overflow: auto;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border-strong);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
}
.confirm-dialog::backdrop {
  background: rgba(15, 23, 42, 0.32);
}
.confirm-card {
  padding: var(--kt-space-5);
}
.confirm-copy {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-3);
}
.confirm-symbol {
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  display: grid;
  place-items: center;
  border-radius: var(--kt-radius-full);
}
.confirm-symbol.danger {
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
}
.confirm-symbol.warning {
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
}
.confirm-symbol svg {
  width: 19px;
  height: 19px;
}
.confirm-text {
  min-width: 0;
}
.confirm-text h2 {
  margin: 1px 0 var(--kt-space-2);
  font-size: var(--kt-fs-lg);
  line-height: 1.35;
  font-weight: 700;
}
.confirm-text p {
  margin: 0;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
  line-height: 1.65;
}
.confirm-details {
  margin-top: var(--kt-space-2) !important;
  color: var(--kt-text-muted) !important;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs) !important;
  overflow-wrap: anywhere;
}
.confirm-option {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-4);
  padding: var(--kt-space-3);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}
.confirm-option:has(input:focus-visible) {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}
.confirm-option:has(input:disabled) {
  cursor: default;
  opacity: 0.62;
}
.confirm-option input {
  width: 16px;
  height: 16px;
  flex: 0 0 16px;
  margin: 2px 0 0;
  accent-color: var(--kt-accent);
}
.confirm-option-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.confirm-option-label {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  line-height: 1.45;
}
.confirm-option-desc {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}
.confirm-actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--kt-space-2);
  margin-top: var(--kt-space-5);
}
.confirm-submit.danger {
  color: var(--kt-text-inverse);
  background: var(--kt-danger);
  border-color: var(--kt-danger);
}
.confirm-submit.danger:hover:not(:disabled) {
  box-shadow: inset 0 0 0 999px rgba(0, 0, 0, 0.08);
}
.confirm-submit.warning {
  color: var(--kt-text-inverse);
  background: var(--kt-warning);
  border-color: var(--kt-warning);
}
.confirm-submit.warning:hover:not(:disabled) {
  box-shadow: inset 0 0 0 999px rgba(0, 0, 0, 0.08);
}
</style>
