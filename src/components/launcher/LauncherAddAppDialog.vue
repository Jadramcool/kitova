<script setup lang="ts">
import { computed, nextTick, useTemplateRef, watch } from "vue";

const props = withDefaults(
  defineProps<{
    open: boolean;
    name: string;
    path: string;
    busy?: boolean;
    picking?: boolean;
    error?: string;
  }>(),
  {
    busy: false,
    picking: false,
    error: "",
  },
);

const emit = defineEmits<{
  "update:name": [value: string];
  "update:path": [value: string];
  browse: [];
  add: [];
  close: [];
}>();

const dialog = useTemplateRef<HTMLElement>("dialog");
const nameValue = computed({
  get: () => props.name,
  set: (value: string) => emit("update:name", value),
});
const pathValue = computed({
  get: () => props.path,
  set: (value: string) => emit("update:path", value),
});
const disabled = computed(() => props.busy || props.picking || !props.path.trim());

watch(
  () => props.open,
  async (open) => {
    if (!open) return;
    await nextTick();
    dialog.value?.querySelector<HTMLInputElement>(".add-app-name")?.focus();
  },
);

function close() {
  if (!props.busy) emit("close");
}

function submit() {
  if (!disabled.value) emit("add");
}

function onKeydown(event: KeyboardEvent) {
  if (event.key !== "Escape") return;
  event.preventDefault();
  event.stopPropagation();
  close();
}
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="add-app-backdrop" @mousedown.self="close">
      <section
        ref="dialog"
        class="add-app-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-app-title"
        @keydown.stop="onKeydown"
      >
        <header class="add-app-head">
          <span class="add-app-mark" aria-hidden="true">+</span>
          <div>
            <h2 id="add-app-title">添加本机应用</h2>
            <p>把没有出现在开始菜单或 Windows 应用列表中的程序加入快捷面板。</p>
          </div>
          <button class="add-app-close" type="button" aria-label="关闭" @click="close">
            <span aria-hidden="true">&#xe711;</span>
          </button>
        </header>

        <form class="add-app-form" @submit.prevent="submit">
          <label class="add-app-field">
            <span>显示名称</span>
            <input
              v-model="nameValue"
              class="add-app-name"
              type="text"
              maxlength="80"
              placeholder="留空则使用文件名"
              autocomplete="off"
            />
          </label>

          <label class="add-app-field">
            <span>应用路径</span>
            <div class="add-app-path-row">
              <input
                v-model="pathValue"
                class="add-app-path"
                type="text"
                placeholder="选择或粘贴 .exe / .lnk 的完整路径"
                spellcheck="false"
                autocomplete="off"
              />
              <button
                class="add-app-browse"
                type="button"
                :disabled="busy || picking"
                @click="emit('browse')"
              >
                {{ picking ? "选择中…" : "浏览…" }}
              </button>
            </div>
          </label>

          <p class="add-app-hint">
            支持 <code>.exe</code> 和
            <code>.lnk</code>。只添加启动入口，不会复制、移动或卸载原程序。
          </p>
          <p v-if="error" class="add-app-error" role="alert">{{ error }}</p>

          <footer class="add-app-actions">
            <button class="add-app-cancel" type="button" :disabled="busy" @click="close">
              取消
            </button>
            <button class="add-app-submit" type="submit" :disabled="disabled">
              {{ busy ? "正在添加…" : "添加应用" }}
            </button>
          </footer>
        </form>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.add-app-backdrop {
  position: fixed;
  inset: 0;
  z-index: 50;
  display: grid;
  place-items: center;
  padding: var(--kt-space-5);
  background: rgba(12, 16, 20, 0.52);
  backdrop-filter: blur(3px);
}

.add-app-dialog {
  width: min(440px, 100%);
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
  box-shadow: var(--kt-shadow-pop);
}

.add-app-head {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
  border-bottom: 1px solid var(--kt-border);
}

.add-app-mark {
  flex: 0 0 auto;
  width: 30px;
  height: 30px;
  display: grid;
  place-items: center;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-radius: var(--kt-radius-md);
  font-size: 20px;
  font-weight: 500;
}

.add-app-head > div {
  min-width: 0;
  flex: 1;
}

.add-app-head h2 {
  margin: 0;
  font-size: var(--kt-fs-lg);
  font-weight: 650;
}

.add-app-head p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.add-app-close {
  flex: 0 0 auto;
  width: 26px;
  height: 26px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-family: var(--kt-font-icon);
}

.add-app-close:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.add-app-form {
  display: grid;
  gap: var(--kt-space-3);
  padding: var(--kt-space-4);
}

.add-app-field {
  display: grid;
  gap: 6px;
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.add-app-field input {
  min-width: 0;
  height: 34px;
  padding: 0 10px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font: inherit;
  font-weight: 400;
}

.add-app-field input:focus {
  border-color: var(--kt-accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--kt-accent) 18%, transparent);
}

.add-app-field input::placeholder {
  color: var(--kt-text-muted);
}

.add-app-path-row {
  display: flex;
  gap: var(--kt-space-2);
}

.add-app-path {
  flex: 1;
}

.add-app-browse,
.add-app-cancel,
.add-app-submit {
  height: 34px;
  padding: 0 12px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font: inherit;
  font-size: var(--kt-fs-sm);
  white-space: nowrap;
}

.add-app-browse:hover,
.add-app-cancel:hover {
  background: var(--kt-surface-hover);
}

.add-app-submit {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-weight: 600;
}

.add-app-submit:hover {
  filter: brightness(1.05);
}

.add-app-browse:disabled,
.add-app-cancel:disabled,
.add-app-submit:disabled {
  cursor: default;
  opacity: 0.55;
}

.add-app-hint,
.add-app-error {
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.add-app-hint {
  color: var(--kt-text-muted);
}

.add-app-hint code {
  padding: 1px 3px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
}

.add-app-error {
  padding: 7px 9px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
}

.add-app-actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--kt-space-2);
  padding-top: var(--kt-space-1);
}

@media (max-width: 560px) {
  .add-app-backdrop {
    padding: var(--kt-space-3);
  }

  .add-app-path-row {
    flex-direction: column;
  }

  .add-app-browse {
    align-self: flex-start;
  }
}
</style>
