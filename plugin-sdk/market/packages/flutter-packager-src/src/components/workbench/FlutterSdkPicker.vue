<script setup lang="ts">
import { computed } from "vue";
import { rootPathKey } from "../../lib/model";
import type { FlutterSdkInfo } from "../../types";

const path = defineModel<string>({ required: true });
const props = withDefaults(defineProps<{ sdks?: FlutterSdkInfo[]; adding?: boolean }>(), {
  sdks: () => [],
});
defineEmits<{ add: [] }>();

const selected = computed({
  get: () => {
    const key = rootPathKey(path.value);
    return props.sdks.find((sdk) => rootPathKey(sdk.path) === key)?.path ?? path.value;
  },
  set: (value: string) => {
    path.value = value;
  },
});
</script>

<template>
  <div class="sdk-picker">
    <label>
      <span>Flutter SDK</span>
      <select v-model="selected" :title="selected || '项目 FVM → FLUTTER_ROOT → PATH'">
        <option value="">自动解析（FVM / PATH）</option>
        <option v-if="selected && !sdks.some((sdk) => sdk.path === selected)" :value="selected">
          {{ selected }}
        </option>
        <option v-for="sdk in sdks" :key="sdk.path" :value="sdk.path">
          {{ sdk.version === "unknown" ? "版本未知" : sdk.version }} · {{ sdk.path }}
        </option>
      </select>
    </label>
    <button type="button" :disabled="adding" @click="$emit('add')">
      {{ adding ? "读取中…" : "添加 SDK" }}
    </button>
  </div>
</template>

<style scoped>
.sdk-picker {
  display: flex;
  align-items: flex-end;
  gap: 6px;
  min-width: 0;
}
.sdk-picker label {
  display: grid;
  flex: 1;
  min-width: 0;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}
.sdk-picker select,
.sdk-picker button {
  height: 30px;
  min-width: 0;
  padding: 0 8px;
  border: 1px solid var(--kt-border);
  border-radius: 4px;
  background: var(--kt-surface);
  color: var(--kt-text);
  font: inherit;
  font-size: var(--kt-fs-sm);
}
.sdk-picker select { width: 100%; }
.sdk-picker button { white-space: nowrap; cursor: pointer; }
.sdk-picker button:hover { background: var(--kt-surface-hover); }
</style>
