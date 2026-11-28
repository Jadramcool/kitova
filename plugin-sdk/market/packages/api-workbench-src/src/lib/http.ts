import type { ApiRequest, Environment, KeyValueRow } from "../types";

export function enabledRows(rows: KeyValueRow[]): KeyValueRow[] {
  return rows.filter((row) => row.enabled && row.key.trim());
}

export function environmentMap(environment: Environment | undefined): Map<string, string> {
  const map = new Map<string, string>();
  if (!environment) return map;
  for (const row of enabledRows(environment.variables)) {
    map.set(row.key.trim(), row.value);
  }
  return map;
}

export function resolveVariables(value: string, variables: Map<string, string>): string {
  return value.replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (match, key: string) => {
    return variables.get(key.trim()) ?? match;
  });
}

export function buildRequestUrl(
  request: ApiRequest,
  variables: Map<string, string>,
): string {
  const resolved = resolveVariables(request.url.trim(), variables);
  if (!resolved) throw new Error("请输入请求 URL");
  const unresolved = [...resolved.matchAll(/\{\{\s*([^{}]+?)\s*\}\}/g)].map((match) => match[1].trim());
  if (unresolved.length) {
    throw new Error(`环境变量未解析：${[...new Set(unresolved)].join("、")}`);
  }
  let url: URL;
  try {
    url = new URL(resolved);
  } catch {
    throw new Error("请求 URL 格式无效，请输入完整地址，例如 https://example.com/api");
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new Error("只允许 http:// 或 https:// 请求");
  }
  for (const row of enabledRows(request.params)) {
    url.searchParams.append(row.key.trim(), resolveVariables(row.value, variables));
  }
  return url.toString();
}

export function resolveRequest(
  request: ApiRequest,
  variables: Map<string, string>,
): ApiRequest {
  return {
    ...request,
    url: resolveVariables(request.url, variables),
    params: request.params.map((row) => ({
      ...row,
      key: resolveVariables(row.key, variables),
      value: resolveVariables(row.value, variables),
    })),
    headers: request.headers.map((row) => ({
      ...row,
      key: resolveVariables(row.key, variables),
      value: resolveVariables(row.value, variables),
    })),
    body: {
      ...request.body,
      content: resolveVariables(request.body.content, variables),
      form: request.body.form.map((row) => ({
        ...row,
        key: resolveVariables(row.key, variables),
        value: resolveVariables(row.value, variables),
      })),
    },
  };
}

export function prettyJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** index;
  return `${value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(ms < 10000 ? 2 : 1)} s`;
}

export function statusTone(status: number): "ok" | "warn" | "err" {
  if (status >= 200 && status < 300) return "ok";
  if (status >= 300 && status < 400) return "warn";
  return "err";
}
