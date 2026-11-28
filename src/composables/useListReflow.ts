import { onBeforeUnmount, onBeforeUpdate, onUpdated, type Ref } from "vue";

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
 */
export function useListReflow(root: Ref<HTMLElement | null>, selector = "[data-reflow-key]") {
  let previous = new Map<string, Point>();
  let captured = false;
  let frame = 0;
  let disposed = false;
  const running = new Set<Animation>();
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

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

  onBeforeUpdate(() => {
    const element = root.value;
    if (!element) return;

    previous = collectPositions(element, selector);
    captured = previous.size > 0;

    // 量完当前视觉位置后再取消上一轮，快速输入时仍从眼前位置继续补位。
    window.cancelAnimationFrame(frame);
    stopAnimations();
  });

  onUpdated(() => {
    if (!captured || reducedMotion.matches) {
      previous.clear();
      captured = false;
      return;
    }

    const oldPositions = previous;
    previous = new Map();
    captured = false;

    frame = window.requestAnimationFrame(() => {
      const element = root.value;
      if (!element || disposed) return;

      for (const item of element.querySelectorAll<HTMLElement>(selector)) {
        const key = item.dataset.reflowKey;
        if (!key) continue;
        const before = oldPositions.get(key);

        if (!before) {
          track(
            item.animate([{ opacity: 0 }, { opacity: 1 }], {
              duration: ENTER_DURATION,
              easing: "linear",
            }),
          );
          continue;
        }

        const after = item.getBoundingClientRect();
        if (after.width === 0 && after.height === 0) continue;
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

  onBeforeUnmount(() => {
    disposed = true;
    window.cancelAnimationFrame(frame);
    stopAnimations();
  });
}
