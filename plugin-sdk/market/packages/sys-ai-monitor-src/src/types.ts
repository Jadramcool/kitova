export type ViewTab = "monitor" | "services" | "mobile";

export type ProviderState = "connected" | "disabled" | "unconfigured" | "error";

export type OpenCodePlan = "go" | "go-plus" | "go-teams";

export interface DeepSeekSettings {
  enabled: boolean;
  apiKey: string;
  minimumBalance: number | null;
  monthlyBudget: number | null;
}

export interface OpenCodeSettings {
  enabled: boolean;
  apiKey: string;
  plan: OpenCodePlan;
}

export interface AntigravitySettings {
  enabled: boolean;
  command: string;
}

export type ProcessLayoutMode = "split" | "merged";

export type OledProtectionMode = "standard" | "strict";

export interface WeatherSettings {
  enabled: boolean;
  city: string;
}

export interface MobileDisplaySettings {
  processLayout: ProcessLayoutMode;
  showWeather: boolean;
  showMedia: boolean;
  oledProtection: OledProtectionMode;
}

export interface LanSettings {
  autoStart: boolean;
  keepAliveOnClose: boolean;
  rememberToken: boolean;
  savedToken: string;
}

export interface AppSettings {
  version: 1;
  refreshIntervalSeconds: number;
  lanPort: number;
  deepseek: DeepSeekSettings;
  opencode: OpenCodeSettings;
  antigravity: AntigravitySettings;
  weather: WeatherSettings;
  mobile: MobileDisplaySettings;
  lan: LanSettings;
}

export interface CpuSnapshot {
  brand: string;
  vendor: string;
  usagePercent: number;
  frequencyMhz: number;
  physicalCores: number;
  logicalCores: number;
  temperatureC: number | null;
  powerWatts: number | null;
  perCorePercent: number[];
}

export interface GpuSnapshot {
  name: string;
  vendor: string;
  usagePercent: number | null;
  temperatureC: number | null;
  powerWatts: number | null;
  totalMemoryBytes: number | null;
  usedMemoryBytes: number | null;
  memoryUsagePercent: number | null;
}

export interface MemorySnapshot {
  totalBytes: number;
  usedBytes: number;
  availableBytes: number;
  usagePercent: number;
  swapTotalBytes: number;
  swapUsedBytes: number;
}

export interface NetworkSnapshot {
  receivedBytesPerSecond: number;
  transmittedBytesPerSecond: number;
  totalReceivedBytes: number;
  totalTransmittedBytes: number;
}

export interface DiskSnapshot {
  name: string;
  mountPoint: string;
  fileSystem: string;
  totalBytes: number;
  availableBytes: number;
  usedBytes: number;
  usagePercent: number;
}

export interface HostSnapshot {
  hostName: string;
  osName: string;
  osVersion: string;
  architecture: string;
  uptimeSeconds: number;
}

export interface ProcessSummary {
  name: string;
  displayName: string;
  cpuPercent: number;
  memoryBytes: number;
  memoryPercent: number;
  processCount: number;
}

export interface ProcessesSnapshot {
  totalProcesses: number;
  topCpu: ProcessSummary[];
  topMemory: ProcessSummary[];
}

export interface HardwareSnapshot {
  sampledAtMs: number;
  sampleDurationMs: number;
  host: HostSnapshot;
  cpu: CpuSnapshot;
  memory: MemorySnapshot;
  gpus: GpuSnapshot[];
  network: NetworkSnapshot;
  disks: DiskSnapshot[];
  processes: ProcessesSnapshot;
}

export interface WeatherSnapshot {
  state: string;
  city: string;
  temperatureC: number | null;
  feelsLikeC: number | null;
  tempMinC: number | null;
  tempMaxC: number | null;
  humidityPercent: number | null;
  windSpeedKmh: number | null;
  precipitationProbability: number | null;
  condition: string;
  icon: string;
  isDay: boolean;
  message: string | null;
  updatedAtMs: number | null;
}

export interface MediaSnapshot {
  available: boolean;
  status: string;
  title: string;
  artist: string;
  album: string;
  sourceApp: string;
  positionSeconds: number | null;
  durationSeconds: number | null;
  updatedAtMs: number | null;
}

export interface CompanionSnapshot {
  weather: WeatherSnapshot;
  media: MediaSnapshot;
}

export interface ProviderSnapshotBase {
  state: ProviderState;
  configured: boolean;
  message: string | null;
  updatedAtMs: number | null;
}

export interface DeepSeekSnapshot extends ProviderSnapshotBase {
  available: boolean;
  currency: string;
  totalBalance: number | null;
  grantedBalance: number | null;
  toppedUpBalance: number | null;
  minimumBalance: number | null;
  monthlyBudget: number | null;
  balanceRatio: number | null;
}

export interface UsageMeter {
  key: string;
  label: string;
  usedPercent: number;
  remainingPercent: number;
  status: string;
  resetsAt: string | null;
}

export interface OpenCodeSnapshot extends ProviderSnapshotBase {
  plan: OpenCodePlan;
  planLabel: string;
  planPriceUsd: number;
  meters: UsageMeter[];
}

export interface AntigravitySnapshot extends ProviderSnapshotBase {
  command: string | null;
  meters: UsageMeter[];
  rawSummary: string | null;
}

export interface AiSnapshot {
  refreshedAtMs: number | null;
  refreshDurationMs: number | null;
  deepseek: DeepSeekSnapshot;
  opencode: OpenCodeSnapshot;
  antigravity: AntigravitySnapshot;
}

export interface LanSnapshot {
  running: boolean;
  port: number;
  token: string;
  url: string | null;
  localIps: string[];
  qrDataUrl: string | null;
  startedAtMs: number | null;
  requestCount: number;
  lastAccessAtMs: number | null;
  error: string | null;
}

export interface ConfigureResponse {
  ok: boolean;
  warnings: string[];
  antigravityCommand: string | null;
}

export interface AntigravityDetectResponse {
  found: boolean;
  command: string | null;
  version: string | null;
  message: string;
}
