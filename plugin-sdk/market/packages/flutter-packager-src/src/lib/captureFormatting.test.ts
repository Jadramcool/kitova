import { describe, expect, it } from "vitest";
import {
  buildCaptureCurl,
  decodeCaptureBytes,
  detectImageMime,
  flowTypeBadge,
  formatHexdump,
  isStaticResourceFlow,
  parseMultipartBody,
  splitTextHighlights,
} from "./captureFormatting";
import type { CaptureFlowSummary } from "../types";

const sampleFlow: CaptureFlowSummary = {
  id: 1,
  tsMs: 1_700_000_000_000,
  source: "proxy",
  client: "127.0.0.1:50000",
  serverIp: "",
  scheme: "https",
  method: "POST",
  host: "api.example.com",
  port: 443,
  path: "/v1/login",
  url: "https://api.example.com/v1/login",
  httpVersion: "HTTP/1.1",
  reqLen: 15,
  reqContentType: "application/json",
  status: 200,
  reason: "OK",
  respLen: 11,
  respContentType: "application/json",
  durationMs: 42,
  error: "",
  pending: false,
  searchPreview: "",
};

describe("captureFormatting", () => {
  it("decodes utf-8 text and detects binary image bodies", () => {
    const text = decodeCaptureBytes(btoa('{"ok":true}'), "application/json");
    expect(text.binary).toBe(false);
    expect(text.text).toBe('{"ok":true}');

    const pngHeader = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    expect(detectImageMime("application/octet-stream", pngHeader)).toBe("image/png");
  });

  it("formats hexdump with offset and ascii preview", () => {
    const dump = formatHexdump(new TextEncoder().encode("Hello Kitova!"));
    expect(dump).toContain("00000000");
    expect(dump).toContain("Hello Kitova!");
  });

  it("parses multipart form-data fields and file metadata", () => {
    const raw = [
      "--abc123",
      'Content-Disposition: form-data; name="user"',
      "",
      "alice",
      "--abc123",
      'Content-Disposition: form-data; name="avatar"; filename="a.png"',
      "Content-Type: image/png",
      "",
      "PNGDATA",
      "--abc123--",
    ].join("\r\n");
    const parts = parseMultipartBody(
      'multipart/form-data; boundary="abc123"',
      new TextEncoder().encode(raw),
    );
    expect(parts).toHaveLength(2);
    expect(parts[0].name).toBe("user");
    expect(parts[0].text).toBe("alice");
    expect(parts[1].filename).toBe("a.png");
    expect(parts[1].contentType).toBe("image/png");
  });

  it("builds curl command skipping hop-by-hop headers", () => {
    const curl = buildCaptureCurl(
      sampleFlow,
      [
        { name: "Host", value: "api.example.com" },
        { name: "Content-Length", value: "15" },
        { name: "Authorization", value: "Bearer xyz" },
      ],
      '{"user":"demo"}',
      false,
    );
    expect(curl).toContain("curl -X POST 'https://api.example.com/v1/login'");
    expect(curl).toContain("Authorization: Bearer xyz");
    expect(curl).not.toContain("Content-Length");
    expect(curl).toContain("--data-raw '{\"user\":\"demo\"}'");
  });

  it("classifies static resources and returns compact type badges", () => {
    const imgFlow: CaptureFlowSummary = {
      ...sampleFlow,
      path: "/assets/logo.webp",
      respContentType: "image/webp",
    };
    expect(isStaticResourceFlow(imgFlow)).toBe(true);
    expect(flowTypeBadge(imgFlow)).toEqual({ label: "IMG", kind: "img" });
    expect(isStaticResourceFlow(sampleFlow)).toBe(false);
    expect(flowTypeBadge(sampleFlow)).toEqual({ label: "JSON", kind: "json" });
  });

  it("splits text highlights safely without regex escaping issues", () => {
    const res = splitTextHighlights('{"price": "9.99", "note": "a.b"}', "9.9");
    expect(res.count).toBe(1);
    expect(res.segments.filter((s) => s.match).map((s) => s.text)).toEqual(["9.9"]);
    expect(res.segments.map((s) => s.text).join("")).toBe('{"price": "9.99", "note": "a.b"}');
  });
});
