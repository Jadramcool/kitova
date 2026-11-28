import { afterEach, describe, expect, it, vi } from "vitest";
import type { ApiResponse, HistoryEntry } from "../types";
import { newRequest } from "../lib/model";
import { useApiWorkbench } from "./useApiWorkbench";

afterEach(() => {
  vi.useRealTimers();
});

function historyResponse(): ApiResponse {
  return {
    status: 200,
    statusText: "OK",
    headers: [{ name: "content-type", value: "application/json" }],
    bodyText: '{"ok":true}',
    bodyBase64: null,
    bodyEncoding: "utf8",
    bodyBytes: 11,
    contentLength: 11,
    contentType: "application/json",
    elapsedMs: 15,
    finalUrl: "https://example.com/health",
    truncated: false,
    maxResponseBytes: 8 * 1024 * 1024,
  };
}

function historyEntry(response?: ApiResponse): HistoryEntry {
  const request = newRequest();
  request.url = "https://example.com/health";
  return {
    id: "history-1",
    request,
    response,
    sentAt: 1,
    status: 200,
    elapsedMs: 15,
  };
}

describe("API workbench history replay", () => {
  it("restores the saved request and response", () => {
    vi.useFakeTimers();
    const kit = useApiWorkbench();
    kit.loadHistory(historyEntry(historyResponse()));

    expect(kit.current.value.url).toBe("https://example.com/health");
    expect(kit.response.value?.status).toBe(200);
    expect(kit.prettyBody.value).toBe('{\n  "ok": true\n}');
    expect(kit.responseTab.value).toBe("pretty");
  });

  it("keeps legacy entries usable and explains the missing response", () => {
    vi.useFakeTimers();
    const kit = useApiWorkbench();
    kit.loadHistory(historyEntry());

    expect(kit.current.value.url).toBe("https://example.com/health");
    expect(kit.response.value).toBeNull();
    expect(kit.notice.value).toContain("旧版本");
  });
});
