import { computed, shallowRef, watch } from "vue";
import { api } from "../api";
import type {
  FlutterProject,
  PackagerStore,
  SessionSnapshot,
  SourcePage,
} from "../types";

interface DebugFrame {
  id: number;
  name: string;
  line?: number;
  column?: number;
  source?: { name?: string; path?: string };
}

interface DebugScope {
  name: string;
  variablesReference: number;
  expensive?: boolean;
}

interface DebugVariable {
  name: string;
  value: string;
  type?: string;
  variablesReference?: number;
}

interface Options {
  store: PackagerStore;
  getProject: () => FlutterProject | null;
  getSession: () => SessionSnapshot | null;
  request: (
    command: string,
    args?: Record<string, unknown>,
  ) => Promise<unknown | null>;
}

function bodyOf(response: unknown): Record<string, unknown> {
  if (!response || typeof response !== "object") return {};
  const body = (response as { body?: unknown }).body;
  return body && typeof body === "object" ? (body as Record<string, unknown>) : {};
}

export function useFlutterDebugger(options: Options) {
  const frames = shallowRef<DebugFrame[]>([]);
  const selectedFrame = shallowRef<DebugFrame | null>(null);
  const scopes = shallowRef<DebugScope[]>([]);
  const variables = shallowRef<DebugVariable[]>([]);
  const evaluation = shallowRef<DebugVariable | null>(null);
  const loading = shallowRef(false);
  const error = shallowRef("");
  const source = shallowRef<SourcePage | null>(null);
  const breakpoints = computed(() => {
    const project = options.getProject();
    return project ? (options.store.breakpointsByProject[project.path] ?? {}) : {};
  });

  const paused = computed(() => options.getSession()?.state === "paused");

  async function refreshStack() {
    const session = options.getSession();
    const threadId = session?.threads[0]?.id;
    if (session?.state !== "paused" || !threadId) {
      frames.value = [];
      selectedFrame.value = null;
      scopes.value = [];
      variables.value = [];
      return;
    }
    loading.value = true;
    error.value = "";
    try {
      const response = await options.request("stackTrace", {
        threadId,
        startFrame: 0,
        levels: 20,
      });
      const body = bodyOf(response);
      frames.value = Array.isArray(body.stackFrames)
        ? (body.stackFrames as DebugFrame[])
        : [];
      if (frames.value[0]) await selectFrame(frames.value[0]);
    } catch (cause) {
      error.value = cause instanceof Error ? cause.message : String(cause);
    } finally {
      loading.value = false;
    }
  }

  async function selectFrame(frame: DebugFrame) {
    selectedFrame.value = frame;
    scopes.value = [];
    variables.value = [];
    const response = await options.request("scopes", { frameId: frame.id });
    const body = bodyOf(response);
    scopes.value = Array.isArray(body.scopes) ? (body.scopes as DebugScope[]) : [];
    if (scopes.value[0]) await loadVariables(scopes.value[0].variablesReference);
    await loadSource(frame);
  }

  async function loadSource(frame: DebugFrame) {
    const session = options.getSession();
    const path = frame.source?.path;
    if (!session || !path || path.startsWith("package:") || path.startsWith("dart:")) {
      source.value = null;
      return;
    }
    try {
      source.value = await api.readSource({
        projectPath: session.projectPath,
        sdkPath: session.sdkPath,
        path,
        line: frame.line ?? 1,
        context: 80,
      });
    } catch (cause) {
      source.value = null;
      error.value = cause instanceof Error ? cause.message : String(cause);
    }
  }

  async function loadVariables(reference: number) {
    if (!reference) return;
    const response = await options.request("variables", {
      variablesReference: reference,
    });
    const body = bodyOf(response);
    variables.value = Array.isArray(body.variables)
      ? (body.variables as DebugVariable[])
      : [];
  }

  async function evaluate(expression: string) {
    const session = options.getSession();
    const threadId = session?.threads[0]?.id;
    if (!expression.trim() || !threadId) return null;
    const response = await options.request("evaluate", {
      expression: expression.trim(),
      frameId: selectedFrame.value?.id,
      context: "watch",
    });
    const body = bodyOf(response);
    evaluation.value = {
      name: expression.trim(),
      value: String(body.result ?? ""),
      type: typeof body.type === "string" ? body.type : undefined,
      variablesReference:
        typeof body.variablesReference === "number"
          ? body.variablesReference
          : undefined,
    };
    return evaluation.value;
  }

  async function toggleBreakpoint(line: number) {
    if (!source.value) return;
    const project = options.getProject();
    if (!project) return;
    const path = source.value.path;
    const current = breakpoints.value[path] ?? [];
    const next = current.includes(line)
      ? current.filter((value) => value !== line)
      : [...current, line].sort((left, right) => left - right);
    const response = await options.request("setBreakpoints", {
      source: { path },
      breakpoints: next.map((value) => ({ line: value })),
    });
    if (response) {
      options.store.breakpointsByProject[project.path] = {
        ...breakpoints.value,
        [path]: next,
      };
    }
  }

  async function applySavedBreakpoints() {
    const project = options.getProject();
    if (!project || options.getSession()?.state !== "running") return;
    const saved = options.store.breakpointsByProject[project.path] ?? {};
    for (const [path, lines] of Object.entries(saved)) {
      if (!lines.length) continue;
      await options.request("setBreakpoints", {
        source: { path },
        breakpoints: lines.map((line) => ({ line })),
      });
    }
  }

  watch(
    () => [
      options.getSession()?.state,
      options.getSession()?.threads[0]?.id ?? 0,
    ] as const,
    ([state], previous) => {
      const previousState = previous?.[0];
      if (state === "paused") {
        void refreshStack();
      } else if (state === "running" && previousState !== "running") {
        void applySavedBreakpoints();
      } else {
        frames.value = [];
        selectedFrame.value = null;
        scopes.value = [];
        variables.value = [];
        source.value = null;
      }
    },
    { immediate: true },
  );

  return {
    frames,
    selectedFrame,
    scopes,
    variables,
    evaluation,
    source,
    breakpoints,
    loading,
    error,
    paused,
    refreshStack,
    selectFrame,
    loadVariables,
    evaluate,
    toggleBreakpoint,
    applySavedBreakpoints,
  };
}
