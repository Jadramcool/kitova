export type NetworkTab = "control" | "adapters" | "diagnostics" | "speed";

export interface AdapterInfo {
  id: number;
  name: string;
  description: string;
  status: string;
  mediaType: string;
  isDefault: boolean;
  linkSpeedMbps: number | null;
  ipv4: string[];
  ipv6: string[];
  gateways: string[];
  dns: string[];
  receivedBytes: number;
  sentBytes: number;
}

export interface NetworkSnapshot {
  adapters: AdapterInfo[];
  defaultAdapterId: number | null;
  internetBlocked: boolean;
  throttleEnabled: boolean;
  throttleMbps: number | null;
  firewallAvailable: boolean;
  qosAvailable: boolean;
  controlStateKnown: boolean;
  sampledAtMs: number;
}

export interface ControlStateResponse {
  checkedAtMs: number;
  internetBlocked: boolean;
  throttleEnabled: boolean;
  throttleMbps: number | null;
  firewallAvailable: boolean;
  qosAvailable: boolean;
  controlStateKnown: boolean;
}

export interface ConnectivityTarget {
  kind: "gateway" | "internet" | "dns";
  name: string;
  host: string;
  ok: boolean;
  latencyMs: number | null;
}

export interface ConnectivityReport {
  checkedAtMs: number;
  internetOk: boolean;
  dnsOk: boolean;
  gatewayOk: boolean;
  latencyMs: number | null;
  targets: ConnectivityTarget[];
  error?: string;
}

export interface NetworkActionResponse {
  ok: boolean;
  message?: string;
}

export interface SettingsLogEntry {
  at: number;
  label: string;
  detail?: string;
  tone: "ok" | "warn" | "err" | "muted";
}

export interface NetworkSettings {
  throttleMbps: number;
  selectedAdapterId: number | null;
  logs: SettingsLogEntry[];
}

export type DnsMode = "automatic" | "static";
export type SpeedTestMode = "download" | "upload";
export type SpeedTestDurationSeconds = 10 | 20 | 30;
export type SpeedTestThreads = 1 | 4 | 8;
export type SpeedTestProvider = "tuna" | "cloudflare" | "custom";

export type SpeedTestStatus =
  | "idle"
  | "connecting"
  | "downloading"
  | "uploading"
  | "cancelling"
  | "completed"
  | "cancelled"
  | "failed";

export type SpeedTestStopReason = "completed" | "sizeLimit" | "timeLimit" | "cancelled";

export interface SpeedTestSnapshot {
  mode: SpeedTestMode | null;
  status: SpeedTestStatus;
  provider: SpeedTestProvider | null;
  requestedUrl: string | null;
  finalUrl: string | null;
  statusCode: number | null;
  ttfbMs: number | null;
  elapsedMs: number;
  transferredBytes: number;
  contentLengthBytes: number | null;
  transferMbps: number;
  durationSeconds: number;
  threads: SpeedTestThreads;
  instantMbps: number;
  averageMbps: number;
  stableMbps: number;
  stableWindowSeconds: number;
  failedThreads: number;
  stopReason: SpeedTestStopReason | null;
  error: string | null;
  startedAtMs: number | null;
  finishedAtMs: number | null;
  byteLimitBytes: number;
  timeLimitMs: number;
  timeProgressPercent: number;
  flowProgressPercent: number;
}
