export function formatElapsed(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} s`;
  return `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`;
}

export function formatBytes(bytes?: number | null): string {
  if (bytes === null || bytes === undefined || !Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** index;
  return `${value >= 100 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

export function formatSessionState(
  state?: string,
  emptyLabel = "未启动",
): string {
  return (
    {
      preparing: "准备中",
      starting: "启动中",
      running: "运行中",
      paused: "已暂停",
      stopping: "停止中",
      ended: "已结束",
      failed: "失败",
    }[state ?? ""] ?? emptyLabel
  );
}

export function formatTaskState(
  state?: string,
  emptyLabel = "等待任务",
): string {
  return (
    {
      starting: "准备中",
      running: "运行中",
      stopping: "停止中",
      succeeded: "已完成",
      failed: "失败",
      cancelled: "已取消",
    }[state ?? ""] ?? emptyLabel
  );
}
