import { describe, expect, it, vi } from "vitest";
import { createUnlistenTracker } from "./useHostEvents";

describe("createUnlistenTracker", () => {
  it("dispose 注销全部已记账的监听", () => {
    const t = createUnlistenTracker();
    const a = vi.fn();
    const b = vi.fn();
    t.track(a);
    t.track(b);
    expect(t.size).toBe(2);

    t.dispose();
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenCalledTimes(1);
    expect(t.size).toBe(0);
    expect(t.isDisposed).toBe(true);
  });

  it("dispose 之后 track 的监听立刻注销（async onMounted 的竞态）", () => {
    const t = createUnlistenTracker();
    t.dispose();

    const late = vi.fn();
    t.track(late);
    expect(late).toHaveBeenCalledTimes(1);
    expect(t.size).toBe(0);
  });

  it("重复 dispose 不会二次注销", () => {
    const t = createUnlistenTracker();
    const un = vi.fn();
    t.track(un);

    t.dispose();
    t.dispose();
    expect(un).toHaveBeenCalledTimes(1);
  });

  it("dispose 之后继续 track 不会把监听再记进账本", () => {
    const t = createUnlistenTracker();
    t.dispose();
    t.track(vi.fn());
    expect(t.size).toBe(0);
  });
});
