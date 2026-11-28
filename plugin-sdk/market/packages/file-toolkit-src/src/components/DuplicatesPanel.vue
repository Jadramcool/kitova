<script setup lang="ts">
import { formatBytes } from "../lib/format";
import type { DuplicateResponse } from "../types";

defineProps<{
  data: DuplicateResponse | null;
  busy: boolean;
  canScan: boolean;
}>();

const emit = defineEmits<{
  scan: [];
  reveal: [path: string];
  copy: [text: string, label: string];
}>();
</script>

<template>
  <section class="tool-panel" :aria-busy="busy">
    <header class="tool-head">
      <div>
        <h2>重复文件</h2>
        <p>先按大小分组，再计算 SHA-256；只读扫描，不自动删除</p>
      </div>
      <div class="head-actions">
        <button v-if="data?.groups.length" type="button" class="btn ghost" :disabled="busy" @click="emit('copy', data.groups.map((group) => group.files.map((file) => file.path).join('\n')).join('\n\n'), '重复文件路径已复制')">
          复制路径
        </button>
        <button type="button" class="btn primary" :disabled="busy || !canScan" @click="emit('scan')">
          {{ busy ? "正在扫描" : "扫描重复文件" }}
        </button>
      </div>
    </header>

    <div class="duplicate-body">
      <div v-if="!data" class="empty-state">
        <span aria-hidden="true">DUP</span>
        <strong>扫描内容相同的文件</strong>
        <p>建议选择文件夹；扫描不会移动、删除或修改任何文件</p>
      </div>
      <div v-else-if="!data.groups.length" class="empty-state success">
        <span aria-hidden="true">OK</span>
        <strong>没有发现重复文件</strong>
        <p>已扫描 {{ data.scanned }} 个文件，跳过 {{ data.skipped }} 个</p>
      </div>
      <div v-else class="duplicate-summary">
        <div class="summary-metrics">
          <div>
            <span>重复组</span>
            <strong>{{ data.groups.length }}</strong>
          </div>
          <div>
            <span>可释放空间</span>
            <strong>{{ formatBytes(data.totalWastedBytes) }}</strong>
          </div>
          <div>
            <span>扫描文件</span>
            <strong>{{ data.scanned }}</strong>
          </div>
          <div>
            <span>扫描状态</span>
            <strong>{{ data.truncated ? "已截断" : "完整" }}</strong>
          </div>
        </div>

        <div class="group-list">
          <article v-for="(group, index) in data.groups" :key="group.hash" class="duplicate-group">
            <header>
              <span class="group-index">{{ String(index + 1).padStart(2, "0") }}</span>
              <div>
                <strong>{{ group.files.length }} 个相同文件</strong>
                <code :title="group.hash">{{ group.hash }}</code>
              </div>
              <span class="wasted">{{ formatBytes(group.wastedBytes) }}</span>
            </header>
            <div class="group-files">
              <div v-for="file in group.files" :key="file.path" class="group-file">
                <span class="file-size">{{ formatBytes(file.size) }}</span>
                <span class="file-path" :title="file.path">{{ file.path }}</span>
                <button
                  type="button"
                  title="在资源管理器中定位"
                  :aria-label="`定位 ${file.path}`"
                  @click="emit('reveal', file.path)"
                >
                  ↗
                </button>
                <button
                  type="button"
                  title="复制路径"
                  :aria-label="`复制路径 ${file.path}`"
                  @click="emit('copy', file.path, '文件路径已复制')"
                >
                  复制
                </button>
              </div>
            </div>
          </article>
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

.duplicate-body {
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
  width: 60px;
  height: 48px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed color-mix(in srgb, var(--kt-accent) 50%, var(--kt-border));
  border-radius: 12px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  letter-spacing: 0.08em;
}

.empty-state.success > span {
  color: var(--kt-success, #268b62);
  background: color-mix(in srgb, var(--kt-success, #268b62) 10%, transparent);
  border-color: color-mix(in srgb, var(--kt-success, #268b62) 45%, var(--kt-border));
}

.empty-state strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.empty-state p {
  margin: 0;
  font-size: var(--kt-fs-xs);
}

.duplicate-summary {
  height: 100%;
  display: flex;
  flex-direction: column;
  gap: 9px;
  overflow: hidden;
}

.summary-metrics {
  flex: 0 0 auto;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 6px;
}

.summary-metrics > div {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 10px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.summary-metrics span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.summary-metrics strong {
  font-size: var(--kt-fs-md);
  font-variant-numeric: tabular-nums;
}

.group-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding-right: 2px;
}

.duplicate-group {
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
}

.duplicate-group > header {
  min-height: 43px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.group-index {
  width: 28px;
  height: 28px;
  display: grid;
  flex: 0 0 28px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-radius: 7px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.duplicate-group header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.duplicate-group header strong {
  font-size: var(--kt-fs-sm);
}

.duplicate-group code {
  overflow: hidden;
  color: var(--kt-text-muted);
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.wasted {
  color: var(--kt-warning, #9a6b12);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.group-files {
  padding: 4px 5px;
}

.group-file {
  min-height: 29px;
  display: grid;
  grid-template-columns: 52px minmax(0, 1fr) 27px 42px;
  align-items: center;
  gap: 4px;
  padding: 2px 5px;
  border-radius: var(--kt-radius-xs);
}

.group-file:hover {
  background: var(--kt-surface-hover);
}

.file-size {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.file-path {
  overflow: hidden;
  color: var(--kt-text-dim);
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--kt-fs-xs);
}

.group-file button {
  padding: 2px 3px;
  white-space: nowrap;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: 3px;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.group-file button:hover {
  color: var(--kt-accent);
  background: var(--kt-surface);
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1040px) {
  .tool-head p {
    display: none;
  }

  .summary-metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
