<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import {
  packagingArgs,
  packagingArtifactStem,
  parsePackageVersion,
  resolveEffectiveVersion,
} from "../../lib/model";
import { formatBytes, formatElapsed, formatTaskState } from "../../lib/presentation";
import FlutterSdkPicker from "./FlutterSdkPicker.vue";
import type {
  FlutterSdkInfo,
  FlutterProject,
  InstallerConfig,
  InstallerFile,
  NsisCompressionMode,
  PackageJobPoll,
  PackagingEnvironmentProfile,
  PackagingPlatform,
  RunLine,
  TaskSnapshot,
} from "../../types";

const sdkPath = defineModel<string>("sdkPath", { required: true });
const buildNumberOverride = defineModel<string>("buildNumberOverride", { default: "" });

const props = defineProps<{
  project: FlutterProject;
  sdks: FlutterSdkInfo[];
  addingSdk: boolean;
  config: InstallerConfig;
  activeTask: TaskSnapshot | null;
  lines: RunLine[];
  artifacts: InstallerFile[];
  packaging: boolean;
  packageTask: PackageJobPoll | null;
  packageError: string;
  artifactBusy: boolean;
  artifactBusyPath: string;
  projectVersion: string;
}>();

const emit = defineEmits<{
  addSdk: [];
  generateBuildNumber: [];
  resetBuildNumber: [];
  updateConfig: [patch: Partial<InstallerConfig>];
  packageWindows: [];
  refreshArtifacts: [];
  archiveArtifact: [path: string];
  archiveArtifacts: [paths: string[]];
  deleteArtifact: [path: string];
  cancel: [];
  cancelPackage: [];
  remove: [task: TaskSnapshot];
  reveal: [path: string];
  copyPath: [path: string];
  clearLogs: [];
}>();

const logSearch = shallowRef("");
const pendingDeletePath = shallowRef("");
const consoleEl = useTemplateRef<HTMLElement>("console");

const platforms = computed(() => [
  {
    id: "android" as const,
    label: "Android",
    detail: props.config.androidTarget === "appbundle" ? "AAB" : "APK",
    available: props.project.hasAndroid !== false,
  },
  {
    id: "ios" as const,
    label: "iOS",
    detail: props.config.iosTarget === "ipa" ? "IPA" : "APP",
    available: props.project.hasIos !== false,
  },
  {
    id: "windows" as const,
    label: "Windows",
    detail: props.config.createWindowsInstaller ? "EXE + NSIS" : "Release",
    available: props.project.hasWindows,
  },
]);

const activeTaskRunning = computed(() => Boolean(props.activeTask?.running));
const packageResult = computed(() => props.packageTask?.result ?? null);
const currentArtifact = computed(
  () => packageResult.value?.newest?.path ?? props.activeTask?.artifact ?? null,
);
const currentCommand = computed(
  () => props.packageTask?.command ?? props.activeTask?.command ?? null,
);
const currentElapsedMs = computed(() =>
  props.packageTask
    ? props.packageTask.elapsedMs
    : props.activeTask?.elapsedMs ?? null,
);
const currentExitCode = computed(() =>
  props.packageTask
    ? props.packageTask.exitCode
    : props.activeTask?.exitCode ?? null,
);
const currentError = computed(
  () => props.packageError || props.packageTask?.error || props.activeTask?.error || "",
);
const packagingArtifacts = computed(() =>
  [...props.artifacts].sort((left, right) => right.modifiedMs - left.modifiedMs),
);
const latestArtifact = computed(() => packagingArtifacts.value[0] ?? null);
const artifactSummary = computed(() => {
  if (!latestArtifact.value) return "尚未生成";
  return `${packagingArtifacts.value.length} 个 · 最近 ${latestArtifact.value.kind.toUpperCase()}`;
});
const filteredLines = computed(() => {
  const query = logSearch.value.trim().toLocaleLowerCase();
  if (!query) return props.lines;
  return props.lines.filter((line) => line.text.toLocaleLowerCase().includes(query));
});
const targetLabel = computed(() => {
  if (props.config.platform === "android") {
    return props.config.androidTarget === "appbundle" ? "Android App Bundle" : "Android APK";
  }
  if (props.config.platform === "ios") {
    return props.config.iosTarget === "ipa" ? "iOS IPA" : "iOS App";
  }
  return props.config.createWindowsInstaller ? "Windows Release + NSIS" : "Windows Release";
});
const parsedPubspecVersion = computed(() => parsePackageVersion(props.projectVersion));
const effectiveVersion = computed(() =>
  resolveEffectiveVersion(props.projectVersion, buildNumberOverride.value),
);
const isBuildNumberOverridden = computed(() => Boolean(buildNumberOverride.value.trim()));
const buildNumberInvalid = computed(() => {
  const value = buildNumberOverride.value.trim();
  return Boolean(value && !/^\d+$/.test(value));
});
const artifactPreview = computed(() => {
  if (!props.projectVersion.trim()) return "pubspec.yaml 未声明 version";
  const stem = packagingArtifactStem(props.config, effectiveVersion.value);
  if (props.config.platform === "android") {
    return `${stem}.${props.config.androidTarget === "appbundle" ? "aab" : "apk"}`;
  }
  if (props.config.platform === "ios") {
    return `${stem}.${props.config.iosTarget === "ipa" ? "ipa" : "app"}`;
  }
  return props.config.createWindowsInstaller ? `${stem}.exe` : "Windows Release/";
});
const environmentNames = computed(() => {
  const order = ["prod", "preview", "qa"];
  return Object.keys(props.config.environmentProfiles).sort((left, right) => {
    const leftIndex = order.indexOf(left);
    const rightIndex = order.indexOf(right);
    if (leftIndex >= 0 || rightIndex >= 0) {
      return (leftIndex < 0 ? Number.MAX_SAFE_INTEGER : leftIndex) -
        (rightIndex < 0 ? Number.MAX_SAFE_INTEGER : rightIndex);
    }
    return left.localeCompare(right);
  });
});
const currentEnvironment = computed<PackagingEnvironmentProfile>(
  () =>
    props.config.environmentProfiles[props.config.envName] ?? {
      flavor: "",
      target: "",
      apiBaseUrl: "",
      dartDefines: `ENV=${props.config.envName}`,
    },
);
const environmentArgumentPreview = computed(() => {
  const args = packagingArgs(props.config, effectiveVersion.value);
  const preview: string[] = [];
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--flavor" || arg === "--target" || arg === "--target-platform") {
      preview.push(`${arg} ${args[index + 1] ?? ""}`.trim());
      index += 1;
    } else if (arg === "--no-pub" || arg.startsWith("--dart-define=")) {
      preview.push(arg);
    }
  }
  return preview;
});
const taskTitle = computed(() => {
  if (props.packaging || props.packageTask || props.packageError) {
    return "Windows NSIS 安装包";
  }
  return props.activeTask?.target ?? targetLabel.value;
});
const platformHint = computed(() => {
  if (props.config.platform === "android") {
    return "输出位于 build/app/outputs，可通过构建日志中的 Built 路径定位。";
  }
  if (props.config.platform === "ios") {
    return "iOS 构建要求 macOS、Xcode 与 CocoaPods；Windows 主机只能准备配置，Flutter 会拒绝实际构建。";
  }
  if (props.config.createWindowsInstaller) {
    return `主操作会先构建 Windows Release，成功后自动在 ${props.config.installerOutputDirectory || "installer/out"} 生成 NSIS 安装包。`;
  }
  return "只生成 build/windows/x64/runner/Release，不创建安装程序。";
});

function platformTitle(platform: PackagingPlatform): string {
  if (platform === "android") return "构建 Android APK 或 App Bundle";
  if (platform === "ios") return "构建 iOS App 或 IPA，需要 macOS 与 Xcode";
  return "构建 Windows Release，可选择生成 NSIS";
}

watch(
  () => props.lines.length,
  async () => {
    await nextTick();
    if (consoleEl.value) consoleEl.value.scrollTop = consoleEl.value.scrollHeight;
  },
);

watch(
  () =>
    props.artifacts
      .map((artifact) => artifact.path)
      .sort()
      .join("|"),
  () => {
    if (
      pendingDeletePath.value &&
      !props.artifacts.some((artifact) => artifact.path === pendingDeletePath.value)
    ) {
      pendingDeletePath.value = "";
    }
  },
);

function selectPlatform(platform: PackagingPlatform): void {
  const current = platforms.value.find((item) => item.id === platform);
  if (current && !current.available) return;
  emit("updateConfig", { platform });
}

function archiveAllArtifacts(): void {
  emit(
    "archiveArtifacts",
    packagingArtifacts.value.map((artifact) => artifact.path),
  );
}

function confirmDelete(path: string): void {
  pendingDeletePath.value = "";
  emit("deleteArtifact", path);
}

function updateEnvironment(patch: Partial<PackagingEnvironmentProfile>): void {
  emit("updateConfig", {
    environmentProfiles: {
      ...props.config.environmentProfiles,
      [props.config.envName]: {
        ...currentEnvironment.value,
        ...patch,
      },
    },
  });
}

</script>

<template>
  <section class="packaging-workspace">
    <nav class="platform-tabs" role="tablist" aria-label="打包平台">
      <button
        v-for="platform in platforms"
        :key="platform.id"
        type="button"
        role="tab"
        :aria-selected="config.platform === platform.id"
        :aria-disabled="!platform.available"
        :class="{ active: config.platform === platform.id, disabled: !platform.available }"
        :title="
          platform.available
            ? platformTitle(platform.id)
            : `当前工程未包含 ${platform.label} 平台目录`
        "
        @click="selectPlatform(platform.id)"
      >
        <span class="platform-copy">
          <strong>{{ platform.label }}</strong>
          <small>{{ platform.available ? platform.detail : "工程未包含" }}</small>
        </span>
      </button>
    </nav>

    <div class="packaging-grid">
      <section class="config-panel">
        <header class="panel-head">
          <div>
            <strong>{{ targetLabel }}</strong>
            <span>{{ project.name }} · {{ effectiveVersion || project.version }}</span>
          </div>
          <span v-if="isBuildNumberOverridden" class="state-pill">临时构建号</span>
        </header>

        <div class="config-scroll">
          <div class="field-grid common-fields">
            <label class="field">
              <span>版本名 · pubspec.yaml</span>
              <input
                :value="projectVersion ? parsedPubspecVersion.buildName : '未声明'"
                readonly
              />
              <small>仅读取 pubspec.yaml；本次构建使用 {{ effectiveVersion || "未声明" }}</small>
            </label>
            <div class="field build-number-field">
              <span>构建号（buildNumber · 非持久）</span>
              <div class="build-number-row">
                <input
                  :value="buildNumberOverride"
                  inputmode="numeric"
                  :class="{ invalid: buildNumberInvalid }"
                  :placeholder="parsedPubspecVersion.buildNumber || '留空沿用 pubspec'"
                  aria-label="临时构建号"
                  @input="buildNumberOverride = ($event.target as HTMLInputElement).value"
                />
                <button
                  type="button"
                  class="compact-btn"
                  title="按 YYMMDDHH 一键生成构建号（例如 26121920）"
                  @click="emit('generateBuildNumber')"
                >
                  生成
                </button>
                <button
                  v-if="isBuildNumberOverridden"
                  type="button"
                  class="compact-btn"
                  title="恢复 pubspec.yaml 原始构建号"
                  @click="emit('resetBuildNumber')"
                >
                  重置
                </button>
              </div>
              <small v-if="buildNumberInvalid" class="field-error">
                构建号只能包含纯数字
              </small>
              <small v-else>
                仅本次打包生效，不修改 pubspec.yaml（一键格式：YYMMDDHH）
              </small>
            </div>
            <label class="field">
              <span>应用显示名</span>
              <input
                :value="config.appName"
                maxlength="80"
                placeholder="魔方管家"
                @input="emit('updateConfig', { appName: ($event.target as HTMLInputElement).value })"
              />
            </label>
            <label class="field">
              <span>环境标签</span>
              <select
                :value="config.envName"
                @change="emit('updateConfig', { envName: ($event.target as HTMLSelectElement).value })"
              >
                <option v-for="environment in environmentNames" :key="environment" :value="environment">
                  {{ environment }}
                </option>
              </select>
            </label>
            <FlutterSdkPicker
              v-model="sdkPath"
              :sdks="sdks"
              :adding="addingSdk"
              @add="emit('addSdk')"
            />
          </div>

          <div class="artifact-preview">
            <span>交付文件名</span>
            <code>{{ artifactPreview }}</code>
          </div>

          <section class="environment-section">
            <header>
              <strong>{{ config.envName }} 环境配置</strong>
              <span>切换环境会更新实际 Flutter 参数</span>
            </header>
            <div class="field-grid">
              <label class="field">
                <span>Flavor（可选）</span>
                <input
                  :value="currentEnvironment.flavor"
                  placeholder="preview"
                  @input="updateEnvironment({ flavor: ($event.target as HTMLInputElement).value })"
                />
              </label>
              <label class="field">
                <span>入口文件（可选）</span>
                <input
                  :value="currentEnvironment.target"
                  placeholder="lib/main_preview.dart"
                  @input="updateEnvironment({ target: ($event.target as HTMLInputElement).value })"
                />
              </label>
              <label class="field env-wide-field">
                <span>API Base URL（可选）</span>
                <input
                  :value="currentEnvironment.apiBaseUrl"
                  placeholder="https://preview-api.example.com"
                  @input="updateEnvironment({ apiBaseUrl: ($event.target as HTMLInputElement).value })"
                />
              </label>
              <label class="field env-wide-field">
                <span>额外 Dart Define，每行一个</span>
                <textarea
                  :value="currentEnvironment.dartDefines"
                  rows="3"
                  spellcheck="false"
                  placeholder="ENV=preview&#10;FEATURE_FLAG=true"
                  @input="updateEnvironment({ dartDefines: ($event.target as HTMLTextAreaElement).value })"
                />
              </label>
            </div>
            <div class="environment-command">
              <span>环境参数</span>
              <code>{{ environmentArgumentPreview.join(" ") || "ENV=" + config.envName }}</code>
            </div>
          </section>

          <section class="choice-section">
            <header>
              <strong>{{ config.platform === "windows" ? "Windows 产物" : "打包目标" }}</strong>
              <span>{{ config.platform === "ios" ? "iOS 需在 macOS 构建" : "选择最终交付格式" }}</span>
            </header>

            <div v-if="config.platform === 'android'" class="target-choices">
              <button
                type="button"
                :class="{ active: config.androidTarget === 'apk' }"
                @click="emit('updateConfig', { androidTarget: 'apk' })"
              >
                <strong>APK</strong>
                <span>直接安装 / 侧载分发</span>
              </button>
              <button
                type="button"
                :class="{ active: config.androidTarget === 'appbundle' }"
                @click="emit('updateConfig', { androidTarget: 'appbundle' })"
              >
                <strong>AAB</strong>
                <span>Google Play 上架</span>
              </button>
            </div>

            <div v-else-if="config.platform === 'ios'" class="target-choices">
              <button
                type="button"
                :class="{ active: config.iosTarget === 'ipa' }"
                @click="emit('updateConfig', { iosTarget: 'ipa' })"
              >
                <strong>IPA</strong>
                <span>归档与 TestFlight 分发</span>
              </button>
              <button
                type="button"
                :class="{ active: config.iosTarget === 'ios' }"
                @click="emit('updateConfig', { iosTarget: 'ios' })"
              >
                <strong>APP</strong>
                <span>未归档 iOS App</span>
              </button>
            </div>

            <div v-else class="windows-choice">
              <label class="check-row">
                <input
                  type="checkbox"
                  :checked="config.createWindowsInstaller"
                  @change="
                    emit('updateConfig', {
                      createWindowsInstaller: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />
                <span>
                  <strong>构建完成后生成 NSIS 安装包</strong>
                  <small>
                    {{
                      project.installerKind === "nsis" && project.installerScript
                        ? `复用项目脚本：${project.installerScript}`
                        : "未检测到项目 NSIS 脚本，将使用内置模板（需要 makensis.exe）"
                    }}
                  </small>
                </span>
              </label>
              <button
                v-if="project.releaseDir"
                type="button"
                class="secondary-package-action"
                :disabled="packaging || artifactBusy || activeTaskRunning"
                title="复用现有 Windows Release 产物，不重新执行 Flutter 构建"
                @click="emit('packageWindows')"
              >
                仅复用现有 Release 重打安装包
              </button>
            </div>
          </section>

          <template v-if="config.platform === 'windows' && config.createWindowsInstaller">
            <section class="choice-section nsis-section">
              <header>
                <strong>NSIS 安装参数</strong>
                <span>按项目保存</span>
              </header>
              <div class="field-grid">
                <label class="field">
                  <span>发布者</span>
                  <input
                    :value="config.publisher"
                    maxlength="120"
                    @input="emit('updateConfig', { publisher: ($event.target as HTMLInputElement).value })"
                  />
                </label>
                <label class="field">
                  <span>安装包输出目录</span>
                  <input
                    :value="config.installerOutputDirectory"
                    placeholder="installer/out"
                    @input="
                      emit('updateConfig', {
                        installerOutputDirectory: ($event.target as HTMLInputElement).value,
                      })
                    "
                  />
                  <small>相对工程目录，且必须位于 installer/ 下；产物会继续出现在打包产物列表</small>
                </label>
                <label class="field">
                  <span>NSIS 压缩档位（内置模板）</span>
                  <select
                    :value="config.windowsNsisCompression ?? 'normal'"
                    @change="
                      emit('updateConfig', {
                        windowsNsisCompression: ($event.target as HTMLSelectElement)
                          .value as NsisCompressionMode,
                      })
                    "
                  >
                    <option value="fast">快速（zlib · 打包最快）</option>
                    <option value="normal">均衡（lzma · 推荐）</option>
                    <option value="solid">极限（solid lzma · 体积最小但最慢）</option>
                  </select>
                </label>
              </div>
            </section>
          </template>

          <section class="choice-section speed-section">
            <header>
              <strong>构建加速</strong>
              <span>按项目保存</span>
            </header>
            <div class="speed-checks">
              <label class="check-row compact-check">
                <input
                  type="checkbox"
                  :checked="Boolean(config.noPub)"
                  @change="
                    emit('updateConfig', {
                      noPub: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />
                <span>
                  <strong>跳过 pub get（--no-pub）</strong>
                  <small>依赖未变更时可节省数秒至十几秒</small>
                </span>
              </label>
              <label v-if="config.platform === 'android'" class="check-row compact-check">
                <input
                  type="checkbox"
                  :checked="Boolean(config.androidArm64Only)"
                  @change="
                    emit('updateConfig', {
                      androidArm64Only: ($event.target as HTMLInputElement).checked,
                    })
                  "
                />
                <span>
                  <strong>仅打包 arm64-v8a</strong>
                  <small>日常真机测试包大幅缩短编译时间与体积</small>
                </span>
              </label>
            </div>
          </section>

          <details class="packaging-advanced">
            <summary>
              <strong>高级构建参数</strong>
              <span>手动 Flutter 参数与构建完成后定位目录</span>
            </summary>
            <div class="field-grid advanced-fields">
              <label class="field args-field">
                <span>Flutter 构建参数，每行一个</span>
                <textarea
                  :value="config.args"
                  rows="3"
                  spellcheck="false"
                  placeholder="--release&#10;--dart-define=API_URL=https://example.com"
                  @input="emit('updateConfig', { args: ($event.target as HTMLTextAreaElement).value })"
                />
              </label>
              <label class="field">
                <span>构建完成后定位目录（可选）</span>
                <input
                  :value="config.outputDirectory"
                  placeholder="相对项目或绝对路径"
                  @input="
                    emit('updateConfig', {
                      outputDirectory: ($event.target as HTMLInputElement).value,
                    })
                  "
                />
              </label>
            </div>
          </details>

          <div class="platform-hint">{{ platformHint }}</div>

          <section class="artifact-history">
            <header>
              <strong>打包产物</strong>
              <span>{{ artifactSummary }}</span>
              <button
                type="button"
                :disabled="packaging"
                title="重新扫描 APK、AAB、IPA 和 NSIS 产物"
                @click="emit('refreshArtifacts')"
              >
                刷新
              </button>
              <button
                type="button"
                :disabled="
                  packaging || artifactBusy || activeTaskRunning || !packagingArtifacts.length
                "
                title="将当前全部打包产物移动到工程内 artifacts-archive 目录"
                @click="archiveAllArtifacts"
              >
                {{ artifactBusy && !artifactBusyPath ? "归档中" : "一键归档" }}
              </button>
            </header>
            <div v-if="!packagingArtifacts.length" class="artifact-empty">
              {{
                activeTaskRunning
                  ? "正在构建，完成后会自动出现在这里"
                  : "尚未生成 APK、AAB、IPA 或 NSIS 安装包"
              }}
            </div>
            <div v-else class="artifact-list">
              <div
                v-for="artifact in packagingArtifacts"
                :key="artifact.path"
                class="artifact-row"
              >
                <span class="artifact-mark">{{ artifact.kind.toUpperCase() }}</span>
                <span class="artifact-copy">
                  <strong :title="artifact.path">{{ artifact.name }}</strong>
                  <small>
                    {{ formatBytes(artifact.size) }} ·
                    {{ new Date(artifact.modifiedMs).toLocaleString() }}
                  </small>
                </span>
                <template v-if="pendingDeletePath === artifact.path">
                  <span class="artifact-confirm-note">永久删除？</span>
                  <button
                    type="button"
                    class="danger"
                    :disabled="artifactBusy"
                    @click="confirmDelete(artifact.path)"
                  >
                    确认
                  </button>
                  <button type="button" @click="pendingDeletePath = ''">取消</button>
                </template>
                <template v-else>
                  <button
                    type="button"
                    title="复制完整文件路径"
                    :disabled="artifactBusy"
                    @click="emit('copyPath', artifact.path)"
                  >
                    复制
                  </button>
                  <button
                    type="button"
                    :disabled="artifactBusy"
                    @click="emit('reveal', artifact.path)"
                  >
                    打开目录
                  </button>
                  <button
                    type="button"
                    title="移动到工程内 artifacts-archive 中的独立归档目录"
                    :disabled="artifactBusy || packaging || activeTaskRunning"
                    @click="emit('archiveArtifact', artifact.path)"
                  >
                    {{ artifactBusyPath === artifact.path ? "归档中" : "归档" }}
                  </button>
                  <button
                    type="button"
                    class="danger"
                    title="永久删除该打包产物"
                    :disabled="artifactBusy || packaging || activeTaskRunning"
                    @click="pendingDeletePath = artifact.path"
                  >
                    删除
                  </button>
                </template>
              </div>
            </div>
          </section>
        </div>
      </section>

      <section class="task-panel">
        <header class="panel-head task-head">
          <div>
            <strong>{{ taskTitle }}</strong>
            <span v-if="packaging">NSIS 安装包生成中</span>
            <span v-else-if="packageTask">{{ taskTitle }} · {{ formatTaskState(packageTask.state) }}</span>
            <span v-else-if="activeTask">{{ taskTitle }} · {{ formatTaskState(activeTask.state) }}</span>
            <span v-else>等待从右上角开始打包</span>
          </div>
          <span
            v-if="packaging"
            class="state-pill running"
          >
            生成 NSIS
          </span>
          <span
            v-else-if="packageTask"
            class="state-pill"
            :class="packageTask.state"
          >
            {{ formatTaskState(packageTask.state) }}
          </span>
          <span
            v-else-if="activeTask"
            class="state-pill"
            :class="activeTask.state"
          >
            {{ formatTaskState(activeTask.state) }}
          </span>
          <span v-if="currentElapsedMs !== null">{{ formatElapsed(currentElapsedMs) }}</span>
          <button v-if="packaging" type="button" class="danger" @click="emit('cancelPackage')">
            停止
          </button>
          <button v-else-if="activeTaskRunning" type="button" class="danger" @click="emit('cancel')">
            停止
          </button>
          <button
            v-else-if="activeTask"
            type="button"
            @click="emit('remove', activeTask)"
          >
            移除
          </button>
        </header>

        <div v-if="activeTask || packageTask" class="task-meta">
          <code :title="currentCommand ?? ''">{{ currentCommand }}</code>
          <span v-if="activeTask?.sdkVersion">SDK {{ activeTask.sdkVersion }}</span>
          <span v-if="currentExitCode !== null">退出码 {{ currentExitCode }}</span>
        </div>

        <div class="log-toolbar">
          <strong>任务输出</strong>
          <input v-model="logSearch" type="search" placeholder="搜索任务输出" />
          <span>{{ filteredLines.length }} / {{ lines.length }}</span>
          <button type="button" :disabled="!lines.length" @click="emit('clearLogs')">
            清空
          </button>
        </div>

        <div ref="console" class="task-console" aria-live="polite">
          <div v-if="!filteredLines.length" class="console-empty">
            <span>PKG</span>
            <strong>{{ activeTask || packageTask ? "等待构建输出" : "尚未开始打包" }}</strong>
            <p>{{ platformHint }}</p>
          </div>
          <div
            v-for="(line, index) in filteredLines"
            v-else
            :key="index"
            class="console-line"
            :class="line.stream"
          >
            <span class="line-number">{{ index + 1 }}</span>
            <span class="line-text">{{ line.text || " " }}</span>
          </div>
        </div>

        <footer v-if="currentArtifact" class="artifact-line">
          <span>产物</span>
          <code :title="currentArtifact">{{ currentArtifact }}</code>
          <button type="button" @click="emit('reveal', currentArtifact)">打开目录</button>
        </footer>
        <footer v-if="currentError" class="error-line">{{ currentError }}</footer>
      </section>
    </div>
  </section>
</template>

<style scoped>
.packaging-workspace {
  min-width: 0;
  min-height: 0;
  flex: 1;
  display: grid;
  grid-template-rows: auto minmax(0, 1fr);
  gap: 8px;
  overflow: hidden;
}

.platform-tabs {
  min-width: 0;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 6px;
}

.platform-tabs > button {
  min-width: 0;
  min-height: 50px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 6px 10px;
  color: var(--kt-text-muted);
  text-align: left;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
}

.platform-tabs > button:hover:not(.disabled) {
  color: var(--kt-text-dim);
  background: var(--kt-surface-hover);
}

.platform-tabs > button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 34%, var(--kt-border));
}

.platform-tabs > button.disabled {
  cursor: default;
  opacity: 0.44;
}

.platform-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.platform-copy strong {
  color: inherit;
  font-size: var(--kt-fs-sm);
}

.platform-copy small {
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.packaging-grid {
  min-width: 0;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(330px, 0.82fr) minmax(0, 1.18fr);
  gap: 8px;
  overflow: hidden;
}

.config-panel,
.task-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.panel-head {
  min-height: 43px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 10px;
  border-bottom: 1px solid var(--kt-border);
}

.panel-head > div {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 7px;
}

.panel-head strong {
  font-size: var(--kt-fs-sm);
}

.panel-head span {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.state-pill {
  flex: 0 0 auto;
  padding: 1px 6px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-transform: uppercase;
}

.state-pill.running,
.state-pill.starting {
  color: var(--kt-running);
}

.state-pill.succeeded {
  color: var(--kt-success);
}

.state-pill.failed {
  color: var(--kt-danger);
}

.config-scroll {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 9px;
}

.field-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.field {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.field > span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field > small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.field input,
.field select,
.field textarea,
.log-toolbar input {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.field input,
.field select {
  height: 30px;
  padding: 0 8px;
}

.field input[readonly] {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
}

.build-number-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.build-number-row input {
  flex: 1;
  font-family: var(--kt-font-mono);
  font-variant-numeric: tabular-nums;
}

.build-number-row input.invalid {
  border-color: var(--kt-danger);
}

.compact-btn {
  flex: 0 0 auto;
  height: 30px;
  padding: 0 10px;
  color: var(--kt-text);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.compact-btn:hover {
  background: var(--kt-surface-hover);
  border-color: var(--kt-border-strong);
}

.field > small.field-error {
  color: var(--kt-danger);
}

.speed-checks {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.compact-check {
  padding: 7px 8px;
}

.field textarea {
  min-height: 62px;
  resize: vertical;
  padding: 7px 8px;
  font-family: var(--kt-font-mono);
  line-height: 1.5;
}

.choice-section {
  margin-top: 10px;
  padding-top: 9px;
  border-top: 1px solid var(--kt-border);
}

.artifact-preview {
  min-width: 0;
  min-height: 36px;
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 8px;
  padding: 0 9px;
  background: color-mix(in srgb, var(--kt-accent-soft) 54%, var(--kt-surface-2));
  border: 1px solid color-mix(in srgb, var(--kt-accent) 20%, var(--kt-border));
  border-radius: var(--kt-radius-sm);
}

.artifact-preview span {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.artifact-preview code {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.environment-section {
  margin-top: 10px;
  padding-top: 9px;
  border-top: 1px solid var(--kt-border);
}

.environment-section > header {
  min-height: 27px;
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: 5px;
}

.environment-section header strong {
  flex: 0 0 auto;
  font-size: var(--kt-fs-xs);
}

.environment-section header span {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.env-wide-field {
  grid-column: 1 / -1;
}

.environment-command {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 7px;
  padding: 6px 8px;
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-xs);
}

.environment-command span {
  flex: 0 0 auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.environment-command code {
  min-width: 0;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.choice-section > header,
.artifact-history > header {
  min-height: 27px;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  margin-bottom: 5px;
}

.choice-section header strong,
.artifact-history header strong {
  font-size: var(--kt-fs-xs);
}

.choice-section header span,
.artifact-history header span {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.windows-choice {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.secondary-package-action {
  align-self: flex-start;
  min-height: 28px;
  padding: 0 9px;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.secondary-package-action:disabled {
  cursor: default;
  opacity: 0.45;
}

.packaging-advanced {
  margin-top: 10px;
  overflow: hidden;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.packaging-advanced summary {
  min-height: 34px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  color: var(--kt-text-dim);
  cursor: pointer;
  list-style: none;
}

.packaging-advanced summary::-webkit-details-marker {
  display: none;
}

.packaging-advanced summary::after {
  content: "展开";
  margin-left: auto;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.packaging-advanced[open] summary::after {
  content: "收起";
}

.packaging-advanced summary strong {
  font-size: var(--kt-fs-xs);
}

.packaging-advanced summary span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.packaging-advanced .advanced-fields {
  padding: 10px;
  border-top: 1px solid var(--kt-border);
}

.target-choices {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px;
}

.target-choices button {
  min-width: 0;
  min-height: 47px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
  padding: 6px 9px;
  color: var(--kt-text-muted);
  text-align: left;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.target-choices button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 34%, var(--kt-border));
}

.target-choices strong {
  font-size: var(--kt-fs-sm);
}

.target-choices span {
  font-size: var(--kt-fs-xs);
}

.check-row {
  min-height: 50px;
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.check-row input {
  margin-top: 2px;
  accent-color: var(--kt-accent);
}

.check-row span {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.check-row strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.check-row small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.nsis-section .field-grid {
  grid-template-columns: minmax(0, 1fr);
}

.advanced-fields {
  margin-top: 10px;
  padding-top: 9px;
  border-top: 1px solid var(--kt-border);
}

.args-field {
  grid-column: 1 / -1;
}

.platform-hint {
  margin-top: 8px;
  padding: 7px 9px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-2);
  border: 1px dashed var(--kt-border);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.artifact-history {
  margin-top: 10px;
  padding-top: 9px;
  border-top: 1px solid var(--kt-border);
}

.artifact-history header button,
.task-head button,
.artifact-row button,
.artifact-line button,
.log-toolbar button {
  min-height: 27px;
  padding: 0 8px;
  color: var(--kt-text-dim);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.artifact-history header button {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.artifact-history button:disabled {
  cursor: default;
  opacity: 0.42;
}

.artifact-empty {
  min-height: 44px;
  display: grid;
  place-items: center;
  padding: 8px;
  color: var(--kt-text-muted);
  text-align: center;
  background: var(--kt-surface-2);
  border-radius: var(--kt-radius-sm);
  font-size: var(--kt-fs-xs);
}

.artifact-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.artifact-row {
  min-width: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  padding: 6px;
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.artifact-mark {
  padding: 3px 5px;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 4px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.artifact-copy {
  min-width: 0;
  flex: 1 1 180px;
  display: flex;
  flex-direction: column;
}

.artifact-copy strong,
.artifact-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.artifact-copy strong {
  font-size: var(--kt-fs-xs);
}

.artifact-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.artifact-row button.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border));
}

.artifact-confirm-note {
  margin-left: auto;
  color: var(--kt-danger);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.task-head button.danger {
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-color: color-mix(in srgb, var(--kt-danger) 34%, var(--kt-border));
}

.task-meta,
.artifact-line {
  min-height: 31px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  overflow: hidden;
  color: var(--kt-text-muted);
  border-bottom: 1px solid var(--kt-border);
  font-size: var(--kt-fs-xs);
}

.task-meta code,
.artifact-line code {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  color: var(--kt-text-dim);
  font-family: var(--kt-font-mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.log-toolbar {
  min-height: 38px;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 0 9px;
  border-bottom: 1px solid var(--kt-border);
}

.log-toolbar strong {
  font-size: var(--kt-fs-xs);
}

.log-toolbar input {
  width: min(210px, 40%);
  height: 28px;
  margin-left: auto;
  padding: 0 7px;
}

.log-toolbar span {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.task-console {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 6px 0 10px;
  background: color-mix(in srgb, var(--kt-surface-2) 64%, transparent);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.console-empty {
  height: 100%;
  min-height: 150px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 20px;
  color: var(--kt-text-muted);
  text-align: center;
  font-size: var(--kt-fs-sm);
}

.console-empty > span {
  color: var(--kt-accent);
  font-weight: 800;
}

.console-empty p {
  max-width: 430px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.console-line {
  display: grid;
  grid-template-columns: 50px minmax(0, 1fr);
  gap: 7px;
  padding: 1px 10px;
  color: var(--kt-text-dim);
  line-height: 1.5;
}

.console-line.stderr {
  color: var(--kt-danger);
}

.line-number {
  color: var(--kt-text-muted);
  text-align: right;
  user-select: none;
  font-variant-numeric: tabular-nums;
}

.line-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.artifact-line {
  border-top: 1px solid color-mix(in srgb, var(--kt-success) 28%, var(--kt-border));
  border-bottom: 0;
  background: color-mix(in srgb, var(--kt-success) 6%, var(--kt-surface));
}

.artifact-line button {
  color: var(--kt-success);
}

.error-line {
  padding: 7px 10px;
  color: var(--kt-danger);
  background: color-mix(in srgb, var(--kt-danger) 7%, var(--kt-surface));
  border-top: 1px solid color-mix(in srgb, var(--kt-danger) 28%, var(--kt-border));
  font-size: var(--kt-fs-xs);
}

button:focus-visible,
input:focus-visible,
select:focus-visible,
textarea:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

@media (max-width: 1120px) {
  .packaging-grid {
    grid-template-columns: minmax(300px, 0.9fr) minmax(0, 1.1fr);
  }

  .platform-copy small {
    display: none;
  }
}
</style>
