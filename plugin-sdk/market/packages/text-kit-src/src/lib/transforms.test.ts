import { describe, expect, it } from "vitest";
import {
  convertCase,
  convertNaming,
  createUuid,
  dateToTimestamp,
  decodeBase64,
  decodeJwt,
  encodeBase64,
  escapeHtml,
  parseUrl,
  sha256,
  timestampToDate,
  unescapeHtml,
} from "./transforms";

describe("text transforms", () => {
  it("Base64 round-trips Unicode text", () => {
    const encoded = encodeBase64("你好, Kitova");
    expect(decodeBase64(encoded)).toBe("你好, Kitova");
  });

  it("decodes JWT header and payload without claiming verification", () => {
    const token =
      "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjMiLCJuYW1lIjoiS2l0b3ZhIn0.signature";
    const result = JSON.parse(decodeJwt(token));
    expect(result.header.alg).toBe("HS256");
    expect(result.payload.name).toBe("Kitova");
    expect(result.verified).toBe(false);
  });

  it("converts common naming styles", () => {
    expect(convertCase("HTTPServer response_code", "camel")).toBe("httpServerResponseCode");
    expect(convertCase("HTTPServer response_code", "snake")).toBe("http_server_response_code");
    expect(convertCase("HTTPServer response_code", "kebab")).toBe("http-server-response-code");
    expect(convertCase("HTTPServer response_code", "constant")).toBe("HTTP_SERVER_RESPONSE_CODE");
    expect(convertNaming("HTTPServer response_code")).toContain(
      "大驼峰 PascalCase\nHttpServerResponseCode",
    );
    expect(convertNaming("HTTPServer response_code")).toContain(
      "小驼峰 camelCase\nhttpServerResponseCode",
    );
  });

  it("parses URLs and query strings", () => {
    const result = JSON.parse(parseUrl("https://example.com/path?a=1&b=two#part"));
    expect(result.host).toBe("example.com");
    expect(result.query).toEqual({ a: "1", b: "two" });
  });

  it("handles timestamps and dates", () => {
    expect(timestampToDate("0")).toContain("1970-01-01T00:00:00.000Z");
    expect(dateToTimestamp("1970-01-01T00:00:00.000Z")).toContain("Unix 秒    0");
  });

  it("escapes and restores HTML entities", () => {
    const escaped = escapeHtml('<button title="x">A&B</button>');
    expect(unescapeHtml(escaped)).toBe('<button title="x">A&B</button>');
  });

  it("generates UUID v4 values", () => {
    expect(createUuid()).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
  });

  it("hashes text with SHA-256", async () => {
    expect(await sha256("abc")).toBe(
      "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    );
  });
});
