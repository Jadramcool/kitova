import {
  computed,
  nextTick,
  onBeforeUnmount,
  toValue,
  watch,
  type MaybeRefOrGetter,
  type Ref,
} from "vue";

const MOVE_DURATION = 180;
const ENTER_DURATION = 120;

type Point = { x: number; y: number };

function collectPositions(root: HTMLElement, selector: string) {
  const positions = new Map<string, Point>();
  for (const element of root.querySelectorAll<HTMLElement>(selector)) {
    const key = element.dataset.reflowKey;
    if (!key) continue;
    const rect = element.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) continue;
    positions.set(key, { x: rect.left, y: rect.top });
  }
  return positions;
}

/**
 * 筛选结果列表的 FLIP 补位。
 *
 * 删除项直接退出布局，剩余项从旧坐标滑到新槽位；新项只做淡入。
 * 这样不会再叠加缩放与上下漂浮，也不会等离场动画结束后才补位。
 *
 * 只在调用方提供的可见项 key 顺序真正变化时才量 DOM；toast、输入内容等
 * 不改变列表顺序的更新不会触发 getBoundingClientRect()。
 */
export function useListReflow(
  root: Ref<HTMLElement | null>,
  keys: MaybeRefOrGetter<readonly string[]>,
  selector = "[data-reflow-key]",
) {
  let previous = new Map<string, Point>();
  let captured = false;
  let frame = 0;
  let changeRequest = 0;
  let disposed = false;
  const running = new Set<Animation>();
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
  const keyOrder = computed(() => toValue(keys).join("\u0000"));

  function stopAnimations() {
    for (const animation of running) animation.cancel();
    running.clear();
  }

  function track(animation: Animation) {
    running.add(animation);
    void animation.finished
      .catch(() => undefined)
      .finally(() => {
        running.delete(animation);
      });
  }

  watch(
    keyOrder,
    () => {
      const request = ++changeRequest;
      window.cancelAnimationFrame(frame);
      stopAnimations();

      if (reducedMotion.matches) {
        previous.clear();
        captured = false;
        return;
      }

      const element = root.value;
      if (!element) {
        previous.clear();
        captured = false;
        return;
      }

      previous = collectPositions(element, selector);
      captured = previous.size > 0;
      if (!captured) return;

      void nextTick(() => {
        if (disposed || request !== changeRequest) return;

        const oldPositions = previous;
        previous = new Map();
        captured = false;

        frame = window.requestAnimationFrame(() => {
          const current = root.value;
          if (!current || disposed || request !== changeRequest) return;

          const items = current.querySelectorAll<HTMLElement>(selector);
          const measurements: { item: HTMLElement; before: Point | undefined; after: DOMRect }[] =
            [];
          for (const item of items) {
            const key = item.dataset.reflowKey;
            if (!key) continue;
            const after = item.getBoundingClientRect();
            if (after.width === 0 && after.height === 0) continue;
            measurements.push({ item, before: oldPositions.get(key), after });
          }

          for (const { item, before, after } of measurements) {
            if (!before) {
              track(
                item.animate([{ opacity: 0 }, { opacity: 1 }], {
                  duration: ENTER_DURATION,
                  easing: "linear",
                }),
              );
              continue;
            }

            const dx = before.x - after.x;
            const dy = before.y - after.y;
            if (Math.abs(dx) < 1 && Math.abs(dy) < 1) continue;

            track(
              item.animate(
                [
                  { transform: `translate3d(${dx}px, ${dy}px, 0)` },
                  { transform: "translate3d(0, 0, 0)" },
                ],
                { duration: MOVE_DURATION, easing: "linear" },
              ),
            );
          }
        });
      });
    },
    { flush: "pre" },
  );

  onBeforeUnmount(() => {
    disposed = true;
    changeRequest += 1;
    window.cancelAnimationFrame(frame);
    stopAnimations();
  });
}
