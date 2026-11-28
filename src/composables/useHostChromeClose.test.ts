import { afterEach, describe, expect, it, vi } from "vitest";
import { useHostChromeClose } from "./useHostChromeClose";

describe("useHostChromeClose", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("destroys the window after the plugin allows closing", async () => {
    let requestId = "";
    const destroy = vi.fn(async () => undefined);
    const close = useHostChromeClose({
      canNotify: () => true,
      notifyBeforeClose: (id) => {
        requestId = id;
      },
      destroy,
    });

    const pending = close.requestClose();
    expect(close.isClosing.value).toBe(true);
    expect(requestId).toMatch(/^close-\d+$/);

    expect(close.handleCloseResponse({ id: requestId, allowed: true })).toBe(true);
    await pending;
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("keeps the window open when the plugin denies closing and permits a retry", async () => {
    const requestIds: string[] = [];
    const destroy = vi.fn(async () => undefined);
    const close = useHostChromeClose({
      canNotify: () => true,
      notifyBeforeClose: (id) => requestIds.push(id),
      destroy,
    });

    const denied = close.requestClose();
    close.handleCloseResponse({ id: requestIds[0], allowed: false });
    await denied;
    expect(destroy).not.toHaveBeenCalled();
    expect(close.isClosing.value).toBe(false);

    const allowed = close.requestClose();
    close.handleCloseResponse({ id: requestIds[1], allowed: true });
    await allowed;
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("closes after timeout when the plugin does not respond", async () => {
    vi.useFakeTimers();
    const destroy = vi.fn(async () => undefined);
    const close = useHostChromeClose({
      canNotify: () => true,
      notifyBeforeClose: () => undefined,
      destroy,
      timeoutMs: 50,
    });

    const pending = close.requestClose();
    await vi.advanceTimersByTimeAsync(50);
    await pending;
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("destroys immediately when there is no plugin frame to ask", async () => {
    const notify = vi.fn();
    const destroy = vi.fn(async () => undefined);
    const close = useHostChromeClose({
      canNotify: () => false,
      notifyBeforeClose: notify,
      destroy,
    });

    await close.requestClose();
    expect(notify).not.toHaveBeenCalled();
    expect(destroy).toHaveBeenCalledOnce();
  });

  it("ignores stale or malformed close responses", () => {
    const close = useHostChromeClose({
      canNotify: () => true,
      notifyBeforeClose: () => undefined,
      destroy: async () => undefined,
    });

    void close.requestClose();
    expect(close.handleCloseResponse({ id: "stale", allowed: true })).toBe(false);
    expect(close.handleCloseResponse(null)).toBe(false);
    close.dispose();
  });
});
