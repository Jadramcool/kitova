import { describe, expect, it } from "vitest";
import type { ApiResponse } from "../types";
import {
  HISTORY_RESPONSE_BODY_LIMIT,
  normalizeHistoryResponse,
  snapshotResponse,
} from "./history";

function response(bodyText: string): ApiResponse {
  return {
    status: 200,
    statusText: "OK",
    headers: [{ name: "content-type", value: "application/json" }],
    bodyText,
    bodyBase64: null,
    bodyEncoding: "utf8",
    bodyBytes: bodyText.length,
    contentLength: bodyText.length,
    contentType: "application/json",
    elapsedMs: 12,
    finalUrl: "https://example.com/api",
    truncated: false,
    maxResponseBytes: 8 * 1024 * 1024,
  };
}

describe("API response history snapshots", () => {
  it("copies a response for later replay", () => {
    const source = response('{"ok":true}');
    const snapshot = snapshotResponse(source);
    snapshot.headers[0]!.value = "changed";

    expect(snapshot.bodyText).toBe('{"ok":true}');
    expect(source.headers[0]?.value).toBe("application/json");
  });

  it("limits large response bodies and marks them truncated", () => {
    const snapshot = snapshotResponse(response("x".repeat(HISTORY_RESPONSE_BODY_LIMIT + 1)));

    expect(snapshot.bodyText).toHaveLength(HISTORY_RESPONSE_BODY_LIMIT);
    expect(snapshot.truncated).toBe(true);
  });

  it("rejects legacy entries without a response snapshot", () => {
    expect(normalizeHistoryResponse(undefined)).toBeUndefined();
    expect(normalizeHistoryResponse({ bodyText: "{}" })).toBeUndefined();
  });
});
