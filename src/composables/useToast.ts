import { onBeforeUnmount, ref } from "vue";

export type ToastType = "ok" | "err";

/**
 * 轻提示（Toast）。
 *
 * 连续调用 `show` 会重置计时器，始终只显示最后一条；组件卸载时自动清理。
 *
 * @param duration 自动消失时间（毫秒）
 */
export function useToast(duration = 3500) {
  const message = ref("");
  const type = ref<ToastType>("ok");
  let timer: number | undefined;

  function show(msg: string, t: ToastType = "ok") {
    message.value = msg;
    type.value = t;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => (message.value = ""), duration);
  }

  function hide() {
    window.clearTimeout(timer);
    message.value = "";
  }

  onBeforeUnmount(hide);

  return { message, type, show, hide };
}
