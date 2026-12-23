import { describe, expect, it } from "vitest";
import {
  clampPercent,
  formatBytes,
  formatCompactReset,
  formatDuration,
  formatFrequency,
  formatPercent,
  formatRate,
  formatUptime,
} from "./format";

describe("format helpers", () => {
  it("formats byte values with binary units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(34.6 * 1024 ** 3)).toBe("34.6 GB");
  });

  it("formats rates and percentages", () => {
    expect(formatRate(1024 * 1024)).toBe("1.0 MB/s");
    expect(formatPercent(54.4)).toBe("54%");
    expect(formatPercent(120)).toBe("100%");
  });

  it("formats frequency and uptime", () => {
    expect(formatFrequency(4400)).toBe("4.40 GHz");
    expect(formatFrequency(900)).toBe("900 MHz");
    expect(formatUptime(90060)).toBe("1 天 1 小时");
  });

  it("clamps invalid percentages to a safe range", () => {
    expect(clampPercent(null)).toBe(0);
    expect(clampPercent(-1)).toBe(0);
    expect(clampPercent(101)).toBe(100);
  });

  it("formats media durations and compact reset labels", () => {
    expect(formatDuration(125)).toBe("02:05");
    expect(formatDuration(null)).toBe("00:00");
    const base = Date.UTC(2026, 11, 18, 12, 0, 0);
    expect(formatCompactReset("2026-12-18T12:45:00Z", base)).toBe("45m");
    expect(formatCompactReset("2026-12-18T15:00:00Z", base)).toBe("3h");
  });
});
