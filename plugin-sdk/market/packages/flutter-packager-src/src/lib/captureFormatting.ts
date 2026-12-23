import type { CaptureFlowSummary, CaptureHeaderPair } from "../types";

export interface MultipartPartSummary {
  name: string;
  filename: string;
  contentType: string;
  size: number;
  text: string;
}

export interface DecodedBytes {
  bytes: Uint8Array;
  text: string;
  binary: boolean;
}

export function base64ToBytes(base64: string): Uint8Array {
  if (!base64) return new Uint8Array(0);
  const raw = atob(base64);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i += 1) {
    out[i] = raw.charCodeAt(i);
  }
  return out;
}

export function decodeCaptureBytes(base64: string, contentType = ""): DecodedBytes {
  const bytes = base64ToBytes(base64);
  if (!bytes.length) return { bytes, text: "", binary: false };
  const ct = contentType.toLocaleLowerCase();
  if (
    ct.startsWith("image/") ||
    ct.startsWith("audio/") ||
    ct.startsWith("video/") ||
    ct.startsWith("font/")
  ) {
    return { bytes, text: "", binary: true };
  }
  const sampleLen = Math.min(bytes.length, 2048);
  let control = 0;
  for (let i = 0; i < sampleLen; i += 1) {
    const b = bytes[i];
    if (b === 0 || (b < 9 && b !== 0) || (b > 13 && b < 32 && b !== 27)) {
      control += 1;
    }
  }
  if (sampleLen > 0 && control / sampleLen > 0.08) {
    return { bytes, text: "", binary: true };
  }
  return {
    bytes,
    text: new TextDecoder("utf-8", { fatal: false }).decode(bytes),
    binary: false,
  };
}

export function formatHexdump(bytes: Uint8Array, limit = 4096): string {
  if (!bytes.length) return "（空）";
  const max = Math.min(bytes.length, limit);
  const lines: string[] = [];
  for (let offset = 0; offset < max; offset += 16) {
    const end = Math.min(offset + 16, max);
    const hexParts: string[] = [];
    let ascii = "";
    for (let i = offset; i < end; i += 1) {
      const b = bytes[i];
      hexParts.push(b.toString(16).padStart(2, "0"));
      ascii += b >= 32 && b < 127 ? String.fromCharCode(b) : ".";
    }
    const addr = offset.toString(16).padStart(8, "0");
    lines.push(`${addr}  ${hexParts.join(" ").padEnd(47, " ")}  ${ascii}`);
  }
  if (bytes.length > limit) {
    lines.push(`... 共 ${bytes.length} 字节，仅展示前 ${limit} 字节`);
  }
  return lines.join("\n");
}

export function detectImageMime(contentType: string, bytes: Uint8Array): string | null {
  const ct = contentType.split(";")[0]?.trim().toLocaleLowerCase() ?? "";
  if (
    bytes.length >= 8 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47
  ) {
    return "image/png";
  }
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) {
    return "image/jpeg";
  }
  if (bytes.length >= 6 && bytes[0] === 0x47 && bytes[1] === 0x49 && bytes[2] === 0x46) {
    return "image/gif";
  }
  if (
    bytes.length >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  ) {
    return "image/webp";
  }
  if (ct.startsWith("image/")) return ct;
  return null;
}

export function parseMultipartBody(
  contentType: string,
  bytes: Uint8Array,
): MultipartPartSummary[] {
  const match = /boundary\s*=\s*"?([^";\s]+)"?/i.exec(contentType);
  if (!match || !bytes.length) return [];
  const raw = new TextDecoder("latin1").decode(bytes);
  const boundary = `--${match[1]}`;
  const chunks = raw.split(boundary);
  const parts: MultipartPartSummary[] = [];
  for (let i = 1; i < chunks.length; i += 1) {
    let chunk = chunks[i];
    if (!chunk || chunk.startsWith("--")) continue;
    chunk = chunk.replace(/^\r?\n/, "");
    const sepIndex = chunk.indexOf("\r\n\r\n");
    const sepLen = sepIndex >= 0 ? 4 : 2;
    const splitAt = sepIndex >= 0 ? sepIndex : chunk.indexOf("\n\n");
    if (splitAt < 0) continue;
    const head = chunk.slice(0, splitAt);
    let data = chunk.slice(splitAt + sepLen);
    if (data.endsWith("\r\n")) data = data.slice(0, -2);
    else if (data.endsWith("\n")) data = data.slice(0, -1);

    let disposition = "";
    let partType = "";
    for (const line of head.split(/\r?\n/)) {
      if (/^content-disposition:/i.test(line)) disposition = line;
      else if (/^content-type:/i.test(line)) partType = line.split(":").slice(1).join(":").trim();
    }
    const name = /name="([^"]*)"/i.exec(disposition)?.[1] ?? "";
    const filename = /filename="([^"]*)"/i.exec(disposition)?.[1] ?? "";
    const isText =
      !filename && (!partType || /text|json|xml|form/i.test(partType));
    parts.push({
      name,
      filename,
      contentType: partType,
      size: data.length,
      text: isText ? data.slice(0, 4096) : "",
    });
  }
  return parts;
}

export function buildCaptureCurl(
  flow: CaptureFlowSummary,
  headers: CaptureHeaderPair[],
  requestText: string,
  isBinary: boolean,
): string {
  const escape = (v: string) => v.replaceAll("'", "'\\''");
  const lines = [`curl -X ${flow.method} '${escape(flow.url)}'`];
  for (const header of headers) {
    const lower = header.name.toLocaleLowerCase();
    if (["content-length", "host", "connection", "accept-encoding"].includes(lower)) continue;
    lines.push(`  -H '${escape(header.name)}: ${escape(header.value)}'`);
  }
  if (requestText && !isBinary) {
    lines.push(`  --data-raw '${escape(requestText)}'`);
  } else if (isBinary && flow.reqLen > 0) {
    lines.push("  --data-binary '@body.bin'");
  }
  return lines.join(" \\\n");
}

export function formatRawRequestBlock(
  flow: CaptureFlowSummary,
  headers: CaptureHeaderPair[],
): string {
  const lines = [`${flow.method} ${flow.path} ${flow.httpVersion}`];
  for (const h of headers) lines.push(`${h.name}: ${h.value}`);
  return lines.join("\n");
}

export function formatRawResponseBlock(
  flow: CaptureFlowSummary,
  headers: CaptureHeaderPair[],
): string {
  const lines = [`${flow.httpVersion} ${flow.status || "—"} ${flow.reason || ""}`.trim()];
  for (const h of headers) lines.push(`${h.name}: ${h.value}`);
  return lines.join("\n");
}

export function headerLookup(headers: CaptureHeaderPair[], name: string): string {
  const low = name.toLocaleLowerCase();
  return headers.find((h) => h.name.toLocaleLowerCase() === low)?.value ?? "";
}

const STATIC_EXT_RE =
  /\.(?:png|jpe?g|gif|webp|avif|svg|ico|bmp|css|m?js|map|woff2?|ttf|otf|eot|mp3|mp4|webm|ogg|wav|pdf)(?:$|\?|#)/i;

export function isStaticResourceFlow(flow: CaptureFlowSummary): boolean {
  const ct = (flow.respContentType || "").toLocaleLowerCase();
  if (
    ct.startsWith("image/") ||
    ct.startsWith("font/") ||
    ct.startsWith("audio/") ||
    ct.startsWith("video/") ||
    ct.includes("text/css") ||
    ct.includes("javascript")
  ) {
    return true;
  }
  return STATIC_EXT_RE.test(flow.path || flow.url || "");
}

export function flowTypeBadge(flow: CaptureFlowSummary): { label: string; kind: string } {
  const ct = (flow.respContentType || "").toLocaleLowerCase();
  if (ct.includes("json")) return { label: "JSON", kind: "json" };
  if (ct.startsWith("image/")) return { label: "IMG", kind: "img" };
  if (ct.includes("html")) return { label: "HTML", kind: "html" };
  if (ct.includes("xml")) return { label: "XML", kind: "xml" };
  if (ct.includes("javascript")) return { label: "JS", kind: "static" };
  if (ct.includes("css")) return { label: "CSS", kind: "static" };
  if (ct.startsWith("font/")) return { label: "FONT", kind: "static" };
  if (ct.startsWith("audio/") || ct.startsWith("video/")) return { label: "MEDIA", kind: "static" };
  if (ct.includes("x-www-form-urlencoded") || ct.includes("multipart")) {
    return { label: "FORM", kind: "form" };
  }
  if (ct.startsWith("text/")) return { label: "TXT", kind: "txt" };
  if (ct.includes("octet-stream") || ct.includes("protobuf") || ct.includes("grpc")) {
    return { label: "BIN", kind: "bin" };
  }
  return { label: "", kind: "" };
}

export interface TextHighlightSegment {
  text: string;
  match: boolean;
}

export function splitTextHighlights(
  text: string,
  query: string,
  maxMatches = 200,
): { segments: TextHighlightSegment[]; count: number } {
  const needle = query.trim();
  if (!needle || !text) {
    return { segments: [{ text, match: false }], count: 0 };
  }
  const lowText = text.toLocaleLowerCase();
  const lowNeedle = needle.toLocaleLowerCase();
  const segments: TextHighlightSegment[] = [];
  let cursor = 0;
  let count = 0;
  while (cursor < text.length && count < maxMatches) {
    const idx = lowText.indexOf(lowNeedle, cursor);
    if (idx < 0) break;
    if (idx > cursor) segments.push({ text: text.slice(cursor, idx), match: false });
    segments.push({ text: text.slice(idx, idx + needle.length), match: true });
    cursor = idx + needle.length;
    count += 1;
  }
  if (cursor < text.length) {
    segments.push({ text: text.slice(cursor), match: false });
  }
  return { segments, count };
}

export const DEBUG_NSC_XML_TEMPLATE = `<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
    <base-config>
        <trust-anchors>
            <certificates src="system" />
            <certificates src="user" />
        </trust-anchors>
    </base-config>
</network-security-config>`;

export const DEBUG_DART_PROXY_TEMPLATE = `import 'dart:io';
import 'package:flutter/foundation.dart';

class _KitovaDebugHttpOverrides extends HttpOverrides {
  _KitovaDebugHttpOverrides(this.proxy);
  final String proxy;

  @override
  HttpClient createHttpClient(SecurityContext? context) {
    final client = super.createHttpClient(context);
    client.findProxy = (_) => 'PROXY $proxy';
    client.badCertificateCallback = (_, __, ___) => true;
    return client;
  }
}

void setupKitovaDebugProxy() {
  const proxy = String.fromEnvironment('KITOVA_HTTP_PROXY');
  if (kDebugMode && proxy.isNotEmpty) {
    HttpOverrides.global = _KitovaDebugHttpOverrides(proxy);
  }
}`;
