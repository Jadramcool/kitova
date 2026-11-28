import type { ApiRequest, KeyValueRow } from "../types";
import { createId } from "./model";
import { buildRequestUrl, enabledRows, resolveRequest } from "./http";

function row(key = "", value = "", enabled = true): KeyValueRow {
  return { id: createId("row"), key, value, enabled };
}

export function tokenizeCurl(input: string): string[] {
  const normalized = input.replace(/\\\r?\n/g, " ");
  const tokens: string[] = [];
  let current = "";
  let quote: "'" | '"' | null = null;
  let escaped = false;
  for (const char of normalized) {
    if (escaped) {
      current += char;
      escaped = false;
      continue;
    }
    if (char === "\\" && quote !== "'") {
      escaped = true;
      continue;
    }
    if (quote) {
      if (char === quote) quote = null;
      else current += char;
      continue;
    }
    if (char === "'" || char === '"') {
      quote = char;
      continue;
    }
    if (/\s/.test(char)) {
      if (current) {
        tokens.push(current);
        current = "";
      }
      continue;
    }
    current += char;
  }
  if (escaped) current += "\\";
  if (quote) throw new Error("cURL 命令包含未闭合的引号");
  if (current) tokens.push(current);
  return tokens;
}

function basicAuth(value: string): string {
  return `Basic ${btoa(value)}`;
}

function parseHeader(value: string): KeyValueRow | null {
  const index = value.indexOf(":");
  if (index <= 0) return null;
  return row(value.slice(0, index).trim(), value.slice(index + 1).trim());
}

function splitQueryParams(url: string): { url: string; params: KeyValueRow[] } {
  try {
    const parsed = new URL(url);
    const params: KeyValueRow[] = [];
    parsed.searchParams.forEach((value, key) => {
      params.push(row(key, value));
    });
    parsed.search = "";
    return {
      url: parsed.toString(),
      params: params.length ? params : [row()],
    };
  } catch {
    return { url, params: [row()] };
  }
}

export function parseCurl(input: string): ApiRequest {
  const tokens = tokenizeCurl(input.trim());
  if (!tokens.length || !/^curl(\.exe)?$/i.test(tokens[0])) {
    throw new Error("内容不是 curl 命令");
  }
  let method = "";
  let url = "";
  let body = "";
  let bodyMode: ApiRequest["body"]["mode"] = "none";
  const headers: KeyValueRow[] = [];
  let index = 1;

  const takeValue = (token: string): string | null => {
    const equal = token.indexOf("=");
    if (token.startsWith("--") && equal > 0) return token.slice(equal + 1);
    return null;
  };

  while (index < tokens.length) {
    const token = tokens[index];
    if (token === "-X" || token === "--request") {
      method = tokens[index + 1] ?? "";
      index += 2;
    } else if (token.startsWith("-X") && token.length > 2) {
      method = token.slice(2);
      index += 1;
    } else if (token.startsWith("--request=")) {
      method = takeValue(token) ?? "";
      index += 1;
    } else if (token === "-H" || token === "--header") {
      const parsed = parseHeader(tokens[index + 1] ?? "");
      if (parsed) headers.push(parsed);
      index += 2;
    } else if (token.startsWith("--header=")) {
      const parsed = parseHeader(takeValue(token) ?? "");
      if (parsed) headers.push(parsed);
      index += 1;
    } else if (
      token === "-d" ||
      token === "--data" ||
      token === "--data-raw" ||
      token === "--data-binary"
    ) {
      body = tokens[index + 1] ?? "";
      bodyMode = "text";
      index += 2;
    } else if (
      token.startsWith("--data=") ||
      token.startsWith("--data-raw=") ||
      token.startsWith("--data-binary=")
    ) {
      body = takeValue(token) ?? "";
      bodyMode = "text";
      index += 1;
    } else if (token === "--json") {
      body = tokens[index + 1] ?? "";
      bodyMode = "json";
      index += 2;
    } else if (token.startsWith("--json=")) {
      body = takeValue(token) ?? "";
      bodyMode = "json";
      index += 1;
    } else if (token === "-u" || token === "--user") {
      headers.push(row("Authorization", basicAuth(tokens[index + 1] ?? "")));
      index += 2;
    } else if (token === "--url") {
      url = tokens[index + 1] ?? "";
      index += 2;
    } else if (token.startsWith("--url=")) {
      url = takeValue(token) ?? "";
      index += 1;
    } else if (
      ["-L", "--location", "--compressed", "-s", "--silent", "-i", "--include", "-k", "--insecure"].includes(
        token,
      )
    ) {
      index += 1;
    } else if (token.startsWith("-")) {
      index += token.includes("=") ? 1 : 2;
    } else {
      url = token;
      index += 1;
    }
  }

  if (!url) throw new Error("cURL 中缺少 URL");
  if (!method) method = body ? "POST" : "GET";
  const upper = method.toUpperCase();
  if (!["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"].includes(upper)) {
    throw new Error(`不支持的 HTTP 方法：${method}`);
  }
  const contentType = headers.find((header) => header.key.toLowerCase() === "content-type")?.value ?? "";
  let form: KeyValueRow[] = [row()];
  if (bodyMode === "json" || contentType.includes("application/json") || /^[\[{]/.test(body.trim())) {
    bodyMode = "json";
  } else if (contentType.includes("application/x-www-form-urlencoded")) {
    bodyMode = "urlencoded";
    form = [...new URLSearchParams(body).entries()].map(([key, value]) => row(key, value));
    if (!form.length) form = [row()];
  }
  const query = splitQueryParams(url);
  const request: ApiRequest = {
    id: createId("req"),
    name: "",
    method: upper as ApiRequest["method"],
    url: query.url,
    params: query.params,
    headers: headers.length ? headers : [row()],
    body: {
      mode: bodyMode,
      content: bodyMode === "urlencoded" ? "" : body,
      form,
    },
    timeoutMs: 30000,
    followRedirects: true,
  };
  try {
    const parsed = new URL(query.url);
    request.name = `${upper} ${parsed.pathname === "/" ? parsed.host : parsed.pathname}`;
  } catch {
    request.name = `${upper} 请求`;
  }
  return request;
}

function shellQuote(value: string): string {
  return `'${value.replaceAll("'", "'\\''")}'`;
}

export function toCurl(request: ApiRequest): string {
  const resolved = resolveRequest(request, new Map());
  const url = buildRequestUrl(resolved, new Map());
  const lines = [`curl -X ${resolved.method} ${shellQuote(url)}`];
  for (const header of enabledRows(resolved.headers)) {
    lines.push(`  -H ${shellQuote(`${header.key}: ${header.value}`)}`);
  }
  if (resolved.body.mode === "json" || resolved.body.mode === "text") {
    lines.push(`  --data-raw ${shellQuote(resolved.body.content)}`);
  } else if (resolved.body.mode === "urlencoded") {
    for (const item of enabledRows(resolved.body.form)) {
      lines.push(`  --data-urlencode ${shellQuote(`${item.key}=${item.value}`)}`);
    }
  }
  if (resolved.followRedirects) lines.push("  -L");
  lines.push(`  --max-time ${Math.max(1, Math.ceil(resolved.timeoutMs / 1000))}`);
  return lines.join(" \\\n");
}
