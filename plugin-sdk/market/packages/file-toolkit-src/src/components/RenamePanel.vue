<script setup lang="ts">
import type { RenameMove, RenamePlanItem, RenameSettings } from "../types";

const model = defineModel<RenameSettings>({ required: true });

defineProps<{
  plan: RenamePlanItem[];
  conflictCount: number;
  dirtyCount: number;
  lastMoves: RenameMove[];
  busy: boolean;
  ruleError: string | null;
}>();

const emit = defineEmits<{
  rename: [];
  undo: [];
  reset: [];
}>();
</script>

<template>
  <section class="tool-panel">
    <header class="tool-head">
      <div>
        <h2>批量重命名</h2>
        <p>模板、正则替换与序号可组合使用，执行前先预览</p>
      </div>
      <div class="head-actions">
        <button type="button" class="text-button" :disabled="busy" @click="emit('reset')">
          重置规则
        </button>
        <button
          v-if="lastMoves.length"
          type="button"
          class="btn ghost"
          :disabled="busy"
          @click="emit('undo')"
        >
          撤销上次
        </button>
        <button
          type="button"
          class="btn primary"
          :disabled="busy || !dirtyCount || conflictCount > 0 || !!ruleError"
          @click="emit('rename')"
        >
          {{ busy ? "正在重命名" : `执行重命名 ${dirtyCount || ""}`.trim() }}
        </button>
      </div>
    </header>

    <div class="rename-body">
      <section class="form-card">
        <label class="field full">
          <span>命名模板</span>
          <input v-model="model.template" type="text" maxlength="180" spellcheck="false" />
        </label>
        <div class="token-row">
          <span>可用变量</span>
          <code>{name}</code><code>{index}</code><code>{date}</code><code>{bytes}</code><code>{ext}</code>
        </div>

        <div class="field-grid">
          <label class="field">
            <span>起始序号</span>
            <input v-model.number="model.startIndex" type="number" min="0" max="999999" />
          </label>
          <label class="field">
            <span>补零位数</span>
            <input v-model.number="model.padding" type="number" min="1" max="12" />
          </label>
          <label class="field">
            <span>大小写</span>
            <select v-model="model.caseMode">
              <option value="keep">保持原样</option>
              <option value="lower">全部小写</option>
              <option value="upper">全部大写</option>
            </select>
          </label>
        </div>

        <div class="replace-line">
          <label class="field">
            <span>查找</span>
            <input v-model="model.find" type="text" placeholder="留空则不替换" spellcheck="false" />
          </label>
          <label class="field">
            <span>替换为</span>
            <input v-model="model.replace" type="text" placeholder="$1 或新文本" spellcheck="false" />
          </label>
          <label class="check-field">
            <input v-model="model.useRegex" type="checkbox" />
            使用正则
          </label>
        </div>
        <p v-if="ruleError" class="field-error" role="alert">{{ ruleError }}，请修正查找规则。</p>
      </section>

      <section class="preview-card">
        <header>
          <div>
            <strong>重命名预览</strong>
            <span>{{ plan.length }} 个选中文件</span>
          </div>
          <span v-if="conflictCount" class="conflict-summary">{{ conflictCount }} 个冲突</span>
        </header>
        <div v-if="!plan.length" class="preview-empty">勾选文件后显示旧名称与新名称</div>
        <div v-else class="rename-preview">
          <div
            v-for="item in plan"
            :key="item.sourcePath"
            class="rename-row"
            :class="{ conflict: item.conflict || ruleError, unchanged: item.unchanged }"
          >
            <span class="old-name" :title="item.oldName">{{ item.oldName }}</span>
            <span class="arrow" aria-hidden="true">→</span>
            <span class="new-name" :title="item.newName">{{ item.newName }}</span>
            <span v-if="ruleError" class="row-status err">规则无效</span>
            <span v-else-if="item.conflict" class="row-status err">{{ item.conflict }}</span>
            <span v-else-if="item.unchanged" class="row-status muted">不变</span>
            <span v-else class="row-status ok">就绪</span>
          </div>
        </div>
      </section>
    </div>
  </section>
</template>

<style scoped>
.tool-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.tool-head {
  min-height: 54px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 11px 0 15px;
  border-bottom: 1px solid var(--kt-border);
}

.tool-head > div:first-child {
  min-width: 0;
  flex: 1;
}

.tool-head h2 {
  flex: 0 0 auto;
  margin: 0;
  font-size: var(--kt-fs-md);
  white-space: nowrap;
}

.tool-head p {
  margin: 3px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}

.text-button,
.btn {
  height: 30px;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.text-button {
  padding: 0 7px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
}

.text-button:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.text-button:disabled {
  cursor: default;
  opacity: 0.45;
  background: transparent;
}

.btn {
  padding: 0 10px;
  border: 1px solid var(--kt-border);
}

.btn.ghost {
  color: var(--kt-text-dim);
  background: var(--kt-surface);
}

.btn.primary {
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border-color: color-mix(in srgb, var(--kt-accent) 80%, #000);
  font-weight: 650;
}

.btn:disabled {
  cursor: default;
  opacity: 0.42;
}

.rename-body {
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-columns: minmax(280px, 0.85fr) minmax(330px, 1.15fr);
  gap: 10px;
  padding: 10px;
  overflow: hidden;
}

.form-card,
.preview-card {
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.form-card {
  display: flex;
  flex-direction: column;
  gap: 11px;
  padding: 13px;
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field.full {
  grid-column: 1 / -1;
}

.field > span,
.token-row > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.field input,
.field select {
  width: 100%;
  min-width: 0;
  height: 30px;
  padding: 0 8px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  outline: 0;
  font: inherit;
  font-size: var(--kt-fs-sm);
}

.field input:focus,
.field select:focus,
button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

.field-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.replace-line {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 8px;
}

.check-field {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
}

.check-field input {
  accent-color: var(--kt-accent);
}

.token-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px;
}

.token-row code {
  padding: 1px 4px;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.field-error {
  margin: 0;
  padding: 7px 8px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 32%, var(--kt-border));
  border-radius: var(--kt-radius-xs);
  font-size: var(--kt-fs-sm);
  line-height: 1.45;
}

.preview-card {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.preview-card > header {
  min-height: 42px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 11px;
  border-bottom: 1px solid var(--kt-border);
}

.preview-card > header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: baseline;
  gap: 6px;
}

.preview-card strong {
  font-size: var(--kt-fs-sm);
}

.preview-card header span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.conflict-summary {
  padding: 2px 6px;
  color: var(--kt-danger, #c93c3c);
  border: 1px solid color-mix(in srgb, var(--kt-danger, #c93c3c) 35%, var(--kt-border));
  border-radius: 999px;
}

.preview-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.rename-preview {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 5px;
}

.rename-row {
  display: grid;
  grid-template-columns: minmax(80px, 1fr) 16px minmax(80px, 1fr) auto;
  align-items: center;
  gap: 5px;
  min-height: 31px;
  padding: 3px 6px;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
}

.rename-row + .rename-row {
  margin-top: 2px;
}

.rename-row:hover {
  background: var(--kt-surface-hover);
}

.rename-row.conflict {
  background: color-mix(in srgb, var(--kt-danger, #c93c3c) 7%, transparent);
  border-color: color-mix(in srgb, var(--kt-danger, #c93c3c) 25%, var(--kt-border));
}

.rename-row.unchanged {
  opacity: 0.58;
}

.old-name,
.new-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.old-name {
  color: var(--kt-text-muted);
}

.new-name {
  color: var(--kt-text);
}

.arrow {
  color: var(--kt-text-muted);
  text-align: center;
}

.row-status {
  padding: 1px 4px;
  border-radius: 3px;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.row-status.ok {
  color: var(--kt-success, #268b62);
  background: color-mix(in srgb, var(--kt-success, #268b62) 10%, transparent);
}

.row-status.err {
  color: var(--kt-danger, #c93c3c);
}

.row-status.muted {
  color: var(--kt-text-muted);
}

@media (max-width: 1040px) {
  .tool-head {
    gap: 6px;
    padding-left: 10px;
  }

  .tool-head p {
    display: none;
  }

  .rename-body {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(165px, 0.9fr) minmax(165px, 1.1fr);
  }

  .field-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
