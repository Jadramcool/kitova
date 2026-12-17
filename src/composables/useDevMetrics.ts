/**
 * 开发环境资源采样（**只在 DEV 构建里用**）。
 *
 * 每 1.5s 向宿主取一次「当前项目进程树」的内存 / CPU：
 * 宿主进程 + 它拉起的 WebView2 子进程（Vite / cargo 不是它的子进程，不在内）。
 * 发布构建里宿主命令只返回一句错误，前端也不会渲染这块 UI。
 */
import { onMounted, onUnmounted, ref } from "vue";
import { api } from "../api";
import type { DevMetrics } from "../types";

/** 保留多少个采样点（40 × 1.5s ≈ 60s 趋势） */
const HISTORY = 40;

/** 采样间隔：够看清抖动，又不至于让监控本身变成负担 */
const INTERVAL_MS = 1500;

export function useDevMetrics(intervalMs = INTERVAL_MS) {
  const latest = ref<DevMetrics | null>(null);
  const history = ref<{ cpu: number; rss: number }[]>([]);
  const error = ref("");

  let timer: number | undefined;
  let busy = false;

  async function tick() {
    // 上一次还没回来就跳过这一拍：命令是同步采集，不该堆积
    if (busy) return;
    busy = true;
    try {
      const m = await api.devMetrics();
      latest.value = m;
      error.value = "";
      const next = [...history.value, { cpu: m.cpu, rss: m.rss }];
      history.value = next.length > HISTORY ? next.slice(next.length - HISTORY) : next;
    } catch (e) {
      error.value = String(e);
    } finally {
      busy = false;
    }
  }

  function start() {
    if (timer !== undefined) return;
    void tick();
    timer = window.setInterval(tick, intervalMs);
  }

  function stop() {
    if (timer !== undefined) {
      window.clearInterval(timer);
      timer = undefined;
    }
  }

  function onVisibilityChange() {
    if (document.hidden) stop();
    else start();
  }

  onMounted(() => {
    if (!document.hidden) start();
    document.addEventListener("visibilitychange", onVisibilityChange);
  });
  onUnmounted(() => {
    stop();
    document.removeEventListener("visibilitychange", onVisibilityChange);
  });

  return { latest, history, error };
}
