<script setup lang="ts">
import { computed } from "vue";
import { formatBytes } from "../lib/format";
import type { HashAlgorithm, HashResult } from "../types";

const algorithm = defineModel<HashAlgorithm>({ required: true });

const props = defineProps<{
  results: HashResult[];
  selectedCount: number;
  busy: boolean;
}>();

const emit = defineEmits<{
  compute: [];
  copy: [];
}>();

const hashCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const result of props.results) {
    if (result.ok && result.hash) counts.set(result.hash, (counts.get(result.hash) ?? 0) + 1);
  }
  return counts;
});
</script>

<template>
  <section class="tool-panel" :aria-busy="busy">
    <header class="tool-head">
      <div>
        <h2>文件哈希</h2>
        <p>流式计算 SHA-256 / SHA-512，不修改源文件</p>
      </div>
      <div class="head-actions">
        <select v-model="algorithm" :disabled="busy">
          <option value="sha256">SHA-256</option>
          <option value="sha512">SHA-512</option>
        </select>
        <button type="button" class="btn ghost" :disabled="!results.length || busy" @click="emit('copy')">
          复制结果
        </button>
        <button type="button" class="btn primary" :disabled="busy || !selectedCount" @click="emit('compute')">
          {{ busy ? "正在计算" : `计算哈希 ${selectedCount || ""}`.trim() }}
        </button>
      </div>
    </header>

    <div class="hash-body">
      <div v-if="!results.length" class="empty-state">
        <span aria-hidden="true">#</span>
        <strong>选择文件后计算哈希</strong>
        <p>结果包含完整路径；相同哈希会标记为内容一致</p>
      </div>
      <div v-else class="hash-table" role="table" aria-label="文件哈希结果">
        <div class="table-head" role="row">
          <span role="columnheader">文件</span>
          <span role="columnheader">大小</span>
          <span role="columnheader">哈希</span>
          <span role="columnheader">状态</span>
        </div>
        <div
          v-for="result in results"
          :key="result.path"
          class="hash-row"
          :class="{ error: !result.ok, duplicate: result.ok && (hashCounts.get(result.hash ?? '') ?? 0) > 1 }"
          role="row"
        >
          <span class="path" role="cell" :title="result.path">{{ result.path }}</span>
          <span role="cell">{{ result.size !== undefined ? formatBytes(result.size) : "—" }}</span>
          <code role="cell" :title="result.hash || result.error">{{ result.hash || result.error || "—" }}</code>
          <span class="status" role="cell" :class="result.ok ? 'ok' : 'err'">
            {{ result.ok ? ((hashCounts.get(result.hash ?? "") ?? 0) > 1 ? "内容相同" : "已完成") : "失败" }}
          </span>
        </div>
      </div>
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

.head-actions select {
  height: 30px;
  padding: 0 7px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-sm);
}

.btn {
  height: 30px;
  padding: 0 10px;
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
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

.hash-body {
  min-height: 0;
  flex: 1;
  overflow: hidden;
  padding: 10px;
}

.empty-state {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 7px;
  color: var(--kt-text-muted);
}

.empty-state > span {
  width: 54px;
  height: 54px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed color-mix(in srgb, var(--kt-accent) 50%, var(--kt-border));
  border-radius: 14px;
  font-family: var(--kt-font-mono);
  font-size: 22px;
}

.empty-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.empty-state p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.hash-table {
  height: 100%;
  overflow: auto;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.table-head,
.hash-row {
  display: grid;
  grid-template-columns: minmax(135px, 1.1fr) 58px minmax(180px, 1.5fr) 68px;
  align-items: center;
  gap: 7px;
  padding: 0 8px;
}

.table-head {
  position: sticky;
  top: 0;
  z-index: 1;
  min-height: 32px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.hash-row {
  min-height: 34px;
  color: var(--kt-text-muted);
  border-bottom: 1px solid color-mix(in srgb, var(--kt-border) 65%, transparent);
  font-size: var(--kt-fs-xs);
}

.hash-row:last-child {
  border-bottom: 0;
}

.hash-row:hover {
  background: var(--kt-surface-hover);
}

.hash-row.duplicate {
  background: color-mix(in srgb, var(--kt-warning, #d39718) 7%, transparent);
}

.hash-row.error {
  background: color-mix(in srgb, var(--kt-danger, #c93c3c) 6%, transparent);
}

.path,
.hash-row code {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.path {
  color: var(--kt-text-dim);
}

.hash-row code {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.status {
  justify-self: end;
  padding: 1px 5px;
  border-radius: 999px;
  white-space: nowrap;
}

.status.ok {
  color: var(--kt-success, #268b62);
  background: color-mix(in srgb, var(--kt-success, #268b62) 10%, transparent);
}

.status.err {
  color: var(--kt-danger, #c93c3c);
}

button:focus-visible,
select:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1040px) {
  .tool-head p {
    display: none;
  }

  .table-head,
  .hash-row {
    grid-template-columns: minmax(95px, 1fr) minmax(115px, 1.3fr) 54px;
  }

  .table-head span:nth-child(2),
  .hash-row > span:nth-child(2) {
    display: none;
  }

  .status {
    white-space: nowrap;
  }
}
</style>
