/**
 * 宿主事件订阅的托管器：**注册即记账，卸载即注销**。
 *
 * 为什么必须有它：本应用的视图用 v-if 切换（见 App.vue 的 stage），每次切页都会
 * 销毁并重建组件。而 Tauri 的 listen() 注册的是**窗口级**监听，不随组件销毁 ——
 * 不注销就会持续累积：切 10 次「工具箱」就留下 30 个监听器，之后一次
 * toolbox-changed 会触发 30 次 scheduleSync、10 次 toolbox_catalog 调用
 * （每次都做全量插件克隆 + 磁盘读）。越用越慢，而且不会自己恢复。
 *
 * 还有第二个坑：这些页面的 onMounted 都是 async，listen 排在若干 await 之后 ——
 * 用户快速切页时组件已经卸载、promise 才 resolve。所以「已卸载」状态下拿到的
 * 监听必须**当场注销**，而不是记进一个已经清空的账本。
 *
 * 记账逻辑抽成不依赖 Vue 的 createUnlistenTracker，便于直接单测
 * （与本项目「先把纯逻辑抽出来再测」的做法一致）。
 */
import { onBeforeUnmount } from "vue";
import type { UnlistenFn } from "@tauri-apps/api/event";

/** 纯逻辑部分：不依赖 Vue，可直接单测 */
export function createUnlistenTracker() {
  const pending: UnlistenFn[] = [];
  let disposed = false;

  return {
    /** 记账；若已卸载则立刻注销（覆盖 await 之后才 resolve 的那一类泄漏） */
    track(un: UnlistenFn) {
      if (disposed) {
        un();
        return;
      }
      pending.push(un);
    },
    /** 注销全部并进入「已卸载」状态；重复调用安全 */
    dispose() {
      disposed = true;
      for (const un of pending.splice(0)) un();
    },
    /** 仍在记账的监听数（测试用） */
    get size() {
      return pending.length;
    },
    get isDisposed() {
      return disposed;
    },
  };
}

/**
 * 组件内用法：
 *   const track = useHostEvents();
 *   track(await listen(EVENTS.PLUGINS_CHANGED, handler));
 */
export function useHostEvents(): (un: UnlistenFn) => void {
  const tracker = createUnlistenTracker();
  onBeforeUnmount(() => tracker.dispose());
  return (un: UnlistenFn) => tracker.track(un);
}
