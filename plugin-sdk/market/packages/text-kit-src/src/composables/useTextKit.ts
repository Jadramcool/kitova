import { computed, nextTick, onBeforeUnmount, shallowRef, watch } from "vue";
import { takeQuickInput, writeClipboard } from "../api";
import {
  ACTION_TRANSFORMS,
  TRANSFORM_BY_ID,
  TRANSFORMS,
  namingVariants,
} from "../lib/transforms";
import type { TransformId } from "../types";

export type NoticeType = "ok" | "err";

export function useTextKit() {
  const activeId = shallowRef<TransformId>("base64-decode");
  const input = shallowRef("");
  const output = shallowRef("");
  const error = shallowRef("");
  const status = shallowRef("等待输入");
  const running = shallowRef(false);
  const notice = shallowRef("");
  const noticeType = shallowRef<NoticeType>("ok");

  const activeTransform = computed(
    () => TRANSFORM_BY_ID.get(activeId.value) ?? TRANSFORMS[0],
  );
  const canCopy = computed(() => Boolean(output.value) && !error.value && !running.value);
  const inputCount = computed(() => [...input.value].length);
  const outputCount = computed(() => [...output.value].length);
  const namingResults = computed(() => {
    if (activeId.value !== "naming" || !input.value.trim()) return [];
    try {
      return namingVariants(input.value);
    } catch {
      return [];
    }
  });

  let runTimer: number | undefined;
  let noticeTimer: number | undefined;
  let requestSequence = 0;

  function showNotice(message: string, type: NoticeType = "ok") {
    notice.value = message;
    noticeType.value = type;
    window.clearTimeout(noticeTimer);
    noticeTimer = window.setTimeout(() => {
      notice.value = "";
    }, 3200);
  }

  async function run(options: { copy?: boolean; source?: "manual" | "action" } = {}) {
    const sequence = ++requestSequence;
    const transform = activeTransform.value;
    error.value = "";
    running.value = true;

    try {
      if (!transform.generates && !input.value.trim()) {
        output.value = "";
        status.value = "等待输入";
        return false;
      }
      const result = await transform.run(input.value);
      if (sequence !== requestSequence) return false;
      output.value = result;
      status.value = options.source === "action" ? "已从剪贴板转换" : "转换完成";

      if (options.copy && result) {
        await writeClipboard(result);
        status.value = "转换完成，结果已复制";
        showNotice("结果已复制到剪贴板");
      }
      return true;
    } catch (cause) {
      if (sequence !== requestSequence) return false;
      output.value = "";
      error.value = cause instanceof Error ? cause.message : String(cause);
      status.value = "转换失败";
      return false;
    } finally {
      if (sequence === requestSequence) running.value = false;
    }
  }

  function scheduleRun() {
    window.clearTimeout(runTimer);
    if (activeTransform.value.generates) return;
    runTimer = window.setTimeout(() => {
      void run();
    }, 140);
  }

  function select(id: TransformId) {
    activeId.value = id;
    error.value = "";
    if (TRANSFORM_BY_ID.get(id)?.generates) {
      output.value = "";
      void run();
      return;
    }
    if (input.value.trim()) scheduleRun();
    else {
      output.value = "";
      status.value = "等待输入";
    }
  }

  async function copyText(text: string, label = "结果") {
    if (!text) return;
    try {
      await writeClipboard(text);
      status.value = `${label}已复制`;
      showNotice(`已复制${label}`);
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      error.value = message;
      showNotice(message, "err");
    }
  }

  async function copyResult() {
    if (!canCopy.value) return;
    await copyText(output.value);
  }

  function clearAll() {
    input.value = "";
    output.value = "";
    error.value = "";
    status.value = "等待输入";
    if (activeTransform.value.generates) void run();
  }

  async function runAction(featureId: string) {
    const target = ACTION_TRANSFORMS[featureId];
    if (!target) return;
    const transform = TRANSFORM_BY_ID.get(target);
    if (!transform) return;

    activeId.value = target;
    input.value = "";
    output.value = "";
    error.value = "";

    if (transform.generates) {
      const ok = await run({ copy: true, source: "action" });
      if (ok) showNotice("已生成并复制结果");
      return;
    }

    status.value = "请输入或粘贴文本后转换";
  }

  async function loadQuickInput(id: string) {
    try {
      const payload = await takeQuickInput(id);
      const jsonText =
        payload.json !== null && payload.json !== undefined
          ? (JSON.stringify(payload.json, null, 2) ?? "")
          : "";
      const text = payload.text || jsonText;

      if (!text.trim()) {
        input.value = "";
        output.value = "";
        error.value = "";
        status.value = "快捷面板中没有可载入的文本";
        showNotice(status.value, "err");
        return false;
      }

      input.value = text;
      await nextTick();
      window.clearTimeout(runTimer);
      runTimer = undefined;

      const ok = await run();
      if (!ok) {
        status.value = "快捷面板内容转换失败";
        showNotice(error.value || "快捷面板内容转换失败", "err");
        return false;
      }

      status.value = "已载入快捷面板内容并完成转换";
      showNotice("已载入快捷面板内容");
      return true;
    } catch (cause) {
      const message = cause instanceof Error ? cause.message : String(cause);
      error.value = message;
      status.value = "读取快捷面板内容失败";
      showNotice(`读取快捷面板内容失败：${message}`, "err");
      return false;
    }
  }

  watch(input, scheduleRun);

  onBeforeUnmount(() => {
    window.clearTimeout(runTimer);
    window.clearTimeout(noticeTimer);
  });

  return {
    activeId,
    activeTransform,
    canCopy,
    clearAll,
    copyResult,
    copyText,
    error,
    input,
    inputCount,
    loadQuickInput,
    notice,
    noticeType,
    namingResults,
    output,
    outputCount,
    run,
    runAction,
    running,
    select,
    status,
  };
}
