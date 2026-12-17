import type { PomodoroPhase, TimerSettings } from "../types/timer";

export const DEFAULT_TIMER_SETTINGS: TimerSettings = {
  workMinutes: 25,
  shortBreakMinutes: 5,
  longBreakMinutes: 15,
  longBreakInterval: 4,
  autoContinue: true,
  notifications: true,
  countdownSeconds: 5 * 60,
};

export function clampInteger(value: unknown, min: number, max: number, fallback: number) {
  const n = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.round(n)));
}

export function secondsFromParts(hours: number, minutes: number, seconds: number) {
  const h = clampInteger(hours, 0, 23, 0);
  const m = clampInteger(minutes, 0, 59, 0);
  const s = clampInteger(seconds, 0, 59, 0);
  return h * 3600 + m * 60 + s;
}

export function splitSeconds(total: number) {
  const safe = Math.max(0, Math.floor(total));
  return {
    hours: Math.floor(safe / 3600),
    minutes: Math.floor((safe % 3600) / 60),
    seconds: safe % 60,
  };
}

/** 大号计时数字：默认总是保留两位分钟；超过 1 小时才显示小时位。 */
export function formatClock(ms: number, alwaysHours = false) {
  const total = Math.max(0, Math.ceil(ms / 1000));
  const { hours, minutes, seconds } = splitSeconds(total);
  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");
  return hours > 0 || alwaysHours ? `${String(hours).padStart(2, "0")}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** 秒表与分圈计时：向下取整，避免 1ms 就跳到 00:01。 */
export function formatStopwatch(ms: number, alwaysHours = false) {
  const total = Math.max(0, Math.floor(ms / 1000));
  const { hours, minutes, seconds } = splitSeconds(total);
  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");
  return hours > 0 || alwaysHours ? `${String(hours).padStart(2, "0")}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function phaseSeconds(settings: TimerSettings, phase: PomodoroPhase) {
  const minutes =
    phase === "work"
      ? settings.workMinutes
      : phase === "short-break"
        ? settings.shortBreakMinutes
        : settings.longBreakMinutes;
  return clampInteger(minutes, 1, 180, 25) * 60;
}

export function nextPomodoroPhase(
  phase: PomodoroPhase,
  completedWorkSessions: number,
  longBreakInterval: number,
): PomodoroPhase {
  if (phase !== "work") return "work";
  const interval = clampInteger(longBreakInterval, 2, 12, 4);
  return completedWorkSessions > 0 && completedWorkSessions % interval === 0
    ? "long-break"
    : "short-break";
}

export function clockProgress(remainingMs: number, totalMs: number) {
  if (totalMs <= 0) return 0;
  return Math.min(1, Math.max(0, remainingMs / totalMs));
}

export function sanitizeTimerSettings(
  input: Partial<TimerSettings> | null | undefined,
): TimerSettings {
  return {
    workMinutes: clampInteger(input?.workMinutes, 1, 180, DEFAULT_TIMER_SETTINGS.workMinutes),
    shortBreakMinutes: clampInteger(
      input?.shortBreakMinutes,
      1,
      60,
      DEFAULT_TIMER_SETTINGS.shortBreakMinutes,
    ),
    longBreakMinutes: clampInteger(
      input?.longBreakMinutes,
      1,
      120,
      DEFAULT_TIMER_SETTINGS.longBreakMinutes,
    ),
    longBreakInterval: clampInteger(
      input?.longBreakInterval,
      2,
      12,
      DEFAULT_TIMER_SETTINGS.longBreakInterval,
    ),
    autoContinue: input?.autoContinue ?? DEFAULT_TIMER_SETTINGS.autoContinue,
    notifications: input?.notifications ?? DEFAULT_TIMER_SETTINGS.notifications,
    countdownSeconds: clampInteger(
      input?.countdownSeconds,
      1,
      24 * 3600,
      DEFAULT_TIMER_SETTINGS.countdownSeconds,
    ),
  };
}
