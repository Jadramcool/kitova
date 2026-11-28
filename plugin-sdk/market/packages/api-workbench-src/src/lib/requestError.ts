export type RequestFailureKind = "timeout" | "invalid-url" | "unsupported-scheme" | "network" | "unknown";

export interface RequestFailure {
  kind: RequestFailureKind;
  title: string;
  hint: string;
  detail: string;
}

function rawMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  if (error && typeof error === "object") {
    const source = error as {
      message?: unknown;
      error?: { message?: unknown };
    };
    if (typeof source.message === "string") return source.message;
    if (typeof source.error?.message === "string") return source.error.message;
  }
  return String(error ?? "");
}

function unwrapRpcMessage(message: string): string {
  const trimmed = message.trim();
  const start = trimmed.indexOf("{");
  const end = trimmed.lastIndexOf("}");
  if (start < 0 || end <= start) return trimmed;
  try {
    const parsed = JSON.parse(trimmed.slice(start, end + 1)) as {
      message?: unknown;
      error?: { message?: unknown };
    };
    if (typeof parsed.error?.message === "string") return parsed.error.message;
    if (typeof parsed.message === "string") return parsed.message;
  } catch {}
  return trimmed;
}

function safeDetail(message: string): string {
  return message
    .replace(/https?:\/\/[^\s)]+/gi, "<请求地址>")
    .replace(/^请求失败[:：]\s*/i, "")
    .trim();
}

export function describeRequestFailure(error: unknown, timeoutMs: number): RequestFailure {
  const message = unwrapRpcMessage(rawMessage(error));
  const detail = safeDetail(message);

  if (/请求 URL 格式无效/.test(message)) {
    return {
      kind: "invalid-url",
      title: "请求地址无效",
      hint: "请输入完整地址，例如 https://example.com/api。",
      detail,
    };
  }
  if (/环境变量未解析/.test(message)) {
    return {
      kind: "invalid-url",
      title: message,
      hint: "请检查地址中的 {{变量名}} 是否已在当前环境定义。",
      detail,
    };
  }
  if (/只允许\s*http:\/\/\s*或\s*https:\/\//i.test(message)) {
    return {
      kind: "unsupported-scheme",
      title: "不支持该地址协议",
      hint: "API 工作台目前只允许 http:// 和 https:// 请求。",
      detail,
    };
  }
  if (/\b(timed?\s*out|timeout|deadline exceeded|operation timed? out)\b/i.test(message)) {
    return {
      kind: "timeout",
      title: `请求超时（${timeoutMs} ms）`,
      hint: "服务器没有在限定时间内响应，可提高超时时间或确认接口是否可访问。",
      detail,
    };
  }
  if (/failed to construct ['"]?url|invalid url|relative url without a base|empty host|url 无效/i.test(message)) {
    return {
      kind: "invalid-url",
      title: "请求地址无效",
      hint: "请输入完整地址，例如 https://example.com/api。",
      detail,
    };
  }
  if (
    /error sending request|connection refused|failed to lookup|dns|network|tcp connect|connect error|unreachable|证书|certificate/i.test(
      message,
    )
  ) {
    return {
      kind: "network",
      title: "无法连接服务器",
      hint: "请检查域名、端口、网络、代理或 HTTPS 证书后重试。",
      detail,
    };
  }

  return {
    kind: "unknown",
    title: "请求发送失败",
    hint: "请检查请求配置后重试。",
    detail: detail || "未知错误",
  };
}
