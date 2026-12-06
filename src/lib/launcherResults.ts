import type { LauncherQueryError, LauncherResult } from "../types/launcher";

interface LauncherSource {
  pluginId: string;
  pluginName: string;
  providerName?: string | null;
}

/** 结果来源优先显示 provider；没有 provider 时回退到插件名 / ID。 */
export function launcherResultSource(result: LauncherResult): string {
  return (
    result.providerName?.trim() || result.pluginName.trim() || result.pluginId.trim() || "未知插件"
  );
}

function launcherSourceDetail(source: LauncherSource): string {
  const provider = source.providerName?.trim();
  const plugin = source.pluginName.trim() || source.pluginId.trim() || "未知插件";
  return provider && provider !== plugin ? `${provider} · ${plugin}` : plugin;
}

/** 用于 title 的完整来源：同时保留 provider 与插件名。 */
export function launcherResultSourceDetail(result: LauncherResult): string {
  return launcherSourceDetail(result);
}

/** 错误行来源：provider 与插件名同时存在时用 · 连接，相同值不重复。 */
export function launcherErrorSource(error: LauncherQueryError): string {
  return launcherSourceDetail(error);
}
