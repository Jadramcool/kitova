import type { AppSettings, OpenCodePlan } from "../types";

export const DEFAULT_SETTINGS: AppSettings = {
  version: 1,
  refreshIntervalSeconds: 1,
  lanPort: 19288,
  deepseek: {
    enabled: true,
    apiKey: "",
    minimumBalance: null,
    monthlyBudget: null,
  },
  opencode: {
    enabled: true,
    apiKey: "",
    plan: "go",
  },
  antigravity: {
    enabled: true,
    command: "",
  },
};

const OPEN_CODE_PLANS = new Set<OpenCodePlan>(["go", "go-plus", "go-teams"]);

function recordOf(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === "object" ? (value as Record<string, unknown>) : {};
}

function stringOf(value: unknown, fallback = ""): string {
  return typeof value === "string" ? value : fallback;
}

function booleanOf(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

function numberOrNull(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string" && value.trim()) {
    const parsed = Number(value);
    if (Number.isFinite(parsed)) return parsed;
  }
  return null;
}

function positiveInteger(value: unknown, fallback: number, min: number, max: number): number {
  const parsed = numberOrNull(value);
  if (parsed === null) return fallback;
  const rounded = Math.round(parsed);
  return rounded >= min && rounded <= max ? rounded : fallback;
}

function cloneDefaults(): AppSettings {
  return {
    ...DEFAULT_SETTINGS,
    deepseek: { ...DEFAULT_SETTINGS.deepseek },
    opencode: { ...DEFAULT_SETTINGS.opencode },
    antigravity: { ...DEFAULT_SETTINGS.antigravity },
  };
}

export function normalizeSettings(value: unknown): AppSettings {
  const defaults = cloneDefaults();
  const source = recordOf(value);
  const deepseek = recordOf(source.deepseek);
  const opencode = recordOf(source.opencode);
  const antigravity = recordOf(source.antigravity);
  const plan = stringOf(opencode.plan, defaults.opencode.plan) as OpenCodePlan;

  return {
    version: 1,
    refreshIntervalSeconds: positiveInteger(
      source.refreshIntervalSeconds,
      defaults.refreshIntervalSeconds,
      1,
      10,
    ),
    lanPort: positiveInteger(source.lanPort, defaults.lanPort, 1024, 65535),
    deepseek: {
      enabled: booleanOf(deepseek.enabled, defaults.deepseek.enabled),
      apiKey: stringOf(deepseek.apiKey).trim(),
      minimumBalance: numberOrNull(deepseek.minimumBalance),
      monthlyBudget: numberOrNull(deepseek.monthlyBudget),
    },
    opencode: {
      enabled: booleanOf(opencode.enabled, defaults.opencode.enabled),
      apiKey: stringOf(opencode.apiKey).trim(),
      plan: OPEN_CODE_PLANS.has(plan) ? plan : defaults.opencode.plan,
    },
    antigravity: {
      enabled: booleanOf(antigravity.enabled, defaults.antigravity.enabled),
      command: stringOf(antigravity.command).trim(),
    },
  };
}

export function validateSettings(settings: AppSettings): string[] {
  const issues: string[] = [];
  if (settings.lanPort < 1024 || settings.lanPort > 65535) {
    issues.push("局域网端口需在 1024–65535 之间");
  }
  if (settings.refreshIntervalSeconds < 1 || settings.refreshIntervalSeconds > 10) {
    issues.push("刷新间隔需在 1–10 秒之间");
  }
  if (settings.deepseek.minimumBalance !== null && settings.deepseek.minimumBalance < 0) {
    issues.push("DeepSeek 余额提醒线不能为负数");
  }
  if (settings.deepseek.monthlyBudget !== null && settings.deepseek.monthlyBudget <= 0) {
    issues.push("DeepSeek 月度预算必须大于 0");
  }
  return issues;
}

export function settingsWithoutSecrets(settings: AppSettings): string {
  return JSON.stringify({
    ...settings,
    deepseek: { ...settings.deepseek, apiKey: settings.deepseek.apiKey ? "configured" : "" },
    opencode: { ...settings.opencode, apiKey: settings.opencode.apiKey ? "configured" : "" },
  });
}
