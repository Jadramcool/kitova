/** 系统信息窗口的纯展示规则：容量、运行时长与负载等级。 */

import type { SystemBatteryInfo, SystemDiskInfo, SystemInfoSnapshot } from "../types/systemInfo";

const GIB = 1024 ** 3;
const MIB = 1024 ** 2;
const TIB = 1024 ** 4;

/** 把字节格式化成人能快速比较的单位。整数 GB/TB 不带多余小数。 */
export function formatBytes(bytes: number, options: { compact?: boolean } = {}): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return options.compact ? "0 GB" : "0 B";
  const compact = options.compact ?? true;
  if (bytes >= TIB) return `${trimFixed(bytes / TIB, compact ? 1 : 2)} TB`;
  if (bytes >= GIB) return `${trimFixed(bytes / GIB, compact ? 1 : 2)} GB`;
  if (bytes >= MIB) return `${trimFixed(bytes / MIB, compact ? 0 : 1)} MB`;
  if (bytes >= 1024) return `${trimFixed(bytes / 1024, compact ? 0 : 1)} KB`;
  return `${Math.round(bytes)} B`;
}

function trimFixed(value: number, digits: number): string {
  return value.toFixed(digits).replace(/\.0+$/, "");
}

/** 运行时长：最多显示两级，避免一行过长。 */
export function formatUptime(totalSeconds: number): string {
  const seconds = Math.max(0, Math.floor(totalSeconds));
  if (seconds < 60) return "不足 1 分钟";
  const days = Math.floor(seconds / 86_400);
  const hours = Math.floor((seconds % 86_400) / 3_600);
  const minutes = Math.floor((seconds % 3_600) / 60);
  if (days > 0) return hours > 0 ? `${days} 天 ${hours} 小时` : `${days} 天`;
  if (hours > 0) return minutes > 0 ? `${hours} 小时 ${minutes} 分钟` : `${hours} 小时`;
  return `${minutes} 分钟`;
}

export function formatRate(bytesPerSecond: number): string {
  if (!Number.isFinite(bytesPerSecond) || bytesPerSecond <= 0) return "0 B/s";
  return `${formatBytes(bytesPerSecond, { compact: false })}/s`;
}

export function formatMbps(mbps: number): string {
  if (!Number.isFinite(mbps) || mbps < 0) return "未报告";
  if (mbps >= 100) return `${Math.round(mbps)} Mbps`;
  if (mbps >= 10) return `${mbps.toFixed(1)} Mbps`;
  return `${mbps.toFixed(2)} Mbps`;
}

export function formatLatency(milliseconds: number): string {
  if (!Number.isFinite(milliseconds) || milliseconds < 0) return "未报告";
  if (milliseconds < 1) return "<1 ms";
  return `${Math.round(milliseconds)} ms`;
}

export function formatDuration(milliseconds: number): string {
  if (!Number.isFinite(milliseconds) || milliseconds < 0) return "未报告";
  if (milliseconds < 1_000) return `${Math.round(milliseconds)} ms`;
  return `${(milliseconds / 1_000).toFixed(milliseconds < 10_000 ? 1 : 0)} s`;
}

export function formatFrequency(mhz: number): string {
  if (!Number.isFinite(mhz) || mhz <= 0) return "未报告";
  if (mhz >= 1_000) return `${trimFixed(mhz / 1_000, 2)} GHz`;
  return `${Math.round(mhz)} MHz`;
}

export function formatLinkSpeed(bitsPerSecond: number | null): string {
  if (!bitsPerSecond || bitsPerSecond <= 0) return "未报告";
  if (bitsPerSecond >= 1_000_000_000) {
    return `${trimFixed(bitsPerSecond / 1_000_000_000, 1)} Gbps`;
  }
  if (bitsPerSecond >= 1_000_000) {
    return `${trimFixed(bitsPerSecond / 1_000_000, 0)} Mbps`;
  }
  return `${Math.round(bitsPerSecond / 1_000)} Kbps`;
}

export function batteryStateLabel(battery: SystemBatteryInfo): string {
  if (!battery.present) return "未检测到电池";
  if (battery.charging === true) return "正在充电";
  if (battery.discharging === true) return "使用电池";
  if (battery.acOnline === true) return "已接通电源";
  if (battery.acOnline === false) return "使用电池";
  return "电源状态未知";
}

export function batteryPowerLabel(battery: SystemBatteryInfo): string {
  if (battery.charging === true) return "充电速度";
  if (battery.discharging === true) return "耗电速度";
  return "电池功率";
}

export function batteryEstimateLabel(battery: SystemBatteryInfo): string {
  if (battery.charging === true) return "预计充满";
  if (battery.discharging === true) return "预计可用";
  return "预计时间";
}

export function formatBatteryPower(battery: SystemBatteryInfo): string {
  const watts = battery.powerWatts;
  if (watts === null || !Number.isFinite(watts) || watts <= 0) return "未报告";
  return `${watts.toFixed(1)} W`;
}

export function formatBatteryHealth(percent: number | null): string {
  if (percent === null || !Number.isFinite(percent) || percent <= 0 || percent > 150) {
    return "未报告";
  }
  return `${percent.toFixed(0)}%`;
}

export function formatBatteryEstimate(battery: SystemBatteryInfo): string {
  if (!battery.estimatedSecs || battery.estimatedSecs <= 0) return "未报告";
  return formatUptime(battery.estimatedSecs);
}

export function batterySourceLabel(battery: SystemBatteryInfo): string {
  if (battery.acOnline === true) return "已接通电源";
  if (battery.acOnline === false) return "电池供电";
  return "未报告";
}

export function shortDisplayId(deviceId: string): string {
  const parts = deviceId.split("\\").filter(Boolean);
  return parts[parts.length - 1] || deviceId;
}

export function buildSparkline(
  values: readonly number[],
  width = 300,
  height = 34,
  min = 0,
  max = 100,
): { line: string; area: string } {
  const low = Number.isFinite(min) ? min : 0;
  const high = Number.isFinite(max) && max > low ? max : low + 1;
  const points = values.length
    ? values.map((value) => Math.min(100, Math.max(0, ((value - low) / (high - low)) * 100)))
    : [0];
  const plotted = points.length === 1 ? [points[0], points[0]] : points;
  const step = width / Math.max(1, plotted.length - 1);
  const line = plotted
    .map((value, index) => {
      const x = (step * index).toFixed(2);
      const y = (height - 2 - (value / 100) * (height - 4)).toFixed(2);
      return `${index === 0 ? "M" : "L"}${x} ${y}`;
    })
    .join("");
  return {
    line,
    area: `${line}L${width} ${height}L0 ${height}Z`,
  };
}

export type LoadTone = "normal" | "warning" | "danger";

/** 只在确实需要提醒时使用状态色；颜色之外同时给文字状态。 */
export function loadTone(percent: number): LoadTone {
  if (percent >= 95) return "danger";
  if (percent >= 85) return "warning";
  return "normal";
}

export function loadLabel(percent: number): string {
  if (percent >= 95) return "紧张";
  if (percent >= 85) return "偏高";
  return "正常";
}

/** 磁盘排序：固定卷在前，同组按盘符 / 挂载点。 */
export function sortDisks(disks: SystemDiskInfo[]): SystemDiskInfo[] {
  return [...disks].sort(
    (a, b) =>
      Number(a.removable) - Number(b.removable) ||
      a.mountPoint.localeCompare(b.mountPoint, "zh-CN", { numeric: true }),
  );
}

const clockFormatter = new Intl.DateTimeFormat("zh-CN", {
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

export function formatClock(unixMs: number): string {
  if (!Number.isFinite(unixMs) || unixMs <= 0) return "未知";
  return clockFormatter.format(new Date(unixMs));
}

/** 生成适合贴进 issue / 聊天窗口的纯文本系统摘要。 */
export function buildSystemInfoSummary(snapshot: SystemInfoSnapshot): string {
  const cpuPercent = snapshot.cpu.utilityPercent ?? snapshot.cpu.busyPercent;
  const cpuMetric = snapshot.cpu.utilityPercent === null ? "忙碌时间" : "性能容量";
  const cpuLoad = `${cpuMetric} ${cpuPercent.toFixed(1)}%（${loadLabel(cpuPercent)}）`;
  const cpuHardware = [
    formatFrequency(snapshot.cpu.currentFrequencyMhz),
    snapshot.cpu.powerWatts === null
      ? "功耗未报告"
      : `${snapshot.cpu.powerWatts.toFixed(1)} W 封装功耗`,
    snapshot.cpu.temperatureC === null
      ? "温度未报告"
      : `${snapshot.cpu.temperatureC.toFixed(0)}°C(ACPI)`,
  ].join(" · ");
  const memoryLoad = `${formatBytes(snapshot.memory.usedBytes)} / ${formatBytes(
    snapshot.memory.totalBytes,
  )}（${snapshot.memory.usagePercent.toFixed(1)}%，${loadLabel(snapshot.memory.usagePercent)}）`;
  const memoryConsumerLines = snapshot.memoryConsumers.map(
    (process) =>
      `- ${process.name} (PID ${process.pid})：${formatBytes(
        process.memoryBytes,
      )} · 占整机 ${process.memoryPercent.toFixed(1)}%`,
  );
  const diskLines = sortDisks(snapshot.disks).map(
    (disk) =>
      `- ${disk.mountPoint || disk.name}：${formatBytes(
        disk.availableBytes,
      )} 可用 / ${formatBytes(disk.totalBytes)}（已用 ${disk.usagePercent.toFixed(0)}%）`,
  );
  const gpuLines = snapshot.gpus.map((gpu) => {
    const usage = gpu.usagePercent === null ? "负载未报告" : `实时 ${gpu.usagePercent.toFixed(1)}%`;
    const memory =
      gpu.totalMemoryBytes === null
        ? "显存未报告"
        : gpu.usedMemoryBytes === null
          ? `${formatBytes(gpu.totalMemoryBytes)} 专用显存 · 已用未报告`
          : `${formatBytes(gpu.usedMemoryBytes ?? 0)} / ${formatBytes(gpu.totalMemoryBytes)} 专用显存`;
    const telemetry = [
      gpu.temperatureC === null ? null : `${gpu.temperatureC.toFixed(0)}°C`,
      gpu.powerWatts === null ? null : `${gpu.powerWatts.toFixed(1)} W`,
    ]
      .filter((value): value is string => value !== null)
      .join(" · ");
    const driver = gpu.driverVersion ? ` · 驱动 ${gpu.driverVersion}` : "";
    const runtime = telemetry ? ` · ${telemetry}` : "";
    return `- ${gpu.name}：${usage} · ${memory}${runtime}${driver}`;
  });
  const primaryNetwork = snapshot.networks[0];
  const networkLine = primaryNetwork
    ? `网络：${primaryNetwork.name} · ${primaryNetwork.ipv4.join(", ")} · 链路 ${formatLinkSpeed(primaryNetwork.linkSpeedBps)} · ↓ ${formatRate(primaryNetwork.receiveBytesPerSec)} ↑ ${formatRate(primaryNetwork.transmitBytesPerSec)}`
    : "网络：未读取到活动接口";
  const displayLines = snapshot.displays.map(
    (display) =>
      `- ${display.name}：${display.width} × ${display.height} @ ${display.refreshHz || "?"} Hz · ${display.scalePercent}%${display.primary ? " · 主屏" : ""}`,
  );
  const battery = snapshot.battery;
  const batteryLine = battery.present
    ? `电池：${battery.chargePercent ?? "?"}% · ${batteryStateLabel(battery)} · ${batteryPowerLabel(
        battery,
      )} ${formatBatteryPower(battery)} · ${batteryEstimateLabel(
        battery,
      )} ${formatBatteryEstimate(battery)} · 健康度 ${formatBatteryHealth(
        battery.healthPercent,
      )} · ${batterySourceLabel(battery)}`
    : "电池：未检测到";

  return [
    "Kitova 系统摘要",
    `设备：${snapshot.hostName}`,
    `系统：${snapshot.osName} ${snapshot.osVersion} · ${snapshot.architecture} · 内核 ${snapshot.kernelVersion}`,
    `CPU：${snapshot.cpu.brand || "未报告"} · ${snapshot.cpu.physicalCores} 物理核 / ${snapshot.cpu.logicalCores} 逻辑核 · ${cpuLoad} · ${cpuHardware}`,
    `内存：${memoryLoad}`,
    ...(memoryConsumerLines.length ? ["内存占用 Top 3：", ...memoryConsumerLines] : []),
    "显卡：",
    ...(gpuLines.length ? gpuLines : ["- 未读取到显卡信息"]),
    networkLine,
    "显示：",
    ...(displayLines.length ? displayLines : ["- 未读取到显示器信息"]),
    batteryLine,
    "磁盘：",
    ...(diskLines.length ? diskLines : ["- 未读取到可用卷"]),
    `运行时长：${formatUptime(snapshot.uptimeSecs)}`,
    `采样时间：${formatClock(snapshot.sampledAtMs)}`,
    ...(snapshot.warnings.length ? [`提示：${snapshot.warnings.join("；")}`] : []),
  ].join("\n");
}
