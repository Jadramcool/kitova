import { describe, expect, it } from "vitest";
import { buildLaunchCommandPreview } from "./launchCommand";

const base = {
  request: "launch" as const,
  cwd: "D:\\work\\app",
  deviceId: "windows",
  mode: "debug" as const,
  program: "lib/main_dev.dart",
  sdkPath: "C:\\flutter",
  toolArgs: "",
  programArgs: "",
  attachUri: "",
  env: {},
  noDebug: false,
  stopOnEntry: false,
  runViaFlutter: true,
  customTool: "",
};

describe("launch command preview", () => {
  it("derives a PowerShell launch command from the current configuration", () => {
    const preview = buildLaunchCommandPreview({
      ...base,
      toolArgs: "--flavor\nproduction",
      programArgs: "--probe\nvalue with space",
      env: { ENV: "prod", TOKEN: "it's local" },
      stopOnEntry: true,
    });

    expect(preview).toContain("Set-Location 'D:\\work\\app'");
    expect(preview).toContain("$env:ENV = 'prod'");
    expect(preview).toContain("$env:TOKEN = 'it''s local'");
    expect(preview).toContain("& 'C:\\flutter\\bin\\flutter.bat' run -d 'windows' --debug");
    expect(preview).toContain("--target 'lib/main_dev.dart'");
    expect(preview).toContain("'--flavor' 'production'");
    expect(preview).toContain("--start-paused");
    expect(preview).toContain("-- '--probe' 'value with space'");
    expect(preview).not.toContain("#");
  });

  it("uses the supported Flutter debug-url option for attach", () => {
    const preview = buildLaunchCommandPreview({
      ...base,
      request: "attach",
      mode: "profile",
      attachUri: "ws://127.0.0.1:1234/token/ws",
      programArgs: "--ignored",
      toolArgs: "--verbose",
    });

    expect(preview).toContain(
      "attach --debug-url 'ws://127.0.0.1:1234/token/ws' --target 'lib/main_dev.dart' --profile '--verbose'",
    );
    expect(preview).not.toContain("--ignored");
    expect(preview).not.toContain("#");
    expect(preview).not.toContain("--debug-uri");
  });

  it("shows actionable placeholders and honors a custom DAP tool", () => {
    const preview = buildLaunchCommandPreview({
      ...base,
      request: "attach",
      mode: "release",
      deviceId: "",
      sdkPath: "",
      attachUri: "",
      customTool: "fvm flutter",
    });

    expect(preview).toContain("fvm flutter attach --debug-url '<vm-service-uri>'");
    expect(preview).not.toContain("--release");
    expect(preview).not.toContain("#");
  });
});
