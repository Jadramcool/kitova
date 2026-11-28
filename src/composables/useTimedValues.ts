import { readonly, shallowRef, watch } from "vue";

export interface TimedValue {
  value: number;
  sampledAt: number;
}

interface TimedValuesOptions {
  limit?: number;
}

/**
 * Keep timestamped samples for charts that expose per-point tooltips.
 * Missing values clear the window instead of leaving a stale tooltip behind.
 */
export function useTimedValues(
  source: () => number | null | undefined,
  sampledAt: () => number | null | undefined,
  options: TimedValuesOptions = {},
) {
  const { limit = 30 } = options;
  const history = shallowRef<TimedValue[]>([]);

  watch(
    [source, sampledAt],
    ([value, timestamp]) => {
      if (value === null || value === undefined || !Number.isFinite(value)) {
        history.value = [];
        return;
      }
      const at = timestamp ?? Date.now();
      history.value = [...history.value, { value, sampledAt: at }].slice(-Math.max(1, limit));
    },
    { immediate: true },
  );

  return readonly(history);
}
