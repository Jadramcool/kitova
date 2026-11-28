import type { RunMode } from "../types";

export interface LaunchCommandPreviewInput {
  request: "launch" | "attach";
  cwd: string;
  deviceId: string;
  mode: RunMode;
  program: string;
  sdkPath: string;
  toolArgs: string;
  programArgs: string;
  attachUri: string;
  env: Record<string, string>;
  noDebug: boolean;
  stopOnEntry: boolean;
  runViaFlutter: boolean;
  customTool: string;
}

export function buildLaunchCommandPreview(input: LaunchCommandPreviewInput): string {
  const lines: string[] = [];
  const cwd = input.cwd.trim();
  if (cwd) lines.push(`Set-Location ${quotePowerShell(cwd)}`);

  for (const [key, value] of Object.entries(input.env).sort(([left], [right]) =>
    left.localeCompare(right),
  )) {
    if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) {
      lines.push(`$env:${key} = ${quotePowerShell(value)}`);
    }
  }

  const toolArgs = splitLines(input.toolArgs);
  const programArgs = splitLines(input.programArgs);
  const target = input.program.trim() || "lib/main.dart";
  const flutter = flutterCommand(input.sdkPath, input.customTool);

  if (input.request === "attach") {
    const parts = [
      flutter,
      "attach",
      "--debug-url",
      quotePowerShell(input.attachUri.trim() || "<vm-service-uri>"),
      "--target",
      quotePowerShell(target),
    ];
    if (input.mode === "profile") parts.push("--profile");
    parts.push(...toolArgs.map(quotePowerShell));
    lines.push(parts.join(" "));
  } else {
    const parts = [
      flutter,
      "run",
      "-d",
      quotePowerShell(input.deviceId || "<device-id>"),
      `--${input.mode}`,
      "--target",
      quotePowerShell(target),
      ...toolArgs.map(quotePowerShell),
    ];
    if (input.stopOnEntry) parts.push("--start-paused");
    if (programArgs.length) parts.push("--", ...programArgs.map(quotePowerShell));
    lines.push(parts.join(" "));
  }

  return lines.join("\n");
}

function splitLines(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((item) => item.trim())
    .filter(Boolean);
}

function flutterCommand(sdkPath: string, customTool: string): string {
  const custom = customTool.trim();
  if (custom) return custom;

  const sdk = sdkPath.trim().replace(/[\\/]+$/, "");
  if (!sdk) return "flutter";
  return `& ${quotePowerShell(`${sdk}\\bin\\flutter.bat`)}`;
}

function quotePowerShell(value: string): string {
  return `'${value.replaceAll("'", "''")}'`;
}
