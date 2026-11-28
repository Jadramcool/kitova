import { effectScope, nextTick, shallowRef } from "vue";
import { describe, expect, it } from "vitest";
import { useTimedValues } from "./useTimedValues";

describe("useTimedValues", () => {
  it("keeps each value with its sample timestamp", async () => {
    const value = shallowRef<number | null>(18);
    const sampledAt = shallowRef(1_000);
    let history: ReturnType<typeof useTimedValues> | undefined;
    const scope = effectScope();
    scope.run(() => {
      history = useTimedValues(
        () => value.value,
        () => sampledAt.value,
      );
    });

    value.value = 26;
    sampledAt.value = 2_000;
    await nextTick();

    expect(history?.value).toEqual([
      { value: 18, sampledAt: 1_000 },
      { value: 26, sampledAt: 2_000 },
    ]);
    scope.stop();
  });

  it("clears timestamps when the metric is not reported", async () => {
    const value = shallowRef<number | null>(42);
    const sampledAt = shallowRef(1_000);
    let history: ReturnType<typeof useTimedValues> | undefined;
    const scope = effectScope();
    scope.run(() => {
      history = useTimedValues(
        () => value.value,
        () => sampledAt.value,
      );
    });

    value.value = null;
    await nextTick();

    expect(history?.value).toEqual([]);
    scope.stop();
  });
});
