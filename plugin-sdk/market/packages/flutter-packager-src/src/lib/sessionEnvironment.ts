import type { PackagingEnvironmentProfile } from "../types";

const preferredOrder = ["prod", "preview", "qa", "test", "staging", "stage", "dev"];

const displayNames: Record<string, string> = {
  prod: "生产",
  production: "生产",
  preview: "预发布",
  staging: "预发布",
  stage: "预发布",
  qa: "测试",
  test: "测试",
  testing: "测试",
  dev: "开发",
  development: "开发",
};

export interface SessionEnvironmentResolution {
  name: string;
  profile: PackagingEnvironmentProfile | null;
  target: string;
  args: string[];
}

export function orderedEnvironmentNames(
  profiles: Readonly<Record<string, PackagingEnvironmentProfile>>,
): string[] {
  return Object.keys(profiles).sort((left, right) => {
    const leftIndex = preferredOrder.indexOf(left.toLocaleLowerCase());
    const rightIndex = preferredOrder.indexOf(right.toLocaleLowerCase());
    if (leftIndex >= 0 || rightIndex >= 0) {
      return (
        (leftIndex < 0 ? Number.MAX_SAFE_INTEGER : leftIndex) -
        (rightIndex < 0 ? Number.MAX_SAFE_INTEGER : rightIndex)
      );
    }
    return left.localeCompare(right);
  });
}

export function environmentOptionLabel(name: string): string {
  const display = displayNames[name.toLocaleLowerCase()];
  return display ? `${display} (${name})` : name;
}

export function resolveSessionEnvironment(
  environmentName: string,
  profiles: Readonly<Record<string, PackagingEnvironmentProfile>>,
): SessionEnvironmentResolution {
  const name = environmentName.trim();
  if (!name) return { name: "", profile: null, target: "", args: [] };

  const profile = profiles[name] ?? {
    flavor: "",
    target: "",
    apiBaseUrl: "",
    dartDefines: `ENV=${name}`,
  };
  const target = profile.target.trim();
  const args: string[] = [];
  if (profile.flavor.trim()) args.push("--flavor", profile.flavor.trim());

  const defines = splitLines(profile.dartDefines);
  const defineKeys = new Set(defines.map(dartDefineKey));
  if (!defineKeys.has("ENV")) defines.unshift(`ENV=${name}`);
  const apiBaseUrl = profile.apiBaseUrl.trim();
  if (apiBaseUrl && !defineKeys.has("API_BASE_URL")) {
    defines.push(`API_BASE_URL=${apiBaseUrl}`);
  }
  for (const define of defines) args.push(`--dart-define=${define}`);

  return { name, profile, target, args };
}

export function mergeSessionEnvironmentArgs(
  toolArgs: readonly string[],
  profiles: Readonly<Record<string, PackagingEnvironmentProfile>>,
  environmentName: string,
): string[] {
  const environment = resolveSessionEnvironment(environmentName, profiles);
  if (!environment.profile) return [...toolArgs];

  const reservedFlags = new Set<string>();
  if (environment.target) reservedFlags.add("--target");
  if (environment.profile.flavor.trim()) reservedFlags.add("--flavor");
  const reservedDefines = new Set(
    environment.args
      .filter((argument) => argument.startsWith("--dart-define="))
      .map((argument) => dartDefineKey(argument.slice("--dart-define=".length))),
  );

  const merged: string[] = [];
  for (let index = 0; index < toolArgs.length; index += 1) {
    const argument = toolArgs[index];
    if (reservedFlags.has(argument)) {
      index += 1;
      continue;
    }
    if ([...reservedFlags].some((flag) => argument.startsWith(`${flag}=`))) continue;
    if (argument === "--dart-define") {
      const define = toolArgs[index + 1] ?? "";
      if (reservedDefines.has(dartDefineKey(define))) {
        index += 1;
        continue;
      }
    }
    if (argument.startsWith("--dart-define=")) {
      const key = dartDefineKey(argument.slice("--dart-define=".length));
      if (reservedDefines.has(key)) continue;
    }
    merged.push(argument);
  }

  return [...merged, ...environment.args];
}

function splitLines(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((item) => item.trim())
    .filter(Boolean);
}

function dartDefineKey(value: string): string {
  return value.split("=", 1)[0]?.trim() ?? "";
}
