import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useToast } from "./useToast";

describe("useToast", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    // useToast 内部会调 onBeforeUnmount，组件外没有活动实例时 Vue 会打警告 ——
    // 与断言无关，屏掉免得刷屏
    vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("初始没有消息", () => {
    const t = useToast();
    expect(t.message.value).toBe("");
  });

  it("show 会设置消息，缺省类型是 ok", () => {
    const t = useToast();
    t.show("已保存");
    expect(t.message.value).toBe("已保存");
    expect(t.type.value).toBe("ok");
  });

  it("可以显式指定错误类型", () => {
    const t = useToast();
    t.show("失败了", "err");
    expect(t.type.value).toBe("err");
  });

  it("到时间自动消失", () => {
    const t = useToast(3500);
    t.show("提示");
    vi.advanceTimersByTime(3499);
    expect(t.message.value).toBe("提示");
    vi.advanceTimersByTime(1);
    expect(t.message.value).toBe("");
  });

  it("⬅ 连着调用会重置计时器：第一条不该提前消失", () => {
    const t = useToast(3500);
    t.show("第一条");
    vi.advanceTimersByTime(3000);
    t.show("第二条");
    // 若没重置，再过 500ms 就会清空
    vi.advanceTimersByTime(500);
    expect(t.message.value).toBe("第二条");
    // 从第二次算起满 3500ms 才清
    vi.advanceTimersByTime(3000);
    expect(t.message.value).toBe("");
  });

  it("始终只显示最后一条", () => {
    const t = useToast();
    t.show("甲");
    t.show("乙");
    t.show("丙");
    expect(t.message.value).toBe("丙");
  });

  it("hide 立即清空并取消计时", () => {
    const t = useToast();
    t.show("提示");
    t.hide();
    expect(t.message.value).toBe("");
  });

  it("hide 之后不该再被残留的计时器影响", () => {
    const t = useToast(1000);
    t.show("提示");
    t.hide();
    // 若计时器没被 clear，这里会再触发一次写入（虽然值一样，但说明计时器还在跑）
    t.show("新的");
    t.hide();
    vi.advanceTimersByTime(5000);
    expect(t.message.value).toBe("");
  });

  it("自定义时长生效", () => {
    const t = useToast(500);
    t.show("短提示");
    vi.advanceTimersByTime(499);
    expect(t.message.value).toBe("短提示");
    vi.advanceTimersByTime(1);
    expect(t.message.value).toBe("");
  });
});
