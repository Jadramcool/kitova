/**
 * 插件 / 功能图标。
 *
 * 图标由 `scripts/generate_plugin_icons.py` 生成在 `src/assets/plugin-icons/`，
 * 每个 key 都有 `-light.svg` 与 `-dark.svg` 两套配色；ToolIcon 按当前深浅主题选择。
 * 同时支持用户在插件页上传自定义图标（见 `usePluginIconOverrides`）。
 */
const ICON_FILES = import.meta.glob("../assets/plugin-icons/*.svg", {
  eager: true,
  query: "?url",
  import: "default",
}) as Record<string, string>;

export interface ToolIconAssets {
  light: string;
  dark: string;
}

export const TOOL_ICON_ASSETS: Record<string, ToolIconAssets> = Object.fromEntries(
  Object.keys(ICON_FILES)
    .filter((path) => path.endsWith("-light.svg"))
    .flatMap((path) => {
      const name = path.split("/").pop() ?? "";
      const key = name.replace("-light.svg", "");
      const light = ICON_FILES[path];
      const dark = ICON_FILES[path.replace("-light.svg", "-dark.svg")];
      return light && dark ? [[key, { light, dark }]] : [];
    }),
);

export type ToolPictogramKey = string;

interface ToolIconIdentity {
  pluginId?: string | null;
  featureId?: string | null;
  name?: string | null;
}

const PLUGIN_PICTOGRAMS: Record<string, ToolPictogramKey> = {
  hello: "hello",
  "hello-plugin": "hello",
  "demo-plugin": "hello",
  "dev-plugin": "hello",
  "dev-demo": "hello",
  "json-formatter": "json",
  "image-toolkit": "image",
  "file-toolkit": "file",
  "network-toolbox": "network",
  "api-workbench": "api",
  "local-search": "search",
  "flutter-packager": "flutter",
  "sys-ai-monitor": "monitor",
  "scene-switcher": "scene",
  system: "system",
  "system-info": "activity",
  sysinfo: "activity",
  "clipboard-history": "clipboard",
  "text-kit": "textkit",
  qrcode: "qr",
  "password-gen": "password",
  note: "note",
};

const FEATURE_PICTOGRAMS: Record<string, ToolPictogramKey> = {
  "system:pin-window": "pin",
  "system:hide-window": "hide",
  "system:restore-window": "restore",
  "system:clipboard-history": "clipboard",
  "system:script-runner": "terminal",
  "system:quick-note": "note",
  "system:timer": "timer",
  "system:sysinfo": "activity",
  "image-toolkit:workspace": "image",
  "image-toolkit:convert-images": "image-convert",
  "image-toolkit:resize-images": "image-resize",
  "image-toolkit:crop-images": "image-crop",
  "image-toolkit:watermark-images": "image-watermark",
  "file-toolkit:workspace": "file",
  "file-toolkit:batch-rename": "file-rename",
  "file-toolkit:hash-files": "file-hash",
  "file-toolkit:duplicate-files": "file-duplicate",
  "network-toolbox:workspace": "network",
  "network-toolbox:block-network": "network-block",
  "network-toolbox:throttle-network": "network-throttle",
  "network-toolbox:network-diagnostics": "network-diagnostics",
  "network-toolbox:network-speed-test": "network-speed",
  "api-workbench:workspace": "api",
  "api-workbench:new-request": "api-new",
  "api-workbench:import-curl": "api-curl",
  "local-search:search": "search",
  "flutter-packager:workspace": "flutter",
  "sys-ai-monitor:monitor": "monitor",
  "scene-switcher:manager": "scene",
  "scene-switcher:run-scene": "scene-run",
  "json-formatter:format-json": "json",
  "text-kit:workspace": "textkit",
  "text-kit:base64-decode": "text-base64",
  "text-kit:url-decode": "text-url",
  "text-kit:jwt-decode": "text-jwt",
  "text-kit:timestamp-to-date": "text-date",
  "text-kit:generate-uuid": "text-uuid",
  "text-kit:sha256": "text-sha",
  "hello:inspect-quick-input": "hello-quick",
  "hello:headless-demo": "hello-headless",
  "qrcode:qrcode": "qr",
};

/**
 * 把稳定的插件 / 功能身份映射到宿主内置图形。
 *
 * 先看具体功能，再看插件；未知第三方插件返回 null，调用方继续使用清单里的
 * 系统字体图标，保证旧插件不会因为宿主升级而丢掉自己的图标。
 */
export function resolveToolPictogram({
  pluginId,
  featureId,
  name,
}: ToolIconIdentity): ToolPictogramKey | null {
  const plugin = pluginId?.trim().toLocaleLowerCase() ?? "";
  const feature = featureId?.trim().toLocaleLowerCase() ?? "";
  if (plugin && feature) {
    const exact = FEATURE_PICTOGRAMS[`${plugin}:${feature}`];
    if (exact) return exact;
  }
  if (plugin && PLUGIN_PICTOGRAMS[plugin]) return PLUGIN_PICTOGRAMS[plugin];

  const label = name?.trim().toLocaleLowerCase() ?? "";
  if (!label) return null;
  if (label.includes("json")) return "json";
  if (label.includes("二维码")) return "qr";
  if (label.includes("密码")) return "password";
  if (label.includes("剪贴板")) return "clipboard";
  if (label.includes("脚本")) return "terminal";
  if (label.includes("速记")) return "note";
  if (label.includes("计时") || label.includes("番茄") || label.includes("秒表")) return "timer";
  if (label.includes("系统信息")) return "activity";
  if (label.includes("场景")) return "scene";
  if (label.includes("图片")) return "image";
  if (label.includes("文件")) return "file";
  if (label.includes("网络")) return "network";
  if (label.includes("api")) return "api";
  if (label.includes("搜索")) return "search";
  if (label.includes("flutter")) return "flutter";
  if (label.includes("监控")) return "monitor";
  if (label.includes("置顶")) return "pin";
  if (label.includes("隐藏窗口")) return "hide";
  if (label.includes("唤回")) return "restore";
  return null;
}
