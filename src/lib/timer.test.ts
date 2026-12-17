import { describe, expect, it } from "vitest";
import {
  clockProgress,
  formatClock,
  formatStopwatch,
  nextPomodoroPhase,
  sanitizeTimerSettings,
  secondsFromParts,
  splitSeconds,
} from "./timer";

describe("timer helpers", () => {
  it("formats clocks at minute and hour scales", () => {
    expect(formatClock(0)).toBe("00:00");
    expect(formatClock(59_001)).toBe("01:00");
    expect(formatClock(3_661_000)).toBe("01:01:01");
    expect(formatClock(65_000, true)).toBe("00:01:05");
    expect(formatStopwatch(1)).toBe("00:00");
    expect(formatStopwatch(999)).toBe("00:00");
    expect(formatStopwatch(1_000)).toBe("00:01");
    expect(formatStopwatch(65_999, true)).toBe("00:01:05");
  });

  it("splits and combines time parts safely", () => {
    expect(splitSeconds(3_661)).toEqual({ hours: 1, minutes: 1, seconds: 1 });
    expect(secondsFromParts(1, 2, 3)).toBe(3_723);
    expect(secondsFromParts(-1, 99, 99)).toBe(59 * 60 + 59);
  });

  it("moves between work and break phases", () => {
    expect(nextPomodoroPhase("work", 1, 4)).toBe("short-break");
    expect(nextPomodoroPhase("work", 4, 4)).toBe("long-break");
    expect(nextPomodoroPhase("short-break", 4, 4)).toBe("work");
  });

  it("clamps persisted settings", () => {
    const settings = sanitizeTimerSettings({
      workMinutes: -1,
      shortBreakMinutes: 99,
      longBreakMinutes: Number.NaN,
      countdownSeconds: 1,
    });
    expect(settings.workMinutes).toBe(1);
    expect(settings.shortBreakMinutes).toBe(60);
    expect(settings.longBreakMinutes).toBe(15);
    expect(settings.countdownSeconds).toBe(1);
  });

  it("clamps progress", () => {
    expect(clockProgress(500, 1_000)).toBe(0.5);
    expect(clockProgress(-1, 1_000)).toBe(0);
    expect(clockProgress(2_000, 1_000)).toBe(1);
    expect(clockProgress(1, 0)).toBe(0);
  });
});
