<script setup lang="ts">
import { computed } from "vue";
import { clampPercent, formatPercent } from "../lib/format";

const props = withDefaults(
  defineProps<{
    value: number | null;
    tone?: "cpu" | "gpu" | "memory" | "violet";
    compact?: boolean;
  }>(),
  {
    tone: "cpu",
    compact: false,
  },
);

const radius = 31;
const circumference = 2 * Math.PI * radius;
const percent = computed(() => clampPercent(props.value));
const dashOffset = computed(() => circumference * (1 - percent.value / 100));
</script>

<template>
  <div class="ring-wrap" :class="[{ compact }, 'tone-' + tone]">
    <svg class="ring" viewBox="0 0 76 76" aria-hidden="true">
      <circle class="ring-track" cx="38" cy="38" :r="radius" />
      <circle
        class="ring-value"
        cx="38"
        cy="38"
        :r="radius"
        :stroke-dasharray="circumference"
        :stroke-dashoffset="dashOffset"
      />
    </svg>
    <strong class="ring-label">{{ formatPercent(value) }}</strong>
  </div>
</template>

<style scoped>
.ring-wrap {
  position: relative;
  inline-size: 84px;
  block-size: 84px;
  flex: 0 0 auto;
  color: var(--ring-color);
}

.ring-wrap.compact {
  inline-size: 62px;
  block-size: 62px;
}

.ring {
  inline-size: 100%;
  block-size: 100%;
  transform: rotate(-90deg);
}

.ring-track,
.ring-value {
  fill: none;
  stroke-width: 7;
}

.ring-track {
  stroke: color-mix(in srgb, var(--kt-border) 82%, transparent);
}

.ring-value {
  stroke: currentColor;
  stroke-linecap: round;
  transition: stroke-dashoffset var(--kt-dur) var(--kt-ease);
}

.ring-label {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  color: var(--kt-text);
  font-size: var(--kt-fs-lg);
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.03em;
}

.compact .ring-label {
  font-size: var(--kt-fs-md);
}

.tone-cpu {
  --ring-color: #2ea8df;
}

.tone-gpu {
  --ring-color: #34b87a;
}

.tone-memory {
  --ring-color: #647bea;
}

.tone-violet {
  --ring-color: #9b6cf2;
}
</style>
