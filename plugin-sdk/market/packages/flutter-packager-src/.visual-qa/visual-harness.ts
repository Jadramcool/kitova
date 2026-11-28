import { createApp, defineComponent, h, ref, type ComponentPublicInstance } from "vue";
import "@host/styles/tokens.css";
import "@host/styles/base.css";
import ProjectWorkspace from "../src/components/workbench/ProjectWorkspace.vue";
import { defaultPackagingEnvironments } from "../src/lib/model";
import type { FlutterDevice, FlutterProject, RunMode } from "../src/types";

const params = new URLSearchParams(window.location.search);
document.documentElement.dataset.theme = params.get("theme") === "dark" ? "dark" : "light";
const canvasWidth = Number(params.get("width") || "1360");
const canvasHeight = Number(params.get("height") || "860");

const project: FlutterProject = {
  path: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_pos",
  kind: "app",
  name: "app_pos",
  version: "0.9.9+26111010",
  description: "POS Flutter App",
  hasAndroid: true,
  hasIos: false,
  hasWindows: true,
  releaseDir: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_pos\\build\\windows\\x64\\runner\\Release",
  exePath: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_pos\\build\\windows\\x64\\runner\\Release\\app_pos.exe",
  installerScript: null,
  installerKind: "nsis",
  installers: [],
  artifacts: [
    {
      path: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_pos\\installer\\out\\app_pos-qa-0.9.9.26111010.exe",
      name: "app_pos-qa-0.9.9.26111010.exe",
      size: 73400320,
      modifiedMs: 1760000000000,
      kind: "nsis",
    },
  ],
  git: { isRepo: true, repoRoot: null, branch: "feature/pos-debug", dirty: 3, lastCommit: "abc1234" },
};

const devices: FlutterDevice[] = [
  {
    id: "windows",
    name: "Windows",
    platform: "windows",
    emulator: false,
    sdk: "Windows",
    isSupported: true,
    capabilities: {},
  },
  {
    id: "chrome",
    name: "Chrome",
    platform: "web",
    emulator: false,
    sdk: "Chrome 142",
    isSupported: true,
    capabilities: {},
  },
];

const environmentProfiles = defaultPackagingEnvironments();
environmentProfiles.preview = {
  flavor: "preview",
  target: "lib/main_preview.dart",
  apiBaseUrl: "https://preview-api.example.com",
  dartDefines: "ENV=preview\nFEATURE_FLAG=true",
};
environmentProfiles.qa = {
  flavor: "qa",
  target: "lib/main_qa.dart",
  apiBaseUrl: "https://qa-api.example.com",
  dartDefines: "ENV=qa\nFEATURE_FLAG=true\nLOG_LEVEL=debug",
};

const mode = ref<RunMode>("debug");
const program = ref("lib/main.dart");
const args = ref("--dart-define=ENV=manual\n--verbose");
const programArgs = ref("--probe");
const request = ref<"launch" | "attach">("launch");
const attachUri = ref("");
const environment = ref("qa");
const autoHotReload = ref(true);
const sdkPath = ref("C:\\flutter");

function modelProps(key: string, value: { value: unknown }) {
  return {
    [key]: value.value,
    [`onUpdate:${key}`]: (next: unknown) => {
      value.value = next;
    },
  };
}

const App = defineComponent({
  setup() {
    return () =>
      h(
        "div",
        {
          style: {
            width: `${canvasWidth}px`,
            height: `${canvasHeight}px`,
            display: "flex",
            boxSizing: "border-box",
            padding: "12px",
            overflow: "hidden",
            background: "var(--kt-bg)",
          },
        },
        [
          h(ProjectWorkspace as unknown as new () => ComponentPublicInstance, {
            ...modelProps("mode", mode),
            ...modelProps("program", program),
            ...modelProps("args", args),
            ...modelProps("programArgs", programArgs),
            ...modelProps("request", request),
            ...modelProps("attachUri", attachUri),
            ...modelProps("environment", environment),
            ...modelProps("autoHotReload", autoHotReload),
            ...modelProps("sdkPath", sdkPath),
            project,
            devices,
            loading: false,
            selectedDeviceId: "windows",
            selectedDevice: devices[0],
            launchImport: null,
            launchImportLoading: false,
            launchImportError: "",
            selectedLaunchConfigId: "",
            environmentProfiles,
            sessionEnv: { TOKEN: "local-dev-token" },
            noDebug: false,
            stopOnEntry: false,
            runViaFlutter: true,
            customTool: "",
          }),
        ],
      );
  },
});

createApp(App).mount("#app");
