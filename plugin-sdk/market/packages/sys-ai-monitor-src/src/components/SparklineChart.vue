<script setup lang="ts">
import { computed } from "vue";

const props = withDefaults(
  defineProps<{
    values: number[];
    tone?: "cpu" | "gpu" | "memory" | "network";
    label?: string;
    maxValue?: number;
  }>(),
  {
    tone: "cpu",
    label: "",
  },
);

const width = 180;
const height = 58;
const padding = 4;
const points = computed(() => {
  const values = props.values.length ? props.values : [0];
  const max = props.maxValue && props.maxValue > 0 ? props.maxValue : Math.max(1, ...values) * 1.18;
  return values.map((value, index) => {
    const x =
      padding + (index / Math.max(1, values.length - 1)) * (width - padding * 2);
    const y = height - padding - (Math.max(0, value) / max) * (height - padding * 2);
    return [x, y] as const;
  });
});

const linePath = computed(() => {
  if (!points.value.length) return "";
  return points.value
    .map((point, index) => (index === 0 ? "M" : "L") + point[0] + " " + point[1])
    .join(" ");
});

const areaPath = computed(() => {
  if (!points.value.length) return "";
  const first = points.value[0];
  const last = points.value[points.value.length - 1];
  return linePath.value + " L" + last[0] + " " + height + " L" + first[0] + " " + height + " Z";
});
</script>

<template>
  <svg
    class="spark"
    :class="'tone-' + tone"
    viewBox="0 0 180 58"
    preserveAspectRatio="none"
    role="img"
    :aria-label="label"
  >
    <path class="spark-area" :d="areaPath" />
    <path class="spark-line" :d="linePath" />
  </svg>
</template>

<style scoped>
.spark {
  display: block;
  inline-size: 100%;
  block-size: 58px;
  color: #2ea8df;
  overflow: visible;
}

.spark-line,
.spark-area {
  vector-effect: non-scaling-stroke;
}

.spark-line {
  fill: none;
  stroke: currentColor;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.spark-area {
  fill: currentColor;
  opacity: 0.1;
}

.tone-gpu {
  color: #34b87a;
}

.tone-memory {
  color: #647bea;
}

.tone-network {
  color: #29a9d8;
}
</style>
