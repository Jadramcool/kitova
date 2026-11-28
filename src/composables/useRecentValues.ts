import { readonly, shallowRef, watch } from "vue";

interface RecentValuesOptions {
  limit?: number;
  resetOnMissing?: boolean;
}

/**
 * Keep a bounded, latest-first sampling window for a live scalar metric.
 * Missing readings clear the window by default so a chart never bridges
 * across an interval where the hardware was not reporting.
 */
export function useRecentValues(
  source: () => number | null | undefined,
  options: RecentValuesOptions = {},
) {
  const { limit = 30, resetOnMissing = true } = options;
  const history = shallowRef<number[]>([]);

  watch(
    source,
    (value) => {
      if (value === null || value === undefined || !Number.isFinite(value)) {
        if (resetOnMissing) history.value = [];
        return;
      }
      history.value = [...history.value, value].slice(-Math.max(1, limit));
    },
    { immediate: true },
  );

  return readonly(history);
}
