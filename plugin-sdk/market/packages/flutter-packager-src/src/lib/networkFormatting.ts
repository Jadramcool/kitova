export interface NetworkKeyValue {
  name: string;
  value: string;
}

export type NetworkBodyKind = "empty" | "json" | "form" | "text";

export interface ParsedNetworkBody {
  kind: NetworkBodyKind;
  text: string;
  value?: unknown;
  entries?: NetworkKeyValue[];
  error?: string;
}

export interface DecodedNetworkBody {
  text: string;
  binary: boolean;
}

const MAX_BODY_BYTES = 128 * 1024;
const BINARY_SAMPLE_BYTES = 2048;

export function decodeNetworkBody(body?: number[] | null): DecodedNetworkBody {
  if (!body?.length) return { text: "", binary: false };
  const bytes = Uint8Array.from(body.slice(0, MAX_BODY_BYTES));
  const sampleLength = Math.min(bytes.length, BINARY_SAMPLE_BYTES);
  let controlBytes = 0;
  for (let index = 0; index < sampleLength; index += 1) {
    const byte = bytes[index];
    if (byte === 0 || (byte < 9 && byte !== 0) || (byte > 13 && byte < 32)) {
      controlBytes += 1;
    }
  }
  if (sampleLength > 0 && controlBytes / sampleLength > 0.08) {
    return { text: "", binary: true };
  }
  return {
    text: new TextDecoder("utf-8", { fatal: false }).decode(bytes),
    binary: false,
  };
}

export function parseNetworkBody(text: string, contentType: string): ParsedNetworkBody {
  const trimmed = text.trim();
  if (!trimmed) return { kind: "empty", text };

  const normalizedType = contentType.toLocaleLowerCase();
  const looksLikeJson = normalizedType.includes("json") || /^[[{]/.test(trimmed);
  if (looksLikeJson) {
    try {
      return { kind: "json", text, value: JSON.parse(trimmed) };
    } catch (error) {
      return {
        kind: "text",
        text,
        error: error instanceof Error ? `JSON 解析失败：${error.message}` : "JSON 解析失败",
      };
    }
  }

  if (normalizedType.includes("application/x-www-form-urlencoded")) {
    return { kind: "form", text, entries: parseUrlEncodedEntries(trimmed) };
  }

  return { kind: "text", text };
}

export function parseQueryParameters(uri: string): NetworkKeyValue[] {
  const queryIndex = uri.indexOf("?");
  if (queryIndex < 0) return [];
  const fragmentIndex = uri.indexOf("#", queryIndex);
  const query = uri.slice(queryIndex + 1, fragmentIndex < 0 ? undefined : fragmentIndex);
  return parseUrlEncodedEntries(query);
}

export function collectJsonContainerPaths(value: unknown): string[] {
  const paths: string[] = [];
  const visit = (current: unknown, path: string) => {
    if (!isJsonContainer(current)) return;
    paths.push(path);
    if (Array.isArray(current)) {
      current.forEach((child, index) => visit(child, appendJsonPath(path, index)));
      return;
    }
    for (const [key, child] of Object.entries(current)) {
      visit(child, appendJsonPath(path, key));
    }
  };
  visit(value, "$");
  return paths;
}

export function appendJsonPath(parent: string, key: string | number): string {
  return `${parent}/${String(key).replaceAll("~", "~0").replaceAll("/", "~1")}`;
}

export function isJsonContainer(value: unknown): value is Record<string, unknown> | unknown[] {
  return value !== null && typeof value === "object";
}

export function isJsonPathWithin(parentPath: string, candidatePath: string): boolean {
  if (candidatePath === parentPath) return true;
  const prefix = parentPath === "$" ? "$/" : `${parentPath}/`;
  return candidatePath.startsWith(prefix);
}

export function jsonContainerSize(value: Record<string, unknown> | unknown[]): number {
  return Array.isArray(value) ? value.length : Object.keys(value).length;
}

export function jsonContainerSummary(value: Record<string, unknown> | unknown[]): string {
  const size = jsonContainerSize(value);
  if (Array.isArray(value)) return `${size} 项`;
  return `${size} 个字段`;
}

function parseUrlEncodedEntries(value: string): NetworkKeyValue[] {
  if (!value) return [];
  return [...new URLSearchParams(value).entries()].map(([name, entryValue]) => ({
    name,
    value: entryValue,
  }));
}
