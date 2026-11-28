/** 计时器窗口的数据形状，与 `src-tauri/src/timer.rs` 对应。 */

export type TimerMode = "pomodoro" | "countdown" | "stopwatch";
export type PomodoroPhase = "work" | "short-break" | "long-break";

export type PomodoroCycle = Pick<
  TimerSettings,
  "workMinutes" | "shortBreakMinutes" | "longBreakMinutes" | "longBreakInterval"
> & { completed: number };

export interface TimerSchedule {
  cycle?: PomodoroCycle | null;
  revision: number;
  kind: "pomodoro-work" | "pomodoro-short-break" | "pomodoro-long-break" | "countdown";
  durationMs: number;
  totalDurationMs: number;
  dueAtMs: number;
  title: string;
  body: string;
  notify: boolean;
}

export interface TimerFinishedPayload {
  revision: number;
  kind: TimerSchedule["kind"];
  dueAtMs: number;
  title: string;
  body: string;
}

export interface TimerSettings {
  workMinutes: number;
  shortBreakMinutes: number;
  longBreakMinutes: number;
  longBreakInterval: number;
  autoContinue: boolean;
  notifications: boolean;
  countdownSeconds: number;
}

export interface TimerLap {
  index: number;
  totalMs: number;
  splitMs: number;
}
