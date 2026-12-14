/**
 * 用户自定义插件图标。
 *
 * 以 data URL 形式保存在 localStorage（图标是小图，限制 256 KB），同一宿主源
 * 的所有窗口共享，并通过 storage 事件同步。只接受常见位图与 SVG；SVG 通过
 * `<img>` 加载，不执行其中脚本。
 */
import { ref } from "vue";

const STORAGE_KEY = "kitova.pluginIcons.v1";
export const MAX_ICON_BYTES = 256 * 1024;
const DATA_URL_RE = /^data:image\/(png|jpeg|webp|svg\+xml);base64,/;

function readOverrides(): Record<string, string> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const out: Record<string, string> = {};
    for (const [pluginId, value] of Object.entries(parsed as Record<string, unknown>)) {
      if (typeof value === "string" && DATA_URL_RE.test(value)) out[pluginId] = value;
    }
    return out;
  } catch {
    return {};
  }
}

function writeOverrides(value: Record<string, string>) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
  } catch {
    /* 存储失败时仍保留本次会话内的覆盖 */
  }
}

export const pluginIconOverrides = ref<Record<string, string>>(
  typeof window !== "undefined" ? readOverrides() : {},
);

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key === STORAGE_KEY) pluginIconOverrides.value = readOverrides();
  });
}

export function getPluginIconOverride(pluginId: string): string | null {
  return pluginIconOverrides.value[pluginId] ?? null;
}

export function setPluginIconOverride(pluginId: string, dataUrl: string): void {
  if (!pluginId) throw new Error("缺少插件 ID");
  if (!DATA_URL_RE.test(dataUrl)) {
    throw new Error("只支持 PNG、JPEG、WebP 或 SVG 图片");
  }
  if (dataUrl.length > MAX_ICON_BYTES * 1.5) {
    throw new Error("图标文件不能超过 256 KB");
  }
  pluginIconOverrides.value = { ...pluginIconOverrides.value, [pluginId]: dataUrl };
  writeOverrides(pluginIconOverrides.value);
}

export function clearPluginIconOverride(pluginId: string): void {
  if (!(pluginId in pluginIconOverrides.value)) return;
  const next = { ...pluginIconOverrides.value };
  delete next[pluginId];
  pluginIconOverrides.value = next;
  writeOverrides(next);
}
