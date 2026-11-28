import activityPng from "../assets/tool-icons/activity.png";
import activitySvg from "../assets/tool-icons/activity.svg";
import clipboardPng from "../assets/tool-icons/clipboard.png";
import clipboardSvg from "../assets/tool-icons/clipboard.svg";
import helloPng from "../assets/tool-icons/hello.png";
import helloSvg from "../assets/tool-icons/hello.svg";
import hidePng from "../assets/tool-icons/hide.png";
import hideSvg from "../assets/tool-icons/hide.svg";
import imageConvertSvg from "../assets/tool-icons/image-convert.svg";
import imageCropSvg from "../assets/tool-icons/image-crop.svg";
import imageResizeSvg from "../assets/tool-icons/image-resize.svg";
import imageWatermarkSvg from "../assets/tool-icons/image-watermark.svg";
import imageWorkspaceSvg from "../assets/tool-icons/image-workspace.svg";
import jsonPng from "../assets/tool-icons/json.png";
import jsonSvg from "../assets/tool-icons/json.svg";
import notePng from "../assets/tool-icons/note.png";
import noteSvg from "../assets/tool-icons/note.svg";
import passwordPng from "../assets/tool-icons/password.png";
import passwordSvg from "../assets/tool-icons/password.svg";
import pinPng from "../assets/tool-icons/pin.png";
import pinSvg from "../assets/tool-icons/pin.svg";
import qrPng from "../assets/tool-icons/qr.png";
import qrSvg from "../assets/tool-icons/qr.svg";
import restorePng from "../assets/tool-icons/restore.png";
import restoreSvg from "../assets/tool-icons/restore.svg";
import systemPng from "../assets/tool-icons/system.png";
import systemSvg from "../assets/tool-icons/system.svg";
import terminalPng from "../assets/tool-icons/terminal.png";
import terminalSvg from "../assets/tool-icons/terminal.svg";
import textKitPng from "../assets/tool-icons/text-kit.png";
import textKitSvg from "../assets/tool-icons/text-kit.svg";
import timerPng from "../assets/tool-icons/timer.png";
import timerSvg from "../assets/tool-icons/timer.svg";

export type ToolPictogramKey =
  | "activity"
  | "clipboard"
  | "hello"
  | "hide"
  | "imageconvert"
  | "imagecrop"
  | "imageresize"
  | "imagewatermark"
  | "imageworkspace"
  | "json"
  | "layers"
  | "note"
  | "password"
  | "pin"
  | "qr"
  | "restore"
  | "terminal"
  | "textkit"
  | "timer";

export interface ToolIconAssets {
  /** 可选的透明 PNG；缺省时直接使用 SVG。 */
  png?: string;
  svg: string;
}

export const TOOL_ICON_ASSETS: Record<ToolPictogramKey, ToolIconAssets> = {
  activity: { png: activityPng, svg: activitySvg },
  clipboard: { png: clipboardPng, svg: clipboardSvg },
  hello: { png: helloPng, svg: helloSvg },
  hide: { png: hidePng, svg: hideSvg },
  imageconvert: { svg: imageConvertSvg },
  imagecrop: { svg: imageCropSvg },
  imageresize: { svg: imageResizeSvg },
  imagewatermark: { svg: imageWatermarkSvg },
  imageworkspace: { svg: imageWorkspaceSvg },
  json: { png: jsonPng, svg: jsonSvg },
  layers: { png: systemPng, svg: systemSvg },
  note: { png: notePng, svg: noteSvg },
  password: { png: passwordPng, svg: passwordSvg },
  pin: { png: pinPng, svg: pinSvg },
  qr: { png: qrPng, svg: qrSvg },
  restore: { png: restorePng, svg: restoreSvg },
  terminal: { png: terminalPng, svg: terminalSvg },
  textkit: { png: textKitPng, svg: textKitSvg },
  timer: { png: timerPng, svg: timerSvg },
};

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
  "image-toolkit": "imageworkspace",
  qrcode: "qr",
  "password-gen": "password",
  note: "note",
  sysinfo: "activity",
  "system-info": "activity",
  "clipboard-history": "clipboard",
  "text-kit": "textkit",
  system: "layers",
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
  "image-toolkit:workspace": "imageworkspace",
  "image-toolkit:convert-images": "imageconvert",
  "image-toolkit:resize-images": "imageresize",
  "image-toolkit:crop-images": "imagecrop",
  "image-toolkit:watermark-images": "imagewatermark",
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
  if (label.includes("置顶")) return "pin";
  if (label.includes("隐藏窗口")) return "hide";
  if (label.includes("唤回")) return "restore";
  return null;
}
