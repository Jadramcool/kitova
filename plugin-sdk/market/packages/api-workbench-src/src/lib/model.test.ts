import { describe, expect, it } from "vitest";
import { normalizeStore, newRequest, newRow } from "./model";

describe("workbench store migration", () => {
  it("moves legacy URL query parameters into the params tab", () => {
    const current = newRequest();
    current.url = "https://api.example.com/permissions?permissions=%5B%22read%22%5D&empty=";

    const store = normalizeStore({
      version: 1,
      current,
      savedRequests: [current],
      history: [
        {
          id: "history-1",
          request: current,
          sentAt: 1,
          status: 200,
          elapsedMs: 10,
        },
      ],
      environments: [],
      activeEnvironmentId: "",
    });

    const expectedParams = [
      ["permissions", '["read"]'],
      ["empty", ""],
    ];
    expect(store.current.url).toBe("https://api.example.com/permissions");
    expect(store.current.params.map((row) => [row.key, row.value])).toEqual(expectedParams);
    expect(store.savedRequests[0]?.url).toBe("https://api.example.com/permissions");
    expect(store.savedRequests[0]?.params.map((row) => [row.key, row.value])).toEqual(expectedParams);
    expect(store.history[0]?.request.url).toBe("https://api.example.com/permissions");
    expect(store.history[0]?.request.params.map((row) => [row.key, row.value])).toEqual(expectedParams);
  });

  it("preserves existing explicit params", () => {
    const current = newRequest();
    current.url = "https://api.example.com/permissions?from=url";
    current.params = [newRow("from", "params")];

    const store = normalizeStore({
      version: 1,
      current,
      savedRequests: [],
      history: [],
      environments: [],
      activeEnvironmentId: "",
    });

    expect(store.current.url).toBe("https://api.example.com/permissions?from=url");
    expect(store.current.params.map((row) => [row.key, row.value])).toEqual([
      ["from", "params"],
    ]);
  });

  it("preserves response snapshots in history", () => {
    const current = newRequest();
    current.url = "https://api.example.com/health";
    const store = normalizeStore({
      version: 1,
      current,
      savedRequests: [],
      history: [
        {
          id: "history-1",
          request: current,
          sentAt: 1,
          status: 200,
          elapsedMs: 10,
          response: {
            status: 200,
            statusText: "OK",
            headers: [{ name: "content-type", value: "application/json" }],
            bodyText: '{"ok":true}',
            bodyBase64: null,
            bodyEncoding: "utf8",
            bodyBytes: 11,
            contentLength: 11,
            contentType: "application/json",
            elapsedMs: 10,
            finalUrl: current.url,
            truncated: false,
            maxResponseBytes: 8 * 1024 * 1024,
          },
        },
      ],
      environments: [],
      activeEnvironmentId: "",
    });

    expect(store.history[0]?.response?.bodyText).toBe('{"ok":true}');
  });
});
