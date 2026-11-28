import type {
  ApiRequest,
  Environment,
  HttpMethod,
  KeyValueRow,
  WorkbenchStore,
} from "../types";
import { normalizeHistoryResponse } from "./history";

export function createId(prefix = "id"): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return `${prefix}-${crypto.randomUUID()}`;
  }
  return `${prefix}-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

export function newRow(key = "", value = "", enabled = true): KeyValueRow {
  return { id: createId("row"), key, value, enabled };
}

export function newRequest(name = "未命名请求"): ApiRequest {
  return {
    id: createId("req"),
    name,
    method: "GET",
    url: "",
    params: [newRow()],
    headers: [newRow()],
    body: { mode: "none", content: "", form: [newRow()] },
    timeoutMs: 30000,
    followRedirects: true,
  };
}

export function newEnvironment(name = "本地环境"): Environment {
  return {
    id: createId("env"),
    name,
    variables: [newRow("baseUrl", "http://127.0.0.1:8080"), newRow("token", "")],
  };
}

export function cloneRequest(request: ApiRequest): ApiRequest {
  return {
    ...request,
    params: request.params.map((row) => ({ ...row })),
    headers: request.headers.map((row) => ({ ...row })),
    body: {
      ...request.body,
      form: request.body.form.map((row) => ({ ...row })),
    },
  };
}

export function cloneHistoryEntry(entry: WorkbenchStore["history"][number]): WorkbenchStore["history"][number] {
  return {
    ...entry,
    request: cloneRequest(entry.request),
    response: entry.response ? normalizeHistoryResponse(entry.response) : undefined,
  };
}

export function normalizeRequestQuery(request: ApiRequest): ApiRequest {
  if (request.params.some((row) => row.enabled && row.key.trim())) return request;
  try {
    const url = new URL(request.url);
    const params: KeyValueRow[] = [];
    url.searchParams.forEach((value, key) => {
      params.push(newRow(key, value));
    });
    if (!params.length) return request;
    url.search = "";
    request.url = url.toString();
    request.params = params;
  } catch {}
  return request;
}

export function defaultStore(): WorkbenchStore {
  const environment = newEnvironment();
  return {
    version: 1,
    current: newRequest(),
    savedRequests: [],
    history: [],
    environments: [environment],
    activeEnvironmentId: environment.id,
  };
}

export function normalizeStore(value: unknown): WorkbenchStore {
  if (!value || typeof value !== "object") return defaultStore();
  const source = value as Partial<WorkbenchStore>;
  const environments =
    Array.isArray(source.environments) && source.environments.length
      ? source.environments.map((environment) => ({
          ...environment,
          variables: Array.isArray(environment.variables) ? environment.variables : [],
        }))
      : [newEnvironment()];
  const current = normalizeRequestQuery(
    source.current && typeof source.current === "object"
      ? cloneRequest(source.current as ApiRequest)
      : newRequest(),
  );
  if (!Array.isArray(current.params) || !current.params.length) current.params = [newRow()];
  if (!Array.isArray(current.headers) || !current.headers.length) current.headers = [newRow()];
  if (!current.body || !Array.isArray(current.body.form) || !current.body.form.length) {
    current.body = { mode: "none", content: "", form: [newRow()] };
  }
  const active = environments.some((environment) => environment.id === source.activeEnvironmentId)
    ? source.activeEnvironmentId!
    : environments[0].id;
  return {
    version: 1,
    current,
    savedRequests: Array.isArray(source.savedRequests)
      ? source.savedRequests.map((request) => normalizeRequestQuery(cloneRequest(request)))
      : [],
    history: Array.isArray(source.history)
      ? source.history.slice(0, 50).map((entry) => {
          const response = normalizeHistoryResponse(entry.response);
          return {
            ...entry,
            request: normalizeRequestQuery(cloneRequest(entry.request)),
            response,
          };
        })
      : [],
    environments,
    activeEnvironmentId: active,
  };
}

export function requestName(request: ApiRequest): string {
  if (request.name.trim()) return request.name.trim();
  try {
    const url = new URL(request.url);
    return `${request.method} ${url.pathname === "/" ? url.host : url.pathname}`;
  } catch {
    return `${request.method} 请求`;
  }
}

export function methodAllowsBody(method: HttpMethod): boolean {
  return !["GET", "HEAD"].includes(method);
}
