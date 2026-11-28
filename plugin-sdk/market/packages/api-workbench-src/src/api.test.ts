import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "./api";
import { newRequest, newRow } from "./lib/model";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("API workbench native bridge", () => {
  it("sends enabled query params with resolved headers and variables", async () => {
    const invoke = vi.fn(async () => ({ status: 200 }));
    vi.stubGlobal("__TAURI__", { core: { invoke } });

    const request = newRequest();
    request.url = "{{baseUrl}}/permissions";
    request.params = [newRow("permissions", '["read","write"]')];
    request.headers = [newRow("Authorization", "Bearer {{token}}")];

    await api.sendRequest(
      request,
      new Map([
        ["baseUrl", "https://api.example.com"],
        ["token", "secret"],
      ]),
    );

    expect(invoke).toHaveBeenCalledWith("native_call", {
      method: "send_request",
      params: expect.objectContaining({
        url: "https://api.example.com/permissions?permissions=%5B%22read%22%2C%22write%22%5D",
        headers: [
          {
            enabled: true,
            name: "Authorization",
            value: "Bearer secret",
          },
        ],
      }),
    });
  });
});
