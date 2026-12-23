const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

export function formatBytes(value: number | null | undefined, digits = 1): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "—";
  let amount = Math.max(0, value);
  let unit = 0;
  while (amount >= 1024 && unit < BYTE_UNITS.length - 1) {
    amount /= 1024;
    unit += 1;
  }
  const precision = amount >= 100 || unit === 0 ? 0 : digits;
  return String(amount.toFixed(precision)) + " " + BYTE_UNITS[unit];
}

export function formatRate(value: number | null | undefined): string {
  return formatBytes(value, 1) + "/s";
}

export function formatPercent(value: number | null | undefined, digits = 0): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "—";
  return String(Math.min(100, Math.max(0, value)).toFixed(digits)) + "%";
}

export function formatFrequency(mhz: number | null | undefined): string {
  if (!mhz || !Number.isFinite(mhz)) return "—";
  if (mhz >= 1000) return String((mhz / 1000).toFixed(2)) + " GHz";
  return String(Math.round(mhz)) + " MHz";
}

export function formatCurrency(value: number | null | undefined, currency: string): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return "—";
  const locale = currency === "CNY" ? "zh-CN" : "en-US";
  try {
    return new Intl.NumberFormat(locale, {
      style: "currency",
      currency: currency || "USD",
      maximumFractionDigits: 2,
    }).format(value);
  } catch {
    return currency + " " + value.toFixed(2);
  }
}

export function formatTime(ms: number | null | undefined): string {
  if (!ms) return "—";
  return new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).format(new Date(ms));
}

export function formatResetAt(value: string | null, now = Date.now()): string {
  if (!value) return "重置时间未知";
  const target = Date.parse(value);
  if (!Number.isFinite(target)) return value;
  const deltaMinutes = Math.max(0, Math.round((target - now) / 60_000));
  if (deltaMinutes <= 1) return "即将重置";
  if (deltaMinutes < 60) return String(deltaMinutes) + " 分钟后重置";
  const hours = Math.round(deltaMinutes / 60);
  if (hours < 48) return String(hours) + " 小时后重置";
  return String(Math.round(hours / 24)) + " 天后重置";
}

export function formatUptime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "—";
  const days = Math.floor(seconds / 86400);
  const hours = Math.floor((seconds % 86400) / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  if (days) return String(days) + " 天 " + String(hours) + " 小时";
  if (hours) return String(hours) + " 小时 " + String(minutes) + " 分";
  return String(minutes) + " 分钟";
}

export function clampPercent(value: number | null | undefined): number {
  if (value === null || value === undefined || !Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, value));
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds) || seconds < 0) {
    return "00:00";
  }
  const mins = Math.floor(seconds / 60);
  const secs = Math.floor(seconds % 60);
  return String(mins).padStart(2, "0") + ":" + String(secs).padStart(2, "0");
}

export function formatCompactReset(value: string | null | undefined, now = Date.now()): string {
  if (!value) return "";
  const target = Date.parse(value);
  if (!Number.isFinite(target)) return "";
  const deltaMins = Math.max(0, Math.round((target - now) / 60_000));
  if (deltaMins <= 1) return "即将重置";
  if (deltaMins < 60) return String(deltaMins) + "m";
  const hours = Math.round(deltaMins / 60);
  if (hours < 48) return String(hours) + "h";
  return String(Math.round(hours / 24)) + "d";
}
