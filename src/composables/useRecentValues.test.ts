import { effectScope, nextTick, shallowRef } from "vue";
import { describe, expect, it } from "vitest";
import { useRecentValues } from "./useRecentValues";

describe("useRecentValues", () => {
  it("keeps only the requested number of samples", async () => {
    const current = shallowRef(1);
    let values: ReturnType<typeof useRecentValues> | undefined;
    const scope = effectScope();
    scope.run(() => {
      values = useRecentValues(() => current.value, { limit: 2 });
    });

    current.value = 2;
    await nextTick();
    current.value = 3;
    await nextTick();

    expect(values?.value).toEqual([2, 3]);
    scope.stop();
  });

  it("clears a trend when hardware stops reporting", async () => {
    const current = shallowRef<number | null>(42);
    let values: ReturnType<typeof useRecentValues> | undefined;
    const scope = effectScope();
    scope.run(() => {
      values = useRecentValues(() => current.value);
    });
    expect(values?.value).toEqual([42]);

    current.value = null;
    await nextTick();

    expect(values?.value).toEqual([]);
    scope.stop();
  });

  it("advances with each sample tick even when the scalar reading is unchanged", async () => {
    const current = shallowRef(42);
    const sampledAt = shallowRef(1_000);
    let values: ReturnType<typeof useRecentValues> | undefined;
    const scope = effectScope();
    scope.run(() => {
      values = useRecentValues(() => current.value, {
        sampledAt: () => sampledAt.value,
      });
    });
    expect(values?.value).toEqual([42]);

    sampledAt.value = 2_000;
    await nextTick();
    sampledAt.value = 3_000;
    await nextTick();

    expect(values?.value).toEqual([42, 42, 42]);
    scope.stop();
  });
});
