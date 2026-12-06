export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const digits = value >= 100 || index === 0 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[index]}`;
}

export function formatDate(timestamp: number): string {
  if (!timestamp) return "—";
  const date = new Date(timestamp);
  if (Number.isNaN(date.getTime())) return "—";
  return new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(date);
}

export function parseExtensions(input: string): string[] {
  return [...new Set(input.split(/[\s,;，；]+/).map(normalizeExtension).filter(Boolean))];
}

export function normalizeExtension(value: string): string {
  return value.trim().replace(/^\.+/, "").toLocaleLowerCase();
}

export function extensionBadge(extension: string, kind: "file" | "folder"): string {
  if (kind === "folder") return "DIR";
  const value = normalizeExtension(extension);
  if (!value) return "FILE";
  return value.length <= 4 ? value.toLocaleUpperCase() : value.slice(0, 4).toLocaleUpperCase();
}

export function isSensitiveExtension(extension: string): boolean {
  return new Set(["exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "jar", "lnk"]).has(
    normalizeExtension(extension),
  );
}

export function shortPath(path: string, maxLength = 76): string {
  if (path.length <= maxLength) return path;
  const tailLength = Math.max(24, Math.floor(maxLength * 0.58));
  return `…${path.slice(-tailLength)}`;
}