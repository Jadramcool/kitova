<script setup lang="ts">
import { computed } from "vue";
import { buildLaunchCommandPreview } from "../../lib/launchCommand";
import type { RunMode } from "../../types";

const props = defineProps<{
  request: "launch" | "attach";
  cwd: string;
  deviceId: string;
  mode: RunMode;
  program: string;
  sdkPath: string;
  toolArgs: string;
  programArgs: string;
  attachUri: string;
  env: Record<string, string>;
  noDebug: boolean;
  stopOnEntry: boolean;
  runViaFlutter: boolean;
  customTool: string;
}>();

const emit = defineEmits<{
  copy: [text: string];
}>();

const commandPreview = computed(() => buildLaunchCommandPreview({ ...props }));
</script>

<template>
  <section class="command-preview">
    <header>
      <div>
        <strong>启动命令</strong>
      </div>
      <button type="button" @click="emit('copy', commandPreview)">复制命令</button>
    </header>
    <pre aria-live="polite">{{ commandPreview }}</pre>
  </section>
</template>

<style scoped>
.command-preview {
  min-width: 0;
  height: clamp(170px, 22vh, 210px);
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface-2);
  border-top: 1px solid var(--kt-border);
}

.command-preview > header {
  min-height: 34px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
}

.command-preview > header > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 6px;
}

.command-preview strong {
  font-size: var(--kt-fs-sm);
}

.command-preview header button {
  min-height: 26px;
  padding: 0 8px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-sm);
}

.command-preview pre {
  min-height: 56px;
  flex: 1 1 auto;
  overflow: auto;
  margin: 0 9px;
  padding: 7px 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xs);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}
</style>
