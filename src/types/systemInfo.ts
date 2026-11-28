/**
 * 系统信息窗口的数据形状。
 *
 * 与 `src-tauri/src/system_info.rs` 一一对应，字段走 serde camelCase。
 * 字节字段保持原始整数，显示单位统一在 `lib/systemInfo.ts` 里换算。
 */

export interface SystemCpuInfo {
  brand: string;
  vendor: string;
  physicalCores: number;
  logicalCores: number;
  currentFrequencyMhz: number;
  utilityPercent: number | null;
  busyPercent: number;
  powerWatts: number | null;
  temperatureC: number | null;
}

export interface SystemMemoryInfo {
  totalBytes: number;
  usedBytes: number;
  availableBytes: number;
  usagePercent: number;
  swapTotalBytes: number;
  swapUsedBytes: number;
}

export interface SystemMemoryProcess {
  pid: number;
  name: string;
  memoryBytes: number;
  memoryPercent: number;
}

export interface SystemDiskInfo {
  name: string;
  mountPoint: string;
  fileSystem: string;
  kind: string;
  totalBytes: number;
  usedBytes: number;
  availableBytes: number;
  usagePercent: number;
  removable: boolean;
}

export interface SystemGpuInfo {
  name: string;
  vendor: string;
  driverVersion: string | null;
  usagePercent: number | null;
  totalMemoryBytes: number | null;
  usedMemoryBytes: number | null;
  memoryUsagePercent: number | null;
  temperatureC: number | null;
  powerWatts: number | null;
}

export interface SystemBatteryInfo {
  present: boolean;
  chargePercent: number | null;
  acOnline: boolean | null;
  charging: boolean | null;
  discharging: boolean | null;
  powerWatts: number | null;
  estimatedSecs: number | null;
  healthPercent: number | null;
  designCapacityMwh: number | null;
  fullChargeCapacityMwh: number | null;
  remainingCapacityMwh: number | null;
  maxCapacityMwh: number | null;
}

export interface SystemDisplayInfo {
  name: string;
  deviceId: string;
  primary: boolean;
  width: number;
  height: number;
  refreshHz: number;
  scalePercent: number;
  positionX: number;
  positionY: number;
  bitsPerPixel: number;
  maxRefreshHz: number | null;
  orientation: "landscape" | "portrait" | "landscapeFlipped" | "portraitFlipped";
  outputTechnology: string | null;
  hdrEnabled: boolean;
  bitsPerColor: number | null;
  adapterVendor: string | null;
}

export interface SystemNetworkInfo {
  name: string;
  ipv4: string[];
  receiveBytesPerSec: number;
  transmitBytesPerSec: number;
  totalReceivedBytes: number;
  totalTransmittedBytes: number;
  linkSpeedBps: number | null;
}

export type NetworkSpeedProvider = "baidu" | "github" | "youtube" | "custom";

export interface NetworkSpeedTestResult {
  provider: NetworkSpeedProvider;
  requestedUrl: string;
  finalUrl: string;
  statusCode: number;
  ttfbMs: number;
  elapsedMs: number;
  downloadedBytes: number;
  contentLengthBytes: number | null;
  downloadMbps: number;
  stopReason: "completed" | "sizeLimit" | "timeLimit";
  startedAtMs: number;
  finishedAtMs: number;
}

export interface SystemInfoSnapshot {
  hostName: string;
  osName: string;
  osVersion: string;
  kernelVersion: string;
  architecture: string;
  uptimeSecs: number;
  bootTimeSecs: number;
  sampledAtMs: number;
  cpu: SystemCpuInfo;
  memory: SystemMemoryInfo;
  memoryConsumers: SystemMemoryProcess[];
  gpus: SystemGpuInfo[];
  battery: SystemBatteryInfo;
  networks: SystemNetworkInfo[];
  displays: SystemDisplayInfo[];
  disks: SystemDiskInfo[];
  warnings: string[];
}
