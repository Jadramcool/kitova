export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS";
export type BodyMode = "none" | "json" | "text" | "urlencoded";
export type RequestTab = "params" | "headers" | "body";
export type ResponseTab = "pretty" | "raw" | "headers";

export interface KeyValueRow {
  id: string;
  key: string;
  value: string;
  enabled: boolean;
}

export interface RequestBody {
  mode: BodyMode;
  content: string;
  form: KeyValueRow[];
}

export interface ApiRequest {
  id: string;
  name: string;
  method: HttpMethod;
  url: string;
  params: KeyValueRow[];
  headers: KeyValueRow[];
  body: RequestBody;
  timeoutMs: number;
  followRedirects: boolean;
}

export interface ResponseHeader {
  name: string;
  value: string;
}

export interface ApiResponse {
  status: number;
  statusText: string;
  headers: ResponseHeader[];
  bodyText: string | null;
  bodyBase64: string | null;
  bodyEncoding: "utf8" | "base64";
  bodyBytes: number;
  contentLength: number | null;
  contentType: string;
  elapsedMs: number;
  finalUrl: string;
  truncated: boolean;
  maxResponseBytes: number;
}

export interface HistoryEntry {
  id: string;
  request: ApiRequest;
  response?: ApiResponse;
  sentAt: number;
  status: number;
  elapsedMs: number;
}

export interface Environment {
  id: string;
  name: string;
  variables: KeyValueRow[];
}

export interface WorkbenchStore {
  version: 1;
  current: ApiRequest;
  savedRequests: ApiRequest[];
  history: HistoryEntry[];
  environments: Environment[];
  activeEnvironmentId: string;
}
