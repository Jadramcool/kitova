<script setup lang="ts">
import { computed } from "vue";
import {
  launcherErrorSource,
  launcherResultSource,
  launcherResultSourceDetail,
} from "../../lib/launcherResults";
import type { LauncherQueryError, LauncherResult } from "../../types/launcher";

const props = withDefaults(
  defineProps<{
    results: LauncherResult[];
    errors?: LauncherQueryError[];
    selectedIndex?: number;
    loading?: boolean;
    stale?: boolean;
    runningKey?: string;
    query?: string;
    transportError?: string;
  }>(),
  {
    errors: () => [],
    selectedIndex: -1,
    loading: false,
    stale: false,
    runningKey: "",
    query: "",
    transportError: "",
  },
);

const emit = defineEmits<{
  activate: [result: LauncherResult];
}>();

const disabled = computed(() => props.loading || props.stale);
const stateLabel = computed(() => {
  if (props.loading) return "正在实时搜索…";
  if (props.errors.length) {
    return `实时结果 · ${props.results.length} 项 · ${props.errors.length} 个错误`;
  }
  if (props.stale) return "旧结果已禁用";
  if (props.query.trim()) return `实时结果 · ${props.results.length} 项`;
  return "输入 query 搜索插件";
});
const showSection = computed(
  () =>
    props.loading ||
    props.results.length > 0 ||
    props.errors.length > 0 ||
    Boolean(props.transportError),
);
</script>

<template>
  <section
    v-if="showSection"
    class="launcher-results-section"
    aria-label="插件实时搜索结果"
    :aria-busy="loading"
  >
    <div class="section-head">
      <span>插件实时结果</span>
      <span>{{ stateLabel }}</span>
    </div>

    <div
      v-if="transportError || errors.length"
      class="result-errors"
      role="alert"
      aria-live="polite"
    >
      <p v-if="transportError">实时查询失败：{{ transportError }}</p>
      <p v-for="error in errors" :key="`${error.pluginId}:${error.message}`">
        {{ launcherErrorSource(error) }}：{{ error.message }}
      </p>
    </div>

    <div v-if="results.length" class="result-list" role="listbox" aria-label="插件实时搜索结果">
      <button
        v-for="(result, index) in results"
        :key="result.key"
        class="launcher-result-row"
        :class="{ selected: index === selectedIndex, stale: disabled }"
        type="button"
        role="option"
        :aria-selected="index === selectedIndex"
        :aria-disabled="disabled"
        :disabled="disabled"
        :title="result.subtitle || result.title"
        @click="emit('activate', result)"
      >
        <span class="result-kind" aria-hidden="true">插件</span>
        <span class="result-copy">
          <span class="result-title">{{ result.title }}</span>
          <span v-if="result.subtitle" class="result-subtitle">{{ result.subtitle }}</span>
        </span>
        <span class="result-source" :title="launcherResultSourceDetail(result)">
          {{ launcherResultSource(result) }}
        </span>
        <span v-if="runningKey === result.key" class="result-running" aria-label="已交给插件">
          已交回
        </span>
      </button>
    </div>

    <div v-else-if="loading" class="result-loading" role="status">正在实时搜索插件结果…</div>
  </section>
</template>

<style scoped>
.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 24px;
  padding: 0 var(--kt-space-1);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.section-head span:first-child {
  color: var(--kt-text-dim);
  font-weight: 600;
}

.result-errors {
  display: grid;
  gap: 3px;
  margin: 3px 0 6px;
  padding: 6px 8px;
  color: var(--kt-danger);
  background: var(--kt-danger-soft);
  border: 1px solid color-mix(in srgb, var(--kt-danger) 35%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.result-errors p {
  margin: 0;
}

.result-list {
  display: grid;
  gap: 4px;
}

.launcher-result-row {
  width: 100%;
  min-width: 0;
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 7px 10px;
  color: var(--kt-text);
  text-align: left;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.launcher-result-row:hover {
  background: var(--kt-surface-hover);
  border-color: var(--kt-border-strong);
}

.launcher-result-row.selected {
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.launcher-result-row.stale {
  cursor: default;
  opacity: 0.58;
}

.result-kind {
  flex: 0 0 auto;
  padding: 2px 6px;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid currentColor;
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  font-weight: 600;
  line-height: 1.2;
}

.result-copy {
  min-width: 0;
  flex: 1;
  display: grid;
  gap: 2px;
}

.result-title,
.result-subtitle {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result-title {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.result-subtitle {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.result-source {
  max-width: 28%;
  flex: 0 1 auto;
  overflow: hidden;
  padding: 2px 7px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border-radius: var(--kt-radius-full);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result-running {
  flex: 0 0 auto;
  color: var(--kt-running);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.result-loading {
  min-height: 44px;
  display: grid;
  place-items: center;
  color: var(--kt-text-muted);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-xs);
}

@media (max-width: 560px) {
  .result-source {
    max-width: 34%;
  }
}
</style>
