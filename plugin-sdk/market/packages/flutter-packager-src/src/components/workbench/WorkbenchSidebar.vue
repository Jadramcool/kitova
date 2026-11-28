<script setup lang="ts">
import { computed } from "vue";
import type { ProjectOption } from "../../lib/navigation";
import { formatElapsed, formatSessionState, formatTaskState } from "../../lib/presentation";
import type {
  FlutterProject,
  ImportedRootInfo,
  PackagerTab,
  SessionSnapshot,
  TaskSnapshot,
} from "../../types";

const search = defineModel<string>("search", { required: true });

const props = defineProps<{
  roots: ImportedRootInfo[];
  activeRootPath: string;
  activeProjectPath: string;
  projectOptions: ProjectOption[];
  projects: FlutterProject[];
  sessions: SessionSnapshot[];
  activeSessionId: string;
  tasks: TaskSnapshot[];
  activeTaskId: string;
  activeView: PackagerTab;
  scanning: boolean;
}>();

const emit = defineEmits<{
  chooseRoot: [];
  scan: [];
  removeRoot: [path: string];
  selectRoot: [path: string];
  selectProject: [path: string];
  selectSession: [session: SessionSnapshot];
  selectTask: [task: TaskSnapshot];
  openView: [view: PackagerTab];
}>();

interface ToolItem {
  id: PackagerTab;
  label: string;
  mark: string;
}

const tools: ToolItem[] = [
  { id: "run", label: "运行与调试", mark: "RUN" },
  { id: "tests", label: "测试", mark: "TST" },
  { id: "installer", label: "打包", mark: "PKG" },
  { id: "git", label: "Git", mark: "GIT" },
  { id: "commands", label: "自定义命令", mark: "CMD" },
];

function pathKey(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLocaleLowerCase();
}

function isWithin(path: string, rootPath: string): boolean {
  const candidate = pathKey(path);
  const root = pathKey(rootPath);
  return Boolean(root) && (candidate === root || candidate.startsWith(`${root}/`));
}

function projectLeaf(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

function mark(name: string): string {
  return name.trim().slice(0, 2).toLocaleUpperCase() || "FL";
}

function kindLabel(kind: FlutterProject["kind"] | null): string {
  if (kind === "workspace") return "工作区";
  if (kind === "library") return "库";
  if (kind === "app") return "应用";
  return "待读取";
}

const visibleRoots = computed(() => {
  const query = search.value.trim().toLocaleLowerCase();
  if (!query) return props.roots;
  return props.roots.filter((root) => root.searchText.toLocaleLowerCase().includes(query));
});

const activeProject = computed(
  () =>
    props.projects.find(
      (project) => pathKey(project.path) === pathKey(props.activeProjectPath),
    ) ?? null,
);

const childProjects = computed(() =>
  props.projectOptions
    .filter((option) => pathKey(option.path) !== pathKey(props.activeRootPath))
    .map((option) => {
      const metadata = props.projects.find(
        (project) => pathKey(project.path) === pathKey(option.path),
      );
      return {
        ...option,
        branch: metadata?.git.isRepo ? metadata.git.branch || "detached" : "",
      };
    }),
);

const visibleSessions = computed(() => {
  if (!props.activeRootPath) return [];
  const projectPath = props.activeProjectPath || props.activeRootPath;
  return props.sessions.filter(
    (session) =>
      pathKey(session.projectPath) === pathKey(projectPath) ||
      (!props.activeProjectPath && isWithin(session.projectPath, props.activeRootPath)),
  );
});

const recentTasks = computed(() => props.tasks.slice(0, 7));

const activeCount = computed(
  () =>
    props.sessions.filter((session) =>
      ["preparing", "starting", "running", "paused", "stopping"].includes(session.state),
    ).length + props.tasks.filter((task) => task.running).length,
);

function openTool(view: PackagerTab): void {
  emit("openView", view);
}
</script>

<template>
  <aside class="workbench-sidebar" aria-label="Flutter 工作台导航">
    <header class="sidebar-head">
      <div class="brand">
        <span class="brand-mark" aria-hidden="true">FLT</span>
        <span class="brand-copy">
          <strong>Flutter</strong>
          <small>调试工作台</small>
        </span>
      </div>
      <button
        type="button"
        class="import-action"
        :disabled="scanning"
        title="导入 Flutter 项目或工作区"
        @click="emit('chooseRoot')"
      >
        导入
      </button>
    </header>

    <label class="search-field">
      <span class="search-mark" aria-hidden="true">⌕</span>
      <input
        v-model="search"
        type="search"
        aria-label="搜索项目"
        placeholder="搜索项目或路径"
      />
      <button
        type="button"
        :disabled="scanning || !roots.length"
        title="刷新全部已导入项目"
        @click="emit('scan')"
      >
        {{ scanning ? "读取中" : "刷新" }}
      </button>
    </label>

    <div class="sidebar-scroll">
      <section class="nav-section projects-section">
        <header class="section-head">
          <strong>项目</strong>
          <span>{{ roots.length }}</span>
        </header>

        <div v-if="!roots.length" class="sidebar-empty">
          <span aria-hidden="true">FLT</span>
          <strong>{{ scanning ? "正在读取项目" : "尚未导入项目" }}</strong>
          <p>导入单个 Flutter 应用，或多应用工作区。</p>
          <button type="button" :disabled="scanning" @click="emit('chooseRoot')">
            选择项目文件夹
          </button>
        </div>

        <div v-else-if="!visibleRoots.length" class="search-empty">没有匹配的项目</div>

        <div v-else class="project-tree">
          <div
            v-for="root in visibleRoots"
            :key="root.path"
            class="project-root"
            :class="{ active: pathKey(root.path) === pathKey(activeRootPath) }"
          >
            <div class="root-row">
              <button
                type="button"
                class="root-button"
                :title="root.path"
                :aria-current="pathKey(root.path) === pathKey(activeRootPath) ? 'true' : undefined"
                @click="emit('selectRoot', root.path)"
              >
                <span class="root-mark" aria-hidden="true">{{ mark(root.name) }}</span>
                <span class="root-copy">
                  <strong>{{ root.name }}</strong>
                  <small>{{ kindLabel(root.kind) }} · {{ root.childCount }} 个子工程</small>
                </span>
                <span class="root-status" :class="root.status" :title="root.error">
                  {{ root.status === "ready" ? "就绪" : root.status === "error" ? "失败" : "待读" }}
                </span>
              </button>
              <button
                type="button"
                class="remove-action"
                title="从工作台移除，不会删除磁盘文件"
                :aria-label="`移除项目 ${root.name}`"
                @click.stop="emit('removeRoot', root.path)"
              >
                移除
              </button>
            </div>

            <div
              v-if="pathKey(root.path) === pathKey(activeRootPath) && childProjects.length"
              class="child-projects"
            >
              <button
                v-for="project in childProjects"
                :key="project.path"
                type="button"
                class="child-project"
                :class="{ active: pathKey(project.path) === pathKey(activeProjectPath) }"
                :title="project.path"
                :aria-current="
                  pathKey(project.path) === pathKey(activeProjectPath) ? 'page' : undefined
                "
                @click="emit('selectProject', project.path)"
              >
                <span class="child-kind">{{ project.kind === "app" ? "APP" : "LIB" }}</span>
                <span class="child-name">{{ project.label }}</span>
                <span v-if="project.branch" class="child-branch">
                  {{ project.branch }}
                </span>
              </button>
            </div>
          </div>
        </div>
      </section>

      <section v-if="activeProject" class="nav-section context-section">
        <header class="section-head">
          <strong>会话</strong>
          <span>{{ visibleSessions.length }}</span>
          <button type="button" title="打开当前项目配置" @click="emit('openView', 'project')">
            配置
          </button>
        </header>
        <div v-if="!visibleSessions.length" class="section-empty">
          启动项目后，会话会保留在这里
        </div>
        <div v-else class="context-list">
          <button
            v-for="session in visibleSessions"
            :key="session.sessionId"
            type="button"
            class="context-row"
            :class="{ active: session.sessionId === activeSessionId && activeView === 'run' }"
            @click="emit('selectSession', session)"
          >
            <span class="state-dot" :class="session.state" aria-hidden="true" />
            <span class="context-copy">
              <strong>{{ session.mode }} · {{ session.environmentName || "默认" }} · {{ session.deviceId }}</strong>
              <small>{{ formatSessionState(session.state, session.state) }} · {{ formatElapsed(session.elapsedMs) }}</small>
            </span>
          </button>
        </div>
      </section>

      <section v-if="activeProject" class="nav-section task-section">
        <header class="section-head">
          <strong>后台任务</strong>
          <span>{{ tasks.length }}</span>
          <button type="button" title="新建构建任务" @click="emit('openView', 'build')">
            新建
          </button>
        </header>
        <div v-if="!recentTasks.length" class="section-empty">
          构建与命令任务会在后台继续运行
        </div>
        <div v-else class="context-list">
          <button
            v-for="task in recentTasks"
            :key="task.id"
            type="button"
            class="context-row"
            :class="{ active: task.id === activeTaskId && activeView === 'build' }"
            :title="task.command ?? task.projectPath"
            @click="emit('selectTask', task)"
          >
            <span class="state-dot" :class="task.state" aria-hidden="true" />
            <span class="context-copy">
              <strong>{{ task.target ?? task.kind }} · {{ projectLeaf(task.projectPath) }}</strong>
              <small>{{ formatTaskState(task.state, task.state) }} · {{ formatElapsed(task.elapsedMs) }}</small>
            </span>
          </button>
        </div>
      </section>

    </div>

    <section v-if="activeProject" class="nav-section tools-section">
      <header class="section-head">
        <strong>工具</strong>
        <span v-if="activeCount">{{ activeCount }} 运行中</span>
      </header>
      <nav class="tool-list" aria-label="工程工具">
        <button
          v-for="tool in tools"
          :key="tool.id"
          type="button"
          :class="{ active: activeView === tool.id }"
          :aria-current="activeView === tool.id ? 'page' : undefined"
          @click="openTool(tool.id)"
        >
          <span class="tool-mark" aria-hidden="true">{{ tool.mark }}</span>
          <span>{{ tool.label }}</span>
          <span v-if="tool.id === 'installer' && activeProject.installers.length" class="tool-count">
            {{ activeProject.installers.length }}
          </span>
        </button>
      </nav>
    </section>
  </aside>
</template>

<style scoped>
.workbench-sidebar {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  color: var(--kt-text);
  background: var(--kt-side-bg);
  border: 1px solid var(--kt-side-border);
  border-radius: var(--kt-radius-lg);
}

.sidebar-head {
  min-height: 48px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 8px 0 11px;
  border-bottom: 1px solid var(--kt-border);
}

.brand {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
}

.brand-mark {
  width: 31px;
  height: 31px;
  display: grid;
  flex: 0 0 31px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  border-radius: 7px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 750;
}

.brand-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  line-height: 1.2;
}

.brand-copy strong {
  font-size: var(--kt-fs-sm);
}

.brand-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.import-action,
.search-field button,
.section-head button {
  flex: 0 0 auto;
  min-height: 27px;
  padding: 0 7px;
  white-space: nowrap;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.import-action {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px solid var(--kt-border);
  font-weight: 650;
}

.import-action:hover:not(:disabled),
.search-field button:hover:not(:disabled),
.section-head button:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
}

.search-field {
  min-height: 35px;
  display: flex;
  align-items: center;
  gap: 5px;
  margin: 8px 8px 0;
  padding: 0 4px 0 8px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-sm);
}

.search-mark {
  flex: 0 0 auto;
  font-size: var(--kt-fs-sm);
}

.search-field input {
  min-width: 0;
  flex: 1;
  color: var(--kt-text);
  background: transparent;
  border: 0;
  outline: 0;
  font-size: var(--kt-fs-sm);
}

.sidebar-scroll {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 7px 6px 6px;
  scrollbar-gutter: stable;
  scrollbar-width: thin;
  overscroll-behavior-y: contain;
}

.sidebar-scroll::-webkit-scrollbar {
  width: 5px;
}

.sidebar-scroll::-webkit-scrollbar-thumb {
  background: var(--kt-border-strong);
  border-radius: 999px;
}

.nav-section {
  min-width: 0;
  padding: 2px 0 7px;
}

.nav-section + .nav-section {
  margin-top: 4px;
  padding-top: 8px;
  border-top: 1px solid var(--kt-border);
}

.tools-section {
  flex: 0 0 auto;
  margin: 0 6px;
  padding: 7px 0 9px;
  border-top: 1px solid var(--kt-border);
}

.section-head {
  min-height: 29px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 5px;
}

.section-head strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-xs);
  font-weight: 650;
}

.section-head > span {
  min-width: 0;
  flex: 1;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.project-tree {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.project-root {
  min-width: 0;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-sm);
}

.project-root.active {
  background: color-mix(in srgb, var(--kt-surface-hover) 72%, transparent);
  border-color: var(--kt-border);
}

.root-row {
  position: relative;
  min-width: 0;
  display: flex;
  align-items: center;
}

.root-button {
  width: 100%;
  min-width: 0;
  min-height: 45px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 42px 5px 6px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 0;
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
}

.root-button:hover {
  background: var(--kt-surface-hover);
}

.root-mark {
  width: 29px;
  height: 29px;
  display: grid;
  flex: 0 0 29px;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: 6px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.root-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.root-copy strong,
.root-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.root-copy strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.root-copy small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.root-status {
  position: absolute;
  right: 7px;
  top: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.root-status.ready {
  color: var(--kt-success);
}

.root-status.error {
  color: var(--kt-danger);
}

.remove-action {
  position: absolute;
  right: 5px;
  bottom: 5px;
  padding: 1px 4px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border: 1px solid transparent;
  border-radius: 3px;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
  opacity: 0;
}

.project-root:hover .remove-action,
.remove-action:focus-visible {
  opacity: 1;
}

.remove-action:hover {
  color: var(--kt-danger);
  border-color: var(--kt-border);
}

.child-projects {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 2px 4px 5px 21px;
}

.child-project {
  width: 100%;
  min-width: 0;
  min-height: 30px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 6px;
  color: var(--kt-text-muted);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.child-project:hover {
  color: var(--kt-text-dim);
  background: var(--kt-surface-hover);
}

.child-project.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.child-kind {
  flex: 0 0 auto;
  padding: 0 3px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: 3px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.child-project.active .child-kind {
  color: var(--kt-accent);
}

.child-name {
  min-width: 0;
  flex: 1;
  overflow: hidden;
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.child-branch {
  max-width: 72px;
  overflow: hidden;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.context-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.context-row {
  width: 100%;
  min-width: 0;
  min-height: 39px;
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 7px;
  color: var(--kt-text-dim);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
}

.context-row:hover {
  background: var(--kt-surface-hover);
}

.context-row.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: color-mix(in srgb, var(--kt-accent) 28%, var(--kt-border));
}

.state-dot {
  width: 7px;
  height: 7px;
  flex: 0 0 7px;
  background: var(--kt-text-muted);
  border-radius: 50%;
}

.state-dot.running,
.state-dot.starting,
.state-dot.preparing {
  background: var(--kt-running);
}

.state-dot.paused {
  background: var(--kt-warning);
}

.state-dot.succeeded,
.state-dot.ended {
  background: var(--kt-success);
}

.state-dot.failed {
  background: var(--kt-danger);
}

.context-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.context-copy strong,
.context-copy small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.context-copy strong {
  color: inherit;
  font-size: var(--kt-fs-xs);
  font-weight: 600;
}

.context-copy small {
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.tool-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.tool-list button {
  width: 100%;
  min-width: 0;
  min-height: 32px;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 6px;
  color: var(--kt-text-muted);
  text-align: left;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--kt-radius-xs);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.tool-list button:hover {
  color: var(--kt-text-dim);
  background: var(--kt-surface-hover);
}

.tool-list button.active {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-border);
}

.tool-mark {
  width: 25px;
  flex: 0 0 25px;
  color: inherit;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-weight: 700;
}

.tool-count {
  margin-left: auto;
  padding: 0 4px;
  color: var(--kt-text-muted);
  background: var(--kt-surface);
  border-radius: 999px;
  font-family: var(--kt-font-mono);
}

.sidebar-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 24px 10px;
  color: var(--kt-text-muted);
  text-align: center;
}

.sidebar-empty > span {
  width: 42px;
  height: 36px;
  display: grid;
  place-items: center;
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border: 1px dashed var(--kt-border);
  border-radius: 8px;
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.sidebar-empty strong {
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.sidebar-empty p {
  max-width: 190px;
  margin: 0;
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.sidebar-empty button {
  min-height: 28px;
  padding: 0 8px;
  color: var(--kt-accent-fg);
  background: var(--kt-accent);
  border: 1px solid var(--kt-accent);
  border-radius: var(--kt-radius-sm);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.section-empty,
.search-empty {
  padding: 8px 7px 10px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.search-empty {
  text-align: center;
}

button:focus-visible,
input:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 1px;
}

button:disabled {
  cursor: default;
  opacity: 0.45;
}
</style>
