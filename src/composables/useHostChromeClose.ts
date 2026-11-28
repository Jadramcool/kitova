import { readonly, shallowRef } from "vue";

interface CloseResponse {
  id?: unknown;
  allowed?: unknown;
}

interface UseHostChromeCloseOptions {
  canNotify: () => boolean;
  notifyBeforeClose: (requestId: string) => void;
  destroy: () => Promise<unknown>;
  timeoutMs?: number;
}

/**
 * Host Chrome 顶层窗口的唯一关闭入口。
 *
 * iframe 内的 Tauri close 事件不能可靠完成 destroy，因此由宿主先询问插件是否允许关闭，
 * 收到允许后再强制销毁窗口。插件无响应时超时放行，避免用户被坏插件锁死。
 */
export function useHostChromeClose(options: UseHostChromeCloseOptions) {
  const { canNotify, notifyBeforeClose, destroy, timeoutMs = 1500 } = options;
  const closing = shallowRef(false);
  let requestSequence = 0;
  let pendingId: string | null = null;
  let pendingResolve: ((allowed: boolean) => void) | null = null;
  let timeoutId: ReturnType<typeof setTimeout> | undefined;

  function settle(allowed: boolean): void {
    if (timeoutId !== undefined) {
      clearTimeout(timeoutId);
      timeoutId = undefined;
    }
    const resolve = pendingResolve;
    pendingResolve = null;
    pendingId = null;
    resolve?.(allowed);
  }

  async function requestClose(): Promise<void> {
    if (closing.value) return;
    closing.value = true;

    let allowed = true;
    if (canNotify()) {
      allowed = await new Promise<boolean>((resolve) => {
        const id = `close-${++requestSequence}`;
        pendingId = id;
        pendingResolve = resolve;
        timeoutId = setTimeout(() => settle(true), timeoutMs);
        try {
          notifyBeforeClose(id);
        } catch {
          settle(true);
        }
      });
    }

    if (!allowed) {
      closing.value = false;
      return;
    }

    try {
      await destroy();
    } catch {
      closing.value = false;
    }
  }

  function handleCloseResponse(payload: unknown): boolean {
    if (!payload || typeof payload !== "object") return false;
    const response = payload as CloseResponse;
    if (typeof response.id !== "string" || response.id !== pendingId) return false;
    settle(response.allowed === true);
    return true;
  }

  function dispose(): void {
    if (pendingResolve) settle(false);
    closing.value = false;
  }

  return {
    isClosing: readonly(closing),
    requestClose,
    handleCloseResponse,
    dispose,
  };
}
