import type { ApiResponse, ResponseHeader } from "../types";

export const HISTORY_RESPONSE_BODY_LIMIT = 512 * 1024;

function finiteNumber(value: unknown, fallback = 0): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function normalizeHeaders(value: unknown): ResponseHeader[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    if (!item || typeof item !== "object") return [];
    const header = item as Partial<ResponseHeader>;
    if (typeof header.name !== "string") return [];
    return [{ name: header.name, value: typeof header.value === "string" ? header.value : "" }];
  });
}

function truncateResponseBody(response: ApiResponse): ApiResponse {
  let bodyTruncated = false;
  if (response.bodyText && response.bodyText.length > HISTORY_RESPONSE_BODY_LIMIT) {
    response.bodyText = response.bodyText.slice(0, HISTORY_RESPONSE_BODY_LIMIT);
    bodyTruncated = true;
  }
  if (response.bodyBase64 && response.bodyBase64.length > HISTORY_RESPONSE_BODY_LIMIT) {
    response.bodyBase64 = response.bodyBase64.slice(0, HISTORY_RESPONSE_BODY_LIMIT);
    bodyTruncated = true;
  }
  if (bodyTruncated) response.truncated = true;
  return response;
}

export function cloneResponse(response: ApiResponse): ApiResponse {
  return {
    ...response,
    headers: response.headers.map((header) => ({ ...header })),
  };
}

export function snapshotResponse(response: ApiResponse): ApiResponse {
  return truncateResponseBody(cloneResponse(response));
}

export function normalizeHistoryResponse(value: unknown): ApiResponse | undefined {
  if (!value || typeof value !== "object") return undefined;
  const source = value as Partial<ApiResponse>;
  if (typeof source.status !== "number") return undefined;
  return truncateResponseBody({
    status: source.status,
    statusText: typeof source.statusText === "string" ? source.statusText : "",
    headers: normalizeHeaders(source.headers),
    bodyText: typeof source.bodyText === "string" ? source.bodyText : null,
    bodyBase64: typeof source.bodyBase64 === "string" ? source.bodyBase64 : null,
    bodyEncoding: source.bodyEncoding === "base64" ? "base64" : "utf8",
    bodyBytes: finiteNumber(source.bodyBytes),
    contentLength:
      typeof source.contentLength === "number" && Number.isFinite(source.contentLength)
        ? source.contentLength
        : null,
    contentType: typeof source.contentType === "string" ? source.contentType : "",
    elapsedMs: finiteNumber(source.elapsedMs),
    finalUrl: typeof source.finalUrl === "string" ? source.finalUrl : "",
    truncated: source.truncated === true,
    maxResponseBytes: finiteNumber(source.maxResponseBytes),
  });
}
