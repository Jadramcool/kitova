import { describe, expect, it } from "vitest";
import { describeRequestFailure } from "./requestError";

describe("request error messages", () => {
  it("unwraps JSON-RPC timeout errors without exposing the request URL", () => {
    const failure = describeRequestFailure(
      `Error invoking remote method 'native_call': Error: ${JSON.stringify({
        code: -32000,
        message:
          "请求失败：error sending request for url (http://127.0.0.1/slow?token=secret): operation timed out",
      })}`,
      1800,
    );

    expect(failure.kind).toBe("timeout");
    expect(failure.title).toBe("请求超时（1800 ms）");
    expect(failure.hint).toContain("提高超时时间");
    expect(failure.detail).not.toContain("127.0.0.1");
    expect(failure.detail).not.toContain("secret");
  });

  it("maps browser URL errors to an actionable message", () => {
    const failure = describeRequestFailure(new Error("Failed to construct 'URL': Invalid URL"), 30000);
    expect(failure.kind).toBe("invalid-url");
    expect(failure.title).toBe("请求地址无效");
  });

  it("maps unsupported schemes and network failures", () => {
    expect(describeRequestFailure(new Error("只允许 http:// 或 https:// 请求"), 30000).kind).toBe(
      "unsupported-scheme",
    );
    expect(
      describeRequestFailure(new Error("请求失败：error sending request: connection refused"), 30000)
        .kind,
    ).toBe("network");
  });
});
