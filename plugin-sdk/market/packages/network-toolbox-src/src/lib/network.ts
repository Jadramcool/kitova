import type { AdapterInfo } from "../types";

export const THROTTLE_PRESETS = [1, 5, 10, 20, 50, 100] as const;

export interface Throughput {
  receivedBytesPerSec: number;
  sentBytesPerSec: number;
}

export function clampThrottleMbps(value: number): number {
  if (!Number.isFinite(value)) return 10;
  return Math.min(10_000, Math.max(0.1, Math.round(value * 10) / 10));
}

export function formatRate(bytesPerSecond: number): string {
  if (!Number.isFinite(bytesPerSecond) || bytesPerSecond <= 0) return "0 B/s";
  const units = ["B/s", "KB/s", "MB/s", "GB/s"];
  const exponent = Math.min(units.length - 1, Math.floor(Math.log(bytesPerSecond) / Math.log(1024)));
  const value = bytesPerSecond / 1024 ** exponent;
  const digits = value >= 100 || exponent === 0 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[exponent]}`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const exponent = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** exponent;
  const digits = value >= 100 || exponent === 0 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[exponent]}`;
}

export function formatLinkSpeed(mbps: number | null): string {
  if (mbps === null || !Number.isFinite(mbps) || mbps <= 0) return "未知";
  if (mbps >= 1000) return `${(mbps / 1000).toFixed(mbps % 1000 === 0 ? 0 : 1)} Gbps`;
  return `${mbps.toFixed(mbps % 1 === 0 ? 0 : 1)} Mbps`;
}

export function calculateThroughput(
  previous: { receivedBytes: number; sentBytes: number } | null | undefined,
  current: { receivedBytes: number; sentBytes: number },
  elapsedMs: number,
): Throughput {
  if (!previous || elapsedMs <= 0) {
    return { receivedBytesPerSec: 0, sentBytesPerSec: 0 };
  }
  const seconds = elapsedMs / 1000;
  return {
    receivedBytesPerSec: Math.max(0, (current.receivedBytes - previous.receivedBytes) / seconds),
    sentBytesPerSec: Math.max(0, (current.sentBytes - previous.sentBytes) / seconds),
  };
}

export function primaryAdapter(
  adapters: readonly AdapterInfo[],
  defaultAdapterId: number | null,
): AdapterInfo | null {
  return (
    adapters.find((adapter) => adapter.id === defaultAdapterId) ??
    adapters.find((adapter) => adapter.ipv4.length > 0) ??
    adapters[0] ??
    null
  );
}

export function errorText(reason: unknown): string {
  const text = reason instanceof Error ? reason.message : String(reason);
  const cleaned = text
    .replace(/^Error invoking remote method '[^']+':\s*/i, "")
    .replace(/^Error:\s*/i, "")
    .trim();
  return cleaned || "操作失败，请稍后重试";
}

export function formatDuration(milliseconds: number | null): string {
  if (milliseconds === null || !Number.isFinite(milliseconds) || milliseconds < 0) return "—";
  if (milliseconds < 1000) return `${Math.round(milliseconds)} ms`;
  return `${(milliseconds / 1000).toFixed(1)} s`;
}
export function formatMbps(mbps: number): string {
  if (!Number.isFinite(mbps) || mbps <= 0) return "0.00";
  if (mbps >= 1000) return mbps.toFixed(0);
  if (mbps >= 100) return mbps.toFixed(1);
  return mbps.toFixed(2);
}

export function formatMegabytesPerSecond(mbps: number): string {
  if (!Number.isFinite(mbps) || mbps <= 0) return "0.00 MB/s";
  const value = mbps / 8;
  if (mbps >= 800) return `${value.toFixed(1)} MB/s`;
  const rounded = Math.round(value * 100) / 100;
  return `${rounded.toFixed(2)} MB/s`;
}
