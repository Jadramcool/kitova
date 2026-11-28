<script setup lang="ts">
const open = defineModel<boolean>("open", { required: true });
const source = defineModel<string>("source", { required: true });
const emit = defineEmits<{
  import: [];
}>();

const example = "curl 'https://api.example.com/users' \\\n  -H 'Authorization: Bearer {{token}}' \\\n  -H 'Content-Type: application/json' \\\n  --data-raw '{\"name\":\"Ada\"}'";
</script>

<template>
  <transition name="modal-fade">
    <div v-if="open" class="modal-backdrop" @mousedown.self="open = false">
      <section class="curl-modal" role="dialog" aria-modal="true" aria-labelledby="curl-title">
        <header>
          <div>
            <h2 id="curl-title">导入 cURL</h2>
            <p>支持常用方法、请求头、JSON / 文本 / 表单请求体</p>
          </div>
          <button type="button" class="close-button" aria-label="关闭" @click="open = false">×</button>
        </header>
        <div class="curl-body">
          <textarea
            v-model="source"
            spellcheck="false"
            autocomplete="off"
            placeholder="粘贴 curl 命令…"
            aria-label="cURL 命令"
          />
          <div class="tips">
            <span>环境变量仍可写成 <code>&#123;&#123;variable&#125;&#125;</code>，导入后按当前环境解析。</span>
            <button type="button" @click="source = example">填入示例</button>
          </div>
        </div>
        <footer>
          <button type="button" class="btn ghost" @click="open = false">取消</button>
          <button type="button" class="btn primary" :disabled="!source.trim()" @click="emit('import')">
            导入请求
          </button>
        </footer>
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

.curl-modal {
  width: min(700px, calc(100vw - 48px));
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 14px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.26);
}

.curl-modal > header {
  min-height: 62px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 14px 0 18px;
  border-bottom: 1px solid var(--kt-border);
}

.curl-modal header > div {
  min-width: 0;
  flex: 1;
}

.curl-modal h2 {
  margin: 0;
  font-size: var(--kt-fs-md);
}

.curl-modal p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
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

.curl-body {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px 16px 10px;
}

.curl-body textarea {
  width: 100%;
  min-height: 240px;
  resize: vertical;
  padding: 11px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  line-height: 1.6;
  tab-size: 2;
}

.curl-body textarea:focus {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.tips {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.tips code {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
}

.tips button {
  flex: 0 0 auto;
  padding: 3px 6px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.tips button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.curl-modal > footer {
  min-height: 52px;
  display: flex;
  justify-content: flex-end;
  gap: 7px;
  padding: 10px 16px;
  border-top: 1px solid var(--kt-border);
}

.btn {
  height: 30px;
  padding: 0 12px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.btn.ghost {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.btn.primary {
  color: #fff;
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.btn:disabled {
  cursor: default;
  opacity: 0.45;
}

.modal-fade-enter-active,
.modal-fade-leave-active {
  transition: opacity 0.15s ease;
}

.modal-fade-enter-from,
.modal-fade-leave-to {
  opacity: 0;
}
</style>
