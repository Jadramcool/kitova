import { describe, expect, it } from "vitest";
import { DEFAULT_SETTINGS, normalizeSettings, settingsWithoutSecrets, validateSettings } from "./settings";

describe("settings normalization", () => {
  it("returns defaults for malformed storage", () => {
    expect(normalizeSettings(null)).toEqual(DEFAULT_SETTINGS);
    expect(normalizeSettings({ lanPort: "bad" }).lanPort).toBe(19288);
  });

  it("keeps valid provider settings and rejects unknown plans", () => {
    const settings = normalizeSettings({
      lanPort: 21000,
      deepseek: { enabled: false, apiKey: "  sk-test  ", monthlyBudget: "20" },
      opencode: { apiKey: "oc_sk_test", plan: "unknown" },
    });
    expect(settings.lanPort).toBe(21000);
    expect(settings.deepseek.apiKey).toBe("sk-test");
    expect(settings.deepseek.monthlyBudget).toBe(20);
    expect(settings.opencode.plan).toBe("go");
  });

  it("validates numeric boundaries", () => {
    const settings = normalizeSettings(DEFAULT_SETTINGS);
    settings.lanPort = 80;
    settings.deepseek.monthlyBudget = 0;
    expect(validateSettings(settings)).toHaveLength(2);
  });

  it("redacts provider keys from diagnostics", () => {
    const settings = normalizeSettings({
      deepseek: { apiKey: "sk-secret" },
      opencode: { apiKey: "oc_sk_secret" },
    });
    const serialized = settingsWithoutSecrets(settings);
    expect(serialized).not.toContain("sk-secret");
    expect(serialized).not.toContain("oc_sk_secret");
    expect(serialized).toContain("configured");
  });
});
