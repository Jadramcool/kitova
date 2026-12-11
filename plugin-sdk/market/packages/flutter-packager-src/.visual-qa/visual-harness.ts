import { createApp, defineComponent, h, ref, type ComponentPublicInstance } from "vue";
import "@host/styles/tokens.css";
import "@host/styles/base.css";
import AdbRemoteDrawer from "../src/components/workbench/AdbRemoteDrawer.vue";
import PackagingWorkspace from "../src/components/workbench/PackagingWorkspace.vue";
import ProjectWorkspace from "../src/components/workbench/ProjectWorkspace.vue";
import WorkbenchSidebar from "../src/components/workbench/WorkbenchSidebar.vue";
import WorkflowBar from "../src/components/workbench/WorkflowBar.vue";
import { defaultInstallerConfig, defaultPackagingEnvironments } from "../src/lib/model";
import type {
  AdbStatusResponse,
  FlutterDevice,
  FlutterProject,
  ImportedRootInfo,
  RunMode,
} from "../src/types";

const params = new URLSearchParams(window.location.search);
document.documentElement.dataset.theme = params.get("theme") === "dark" ? "dark" : "light";
const canvasWidth = Number(params.get("width") || "1360");
const canvasHeight = Number(params.get("height") || "860");
const fluid = params.get("fluid") === "1";
const view = params.get("view") || "debug";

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

const adbStatus: AdbStatusResponse = {
  available: true,
  adbPath: "C:\\Users\\demo\\AppData\\Local\\Android\\Sdk\\platform-tools\\adb.exe",
  version: "36.0.0-13206524",
  devices: [
    {
      serial: "192.168.1.32:40283",
      state: "device",
      model: "PJZ110",
      product: "PJZ110",
      device: "OP5D0DL1",
      transportId: "2",
      network: true,
    },
    {
      serial: "R58M123456",
      state: "unauthorized",
      model: "SM_G9730",
      product: "beyond1",
      device: "beyond1",
      transportId: "1",
      network: false,
    },
  ],
  mdnsServices: [
    {
      name: "adb-43011FDH2002J5-Abc",
      serviceType: "_adb-tls-connect._tcp",
      kind: "connect",
      address: "192.168.1.32:40283",
    },
    {
      name: "adb-43011FDH2002J5-Xyz",
      serviceType: "_adb-tls-pairing._tcp",
      kind: "pairing",
      address: "192.168.1.32:37741",
    },
  ],
  error: null,
};

const qrSession = {
  sessionId: "visual-qr-session",
  serviceName: "kitova-visual1234",
  qrSvg:
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges"><rect width="29" height="29" fill="#ffffff"/><path d="M4 4h7v7H4zM18 4h7v7h-7zM4 18h7v7H4zM14 12h3v3h-3zM18 14h3v3h-3zM22 18h3v3h-3zM14 20h3v3h-3zM18 22h3v3h-3z" fill="#000000"/></svg>',
  expiresAtMs: Date.now() + 120000,
};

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

const rootInfo: ImportedRootInfo = {
  path: "D:\\work\\lark-flutter-clerk-platform",
  name: "lark-flutter-clerk-platform",
  kind: "workspace",
  childCount: 2,
  status: "ready",
  error: "",
  searchText: "lark-flutter-clerk-platform app_pos app_kds",
};

const projectOptions = [
  { path: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_pos", label: "app_pos", kind: "app" as const },
  { path: "D:\\work\\lark-flutter-clerk-platform\\apps\\app_kds", label: "app_kds", kind: "app" as const },
];

const workflow = view === "package" ? "package" : "debug";
const primaryAction =
  view === "package"
    ? { label: "开始打包", title: "构建 Windows Release" }
    : { label: "开始调试", title: "启动 Flutter 调试会话" };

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

const content =
  view === "adb"
    ? h(AdbRemoteDrawer as unknown as new () => ComponentPublicInstance, {
        status: adbStatus,
        busy: false,
        busyAction: "",
        error: "",
        message: "配对并连接成功 · 192.168.1.32:40283",
        output: "Successfully paired to 192.168.1.32:37741\nconnected to 192.168.1.32:40283",
        initialAddress: "192.168.1.32:40283",
        projectName: "app_pos",
        qrSession,
        qrState: "waiting",
        qrService: null,
        onClose: () => undefined,
        onRefresh: () => undefined,
        onPair: () => undefined,
        onConnect: () => undefined,
        onDisconnect: () => undefined,
        onRestart: () => undefined,
        onTcpip: () => undefined,
        onUseDevice: () => undefined,
        onStartQr: () => undefined,
        onCancelQr: () => undefined,
      })
    : view === "package"
    ? h(PackagingWorkspace as unknown as new () => ComponentPublicInstance, {
        project,
        config: defaultInstallerConfig(project),
        sdks: [{ path: "C:/flutter", version: "3.38.3", source: "本地 SDK" }],
        addingSdk: false,
        activeTask: null,
        lines: [],
        artifacts: project.artifacts,
        packaging: false,
        packageTask: null,
        packageError: "",
        artifactBusy: false,
        artifactBusyPath: "",
        sdkPath: "",
        projectVersion: project.version,
        onUpdateConfig: () => undefined,
        onAddSdk: () => undefined,
      })
    : h(ProjectWorkspace as unknown as new () => ComponentPublicInstance, {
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
        adbStatus,
        adbBusy: false,
        adbBusyAction: "",
        adbError: "",
        adbMessage: "配对并连接成功 · 192.168.1.32:40283",
        adbOutput: "Successfully paired",
        adbQrSession: qrSession,
        adbQrState: "waiting",
        adbQrService: null,
      });

const App = defineComponent({
  setup() {
    return () =>
      h(
        "div",
        {
          style: {
            width: fluid ? "100vw" : `${canvasWidth}px`,
            height: fluid ? "100vh" : `${canvasHeight}px`,
            display: "flex",
            flexDirection: "column",
            gap: "8px",
            boxSizing: "border-box",
            padding: "9px",
            overflow: "hidden",
            background: "var(--kt-bg)",
          },
        },
        [
          h(WorkflowBar as unknown as new () => ComponentPublicInstance, {
            activeWorkflow: workflow,
            projectName: "app_pos",
            projectPath: project.path,
            kindLabel: "应用",
            branch: project.git.branch,
            statusLabel: "3 个未提交变更",
            statusTone: "warning",
            primaryAction,
          }),
          h(
            "div",
            {
              style: {
                minWidth: "0",
                minHeight: "0",
                flex: "1",
                display: "grid",
                gridTemplateColumns: "clamp(252px, 18rem, 292px) minmax(0, 1fr)",
                gap: "8px",
                overflow: "hidden",
              },
            },
            [
              h(WorkbenchSidebar as unknown as new () => ComponentPublicInstance, {
                search: "",
                roots: [rootInfo],
                activeRootPath: rootInfo.path,
                activeProjectPath: project.path,
                projectOptions,
                projects: [project],
                sessions: [],
                activeSessionId: "",
                tasks: [],
                activeTaskId: "",
                scanning: false,
                "onUpdate:search": () => undefined,
              }),
              h(
                "main",
                {
                  style: {
                    minWidth: "0",
                    minHeight: "0",
                    display: "flex",
                    overflow: "hidden",
                  },
                },
                [content],
              ),
            ],
          ),
        ],
      );
  },
});

createApp(App).mount("#app");
