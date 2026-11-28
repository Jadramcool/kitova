<script setup lang="ts">
import { computed } from "vue";
import KeyValueEditor from "./KeyValueEditor.vue";
import type { Environment } from "../types";

const open = defineModel<boolean>("open", { required: true });
const props = defineProps<{
  environments: Environment[];
  activeId: string;
}>();

const emit = defineEmits<{
  "update:activeId": [id: string];
  create: [];
  delete: [id: string];
  addVariable: [];
  removeVariable: [id: string];
}>();

const active = computed(
  () => props.environments.find((environment) => environment.id === props.activeId) ?? props.environments[0],
);
</script>

<template>
  <transition name="modal-fade">
    <div v-if="open" class="modal-backdrop" @mousedown.self="open = false">
      <section class="environment-modal" role="dialog" aria-modal="true" aria-labelledby="environment-title">
        <header>
          <div>
            <h2 id="environment-title">环境变量</h2>
            <p>在 URL、参数、请求头和请求体中使用 <code>&#123;&#123;variable&#125;&#125;</code></p>
          </div>
          <button type="button" class="close-button" aria-label="关闭" @click="open = false">×</button>
        </header>

        <div class="environment-body">
          <aside class="environment-list">
            <button
              v-for="environment in environments"
              :key="environment.id"
              type="button"
              :class="{ active: environment.id === activeId }"
              @click="emit('update:activeId', environment.id)"
            >
              <span>{{ environment.name }}</span>
              <small>{{ environment.variables.length }} 项</small>
            </button>
            <button type="button" class="new-env" @click="emit('create')">＋ 新建环境</button>
          </aside>

          <section v-if="active" class="environment-editor">
            <label class="field">
              <span>环境名称</span>
              <input v-model="active.name" type="text" maxlength="40" />
            </label>
            <KeyValueEditor
              :rows="active.variables"
              key-placeholder="变量名"
              value-placeholder="变量值"
              add-label="添加变量"
              @add="emit('addVariable')"
              @remove="emit('removeVariable', $event)"
            />
            <div class="environment-foot">
              <span>变量值会保存在插件本地存储中，请勿存放长期高敏凭据。</span>
              <button
                type="button"
                class="danger-button"
                :disabled="environments.length <= 1"
                @click="emit('delete', active.id)"
              >
                删除环境
              </button>
            </div>
          </section>
        </div>
      </section>
    </div>
  </transition>
</template>

<style scoped>
.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 50;
  display: grid;
  place-items: center;
  background: rgba(8, 12, 18, 0.38);
  backdrop-filter: blur(4px);
}

.environment-modal {
  width: min(720px, calc(100vw - 48px));
  max-height: min(610px, calc(100vh - 48px));
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 14px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.26);
}

.environment-modal > header {
  min-height: 62px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 14px 0 18px;
  border-bottom: 1px solid var(--kt-border);
}

.environment-modal header > div {
  min-width: 0;
  flex: 1;
}

.environment-modal h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
}

.environment-modal p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.environment-modal code {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
}

.close-button {
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: 18px;
}

.close-button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.environment-body {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: 172px minmax(0, 1fr);
  overflow: hidden;
}

.environment-list {
  min-height: 0;
  overflow-y: auto;
  padding: 8px;
  background: var(--kt-side-bg);
  border-right: 1px solid var(--kt-border);
}

.environment-list button {
  width: 100%;
  min-height: 36px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 7px;
  padding: 5px 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.environment-list button:hover {
  background: var(--kt-surface-hover);
}

.environment-list button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.environment-list small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.environment-list .new-env {
  margin-top: 7px;
  color: var(--kt-accent);
  font-size: var(--kt-fs-xs);
}

.environment-editor {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
  overflow-y: auto;
  padding: 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.field input {
  width: 100%;
  min-width: 0;
  height: 30px;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.environment-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: auto;
  padding-top: 10px;
  border-top: 1px solid var(--kt-border);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.danger-button {
  flex: 0 0 auto;
  padding: 4px 7px;
  color: var(--kt-danger, #c93c3c);
  background: transparent;
  border: 1px solid color-mix(in srgb, var(--kt-danger, #c93c3c) 30%, var(--kt-border));
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.danger-button:disabled {
  cursor: default;
  opacity: 0.4;
}

.modal-fade-enter-active,
.modal-fade-leave-active {
  transition: opacity 0.15s ease;
}

.modal-fade-enter-from,
.modal-fade-leave-to {
  opacity: 0;
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
