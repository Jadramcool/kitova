import { computed, shallowRef } from "vue";
import { api } from "../api";
import type { LauncherQueryError, LauncherResult } from "../types/launcher";

export const LAUNCHER_QUERY_DEBOUNCE_MS = 150;

export interface LauncherResultActionResult {
  ok: boolean;
  message: string;
}

interface LauncherResultsOptions {
  debounceMs?: number;
}

function errorText(cause: unknown, fallback: string) {
  const message = String(cause).trim();
  return message && message !== "undefined" ? message : fallback;
}

function isAbortError(cause: unknown) {
  return (
    (cause instanceof DOMException && cause.name === "AbortError") ||
    (typeof cause === "object" &&
      cause !== null &&
      "name" in cause &&
      (cause as { name?: unknown }).name === "AbortError")
  );
}

/**
 * 快捷面板的实时插件查询状态。
 *
 * - 输入变化先做 150ms debounce；空 query 不发查询并清空本地结果。
 * - 每次输入递增序号并中止上一条请求；即使底层命令晚到，旧响应也不会覆盖新状态。
 * - 查询中保留旧结果用于视觉上下文，但标记为 stale，组件必须禁用激活。
 * - provider 错误与传输错误分开保存；前者不阻塞应用 / 工具搜索。
 */
export function useLauncherResults(options: LauncherResultsOptions = {}) {
  const results = shallowRef<LauncherResult[]>([]);
  const errors = shallowRef<LauncherQueryError[]>([]);
  const loading = shallowRef(false);
  const loaded = shallowRef(false);
  const stale = shallowRef(false);
  const error = shallowRef("");
  const activatingKey = shallowRef("");
  const activeQuery = shallowRef("");

  const debounceMs = Math.max(0, options.debounceMs ?? LAUNCHER_QUERY_DEBOUNCE_MS);
  let debounceTimer: number | undefined;
  let requestSequence = 0;
  let controller: AbortController | null = null;

  const count = computed(() => results.value.length);

  function cancelScheduledQuery() {
    if (debounceTimer === undefined) return;
    window.clearTimeout(debounceTimer);
    debounceTimer = undefined;
  }

  function abortActiveQuery() {
    controller?.abort();
    controller = null;
  }

  function clearLocalState() {
    results.value = [];
    errors.value = [];
    loading.value = false;
    loaded.value = false;
    stale.value = false;
    error.value = "";
    activatingKey.value = "";
    activeQuery.value = "";
  }

  function fail(cause: unknown, fallback: string) {
    error.value = errorText(cause, fallback);
    stale.value = results.value.length > 0;
    loading.value = false;
  }

  /** 取消当前输入并清空宿主与本地结果。 */
  async function clear(): Promise<void> {
    requestSequence += 1;
    cancelScheduledQuery();
    abortActiveQuery();
    clearLocalState();

    try {
      await api.launcherClear();
    } catch (cause) {
      error.value = errorText(cause, "清理插件结果失败");
    }
  }

  /**
   * 提交一次原始输入。不要在这里 trim / lower-case：provider 必须拿到用户
   * 实际输入的内容；空白的判定只用于决定是否发起查询。
   */
  function query(rawQuery: string): void {
    const sequence = ++requestSequence;
    cancelScheduledQuery();
    abortActiveQuery();

    activeQuery.value = rawQuery;
    errors.value = [];
    error.value = "";

    if (!rawQuery.trim()) {
      results.value = [];
      loading.value = false;
      loaded.value = false;
      stale.value = false;
      void api.launcherClear().catch((cause) => {
        if (sequence === requestSequence) {
          error.value = errorText(cause, "清理插件结果失败");
        }
      });
      return;
    }

    loading.value = true;
    stale.value = results.value.length > 0;

    debounceTimer = window.setTimeout(() => {
      debounceTimer = undefined;
      if (sequence !== requestSequence) return;

      const nextController = new AbortController();
      controller = nextController;

      try {
        void api.launcherQuery(rawQuery, nextController.signal).then(
          (response) => {
            if (sequence !== requestSequence) return;
            results.value = response.results;
            errors.value = response.errors;
            loaded.value = true;
            stale.value = false;
            loading.value = false;
            error.value = "";
            if (controller === nextController) controller = null;
          },
          (cause) => {
            if (sequence !== requestSequence || isAbortError(cause)) return;
            fail(cause, "插件结果查询失败");
            if (controller === nextController) controller = null;
          },
        );
      } catch (cause) {
        if (sequence !== requestSequence) return;
        fail(cause, "插件结果查询失败");
        if (controller === nextController) controller = null;
      }
    }, debounceMs);
  }

  /** 只激活当前查询结果中的 key；成功只表示已交回插件，不代表插件完成。 */
  async function activate(result: LauncherResult): Promise<LauncherResultActionResult> {
    if (loading.value || stale.value) {
      return { ok: false, message: "插件结果正在更新，请稍后重试" };
    }
    if (!results.value.some((entry) => entry.key === result.key)) {
      return { ok: false, message: "这条插件结果已失效，请重新搜索" };
    }
    if (activatingKey.value) {
      return { ok: false, message: "插件结果仍在处理中，请稍后重试" };
    }

    activatingKey.value = result.key;
    try {
      await api.launcherActivateResult(result.key);
      return { ok: true, message: `已交给插件处理：${result.title || result.key}` };
    } catch (cause) {
      const message = errorText(cause, "插件结果执行失败");
      error.value = message;
      return { ok: false, message };
    } finally {
      activatingKey.value = "";
    }
  }

  return {
    results,
    errors,
    loading,
    loaded,
    stale,
    error,
    activatingKey,
    activeQuery,
    count,
    query,
    clear,
    activate,
  };
}
