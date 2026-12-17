<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import SystemToolShell from "./components/system-tools/SystemToolShell.vue";
import { api } from "./api";
import {
  DEFAULT_TIMER_SETTINGS,
  clockProgress,
  formatClock,
  formatStopwatch,
  nextPomodoroPhase,
  phaseSeconds,
  sanitizeTimerSettings,
  secondsFromParts,
  splitSeconds,
} from "./lib/timer";
import type {
  PomodoroPhase,
  TimerFinishedPayload,
  TimerLap,
  TimerMode,
  TimerSchedule,
  TimerSettings,
} from "./types/timer";
import { EVENTS } from "./types/events";

const MODES: { id: TimerMode; label: string; icon: string }[] = [
  { id: "pomodoro", label: "番茄钟", icon: "\ue823" },
  { id: "countdown", label: "倒计时", icon: "\ue916" },
  { id: "stopwatch", label: "秒表", icon: "\ue9d9" },
];

const win = getCurrentWindow();

const PHASE_LABEL: Record<PomodoroPhase, string> = {
  work: "专注",
  "short-break": "短休息",
  "long-break": "长休息",
};

const KIND_TO_PHASE: Partial<Record<TimerSchedule["kind"], PomodoroPhase>> = {
  "pomodoro-work": "work",
  "pomodoro-short-break": "short-break",
  "pomodoro-long-break": "long-break",
};

const SETTINGS_KEY = "kitova.timer.settings.v1";
const SESSIONS_KEY = "kitova.timer.sessions.v1";

function loadSettings(): TimerSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    return sanitizeTimerSettings(raw ? JSON.parse(raw) : null);
  } catch {
    return { ...DEFAULT_TIMER_SETTINGS };
  }
}

function loadSessions() {
  const value = Number(localStorage.getItem(SESSIONS_KEY));
  return Number.isFinite(value) && value >= 0 ? Math.floor(value) : 0;
}

const settings = ref<TimerSettings>(loadSettings());
const mode = ref<TimerMode>("pomodoro");
const phase = ref<PomodoroPhase>("work");
const completedWorkSessions = ref(loadSessions());
const running = ref(false);
const remainingMs = ref(phaseSeconds(settings.value, "work") * 1000);
const totalMs = ref(remainingMs.value);
const endAtMs = ref(0);
const scheduleRevision = ref(0);
const nowTick = ref(Date.now());
const finishNotice = ref("");
const finishPulse = ref(false);
const errorMessage = ref("");
const busy = ref(false);

const countdownParts = splitSeconds(settings.value.countdownSeconds);
const countdownHours = ref(countdownParts.hours);
const countdownMinutes = ref(countdownParts.minutes);
const countdownSecondsPart = ref(countdownParts.seconds);

const stopwatchAccumulatedMs = ref(0);
const stopwatchStartedAt = ref(0);
const laps = ref<TimerLap[]>([]);

// Persist on user actions and schedule transitions; display ticks only update the clock.
const viewKey = "kitova.timer.view.v1";
let ready = false;
try {
  const saved: ReturnType<typeof viewSnapshot> | null = JSON.parse(
    localStorage.getItem(viewKey) ?? "null",
  );
  if (
    saved &&
    MODES.some((item) => item.id === saved.mode) &&
    Object.keys(PHASE_LABEL).includes(saved.phase) &&
    [
      saved.remainingMs,
      saved.totalMs,
      saved.endAtMs,
      saved.revision,
      saved.accumulatedMs,
      saved.startedAt,
    ].every((n) => Number.isFinite(n) && n >= 0) &&
    typeof saved.running === "boolean" &&
    Array.isArray(saved.laps) &&
    saved.laps.every(
      (lap) =>
        lap &&
        Number.isFinite(lap.totalMs) &&
        Number.isFinite(lap.splitMs) &&
        Number.isFinite(lap.index),
    )
  ) {
    mode.value = saved.mode;
    phase.value = saved.phase;
    remainingMs.value = saved.remainingMs;
    totalMs.value = saved.totalMs;
    scheduleRevision.value = saved.revision;
    endAtMs.value = saved.endAtMs;
    stopwatchAccumulatedMs.value = saved.accumulatedMs;
    stopwatchStartedAt.value = saved.startedAt;
    running.value = saved.running;
    laps.value = saved.laps;
  }
} catch {
  /* Ignore an unreadable local view snapshot. */
}

function viewSnapshot() {
  return {
    mode: mode.value,
    phase: phase.value,
    running: running.value,
    remainingMs: remainingMs.value,
    totalMs: totalMs.value,
    endAtMs: endAtMs.value,
    revision: scheduleRevision.value,
    accumulatedMs: stopwatchAccumulatedMs.value,
    startedAt: stopwatchStartedAt.value,
    laps: laps.value,
  };
}

function safeStorageSet(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* localStorage 不可用或配额已满时忽略持久化 */
  }
}

function rememberView() {
  if (ready) safeStorageSet(viewKey, JSON.stringify(viewSnapshot()));
}
watch(
  [
    mode,
    phase,
    running,
    totalMs,
    scheduleRevision,
    stopwatchStartedAt,
    stopwatchAccumulatedMs,
    () => laps.value.length,
    () => (running.value ? null : remainingMs.value),
  ],
  rememberView,
);

let tickTimer: number | undefined;
let finishPulseTimer: number | undefined;
let unlistenFinished: (() => void) | undefined;
let disposed = false;
let pendingIntentRefresh = false;

const isTimerMode = computed(() => mode.value !== "stopwatch");
const stopwatchNowMs = computed(
  () =>
    stopwatchAccumulatedMs.value +
    (running.value && mode.value === "stopwatch"
      ? Math.max(0, nowTick.value - stopwatchStartedAt.value)
      : 0),
);
const displayTime = computed(() =>
  mode.value === "stopwatch"
    ? formatStopwatch(stopwatchNowMs.value)
    : formatClock(remainingMs.value),
);
const progress = computed(() =>
  mode.value === "stopwatch"
    ? 1 - (stopwatchNowMs.value % 60_000) / 60_000
    : clockProgress(remainingMs.value, totalMs.value),
);
const stageLabel = computed(() => {
  if (mode.value === "pomodoro") return PHASE_LABEL[phase.value];
  if (mode.value === "countdown") return "倒计时";
  return running.value ? "计时中" : "秒表";
});
const statusText = computed(() => {
  if (errorMessage.value) return errorMessage.value;
  if (finishNotice.value) return finishNotice.value;
  if (running.value)
    return settings.value.notifications ? "运行中 · 到点发送 Windows 通知" : "运行中";
  if (isTimerMode.value && remainingMs.value < totalMs.value && remainingMs.value > 0)
    return "已暂停";
  return "准备就绪";
});
const primaryLabel = computed(() => {
  if (mode.value === "stopwatch") return running.value ? "暂停" : "开始";
  return running.value
    ? "暂停"
    : remainingMs.value < totalMs.value && remainingMs.value > 0
      ? "继续"
      : "开始";
});
const primaryIcon = computed(() => (running.value ? "\ue769" : "\ue768"));
const pomodoroDots = computed(() => {
  const interval = Math.max(2, settings.value.longBreakInterval);
  return Array.from(
    { length: interval },
    (_, index) =>
      index < completedWorkSessions.value % interval ||
      (completedWorkSessions.value > 0 &&
        completedWorkSessions.value % interval === 0 &&
        index < interval),
  );
});
const ringStyle = computed(() => ({
  "--timer-progress": `${Math.max(0, Math.min(1, progress.value))}`,
}));

function saveSettings() {
  settings.value = sanitizeTimerSettings(settings.value);
  safeStorageSet(SETTINGS_KEY, JSON.stringify(settings.value));
}

function persistSessions() {
  safeStorageSet(SESSIONS_KEY, String(completedWorkSessions.value));
}

function currentCycle(): TimerSchedule["cycle"] {
  const { workMinutes, shortBreakMinutes, longBreakMinutes, longBreakInterval, autoContinue } =
    settings.value;
  return mode.value === "pomodoro" && autoContinue
    ? {
        workMinutes,
        shortBreakMinutes,
        longBreakMinutes,
        longBreakInterval,
        completed: completedWorkSessions.value,
      }
    : null;
}

function configuredDurationMs() {
  return mode.value === "pomodoro"
    ? phaseSeconds(settings.value, phase.value) * 1000
    : settings.value.countdownSeconds * 1000;
}

function syncConfiguredTime() {
  if (running.value || mode.value === "stopwatch") return;
  totalMs.value = configuredDurationMs();
  remainingMs.value = totalMs.value;
}

function syncCountdownParts(seconds: number) {
  const parts = splitSeconds(seconds);
  countdownHours.value = parts.hours;
  countdownMinutes.value = parts.minutes;
  countdownSecondsPart.value = parts.seconds;
}

function errorText(reason: unknown) {
  return String(reason instanceof Error ? reason.message : reason);
}

function showError(reason: unknown) {
  errorMessage.value = errorText(reason);
}

function scheduleTitle(kind: TimerSchedule["kind"]) {
  if (kind === "pomodoro-work") return "番茄钟 · 专注结束";
  if (kind === "pomodoro-short-break") return "短休息结束";
  if (kind === "pomodoro-long-break") return "长休息结束";
  return "倒计时结束";
}

function scheduleBody(kind: TimerSchedule["kind"]) {
  if (kind === "pomodoro-work") return "这一轮专注完成了，起来活动一下。";
  if (kind === "pomodoro-short-break") return "短休息结束，可以开始下一轮专注了。";
  if (kind === "pomodoro-long-break") return "长休息结束，准备进入新的番茄周期。";
  return `设定的 ${formatClock(totalMs.value, true)} 计时已完成。`;
}

function scheduleKind(): TimerSchedule["kind"] {
  if (mode.value === "countdown") return "countdown";
  if (phase.value === "work") return "pomodoro-work";
  if (phase.value === "short-break") return "pomodoro-short-break";
  return "pomodoro-long-break";
}

function setPhase(next: PomodoroPhase) {
  phase.value = next;
  totalMs.value = phaseSeconds(settings.value, next) * 1000;
  remainingMs.value = totalMs.value;
}

function flashFinished(message: string) {
  finishNotice.value = message;
  finishPulse.value = true;
  window.clearTimeout(finishPulseTimer);
  finishPulseTimer = window.setTimeout(() => {
    finishPulse.value = false;
  }, 1400);
}

function advancePomodoro(counted: boolean) {
  const completedPhase = phase.value;
  if (counted && completedPhase === "work") {
    completedWorkSessions.value += 1;
    persistSessions();
  }
  const next = nextPomodoroPhase(
    completedPhase,
    completedWorkSessions.value,
    settings.value.longBreakInterval,
  );
  setPhase(next);
  scheduleRevision.value = 0;
  running.value = false;
}

function finishTimer(revision?: number) {
  if (revision !== undefined && revision !== scheduleRevision.value) return;
  if (!scheduleRevision.value && !running.value) return;
  const finishedKind = scheduleKind();
  scheduleRevision.value = 0;
  running.value = false;
  remainingMs.value = 0;
  const message = `${scheduleTitle(finishedKind)} · ${new Date().toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
  })}`;
  flashFinished(message);

  if (mode.value === "pomodoro") {
    advancePomodoro(true);
    finishNotice.value = message;
  }
}

function tick() {
  nowTick.value = Date.now();
  if (!running.value) return;
  if (mode.value === "stopwatch") return;
  remainingMs.value = Math.max(0, endAtMs.value - nowTick.value);
}

function stopTickTimer() {
  if (tickTimer !== undefined) {
    window.clearInterval(tickTimer);
    tickTimer = undefined;
  }
}

function syncTickTimer() {
  if (disposed || !running.value || document.hidden) {
    stopTickTimer();
    return;
  }
  if (tickTimer !== undefined) return;
  tick();
  setDocumentTitle();
  tickTimer = window.setInterval(() => {
    if (disposed || !running.value || document.hidden) {
      stopTickTimer();
      return;
    }
    tick();
    setDocumentTitle();
  }, 200);
}

function onVisibilityChange() {
  if (document.hidden) {
    stopTickTimer();
  } else {
    syncTickTimer();
  }
}

watch(running, syncTickTimer, { immediate: true });

function startStopwatch() {
  stopwatchStartedAt.value = Date.now();
  running.value = true;
  finishNotice.value = "";
  errorMessage.value = "";
}

function pauseStopwatch() {
  stopwatchAccumulatedMs.value = stopwatchNowMs.value;
  stopwatchStartedAt.value = 0;
  running.value = false;
}

async function startTimer() {
  if (busy.value) return;
  if (mode.value === "stopwatch") {
    startStopwatch();
    return;
  }

  const previousRemainingMs = remainingMs.value;
  const previousTotalMs = totalMs.value;
  busy.value = true;
  errorMessage.value = "";
  finishNotice.value = "";
  try {
    if (remainingMs.value <= 0 || totalMs.value <= 0) {
      totalMs.value = configuredDurationMs();
      remainingMs.value = totalMs.value;
    }
    totalMs.value = Math.max(totalMs.value, remainingMs.value);
    const durationMs = Math.max(1_000, Math.round(remainingMs.value));
    const kind = scheduleKind();
    const schedule = await api.timerSchedule(
      kind,
      durationMs,
      totalMs.value,
      scheduleTitle(kind),
      scheduleBody(kind),
      settings.value.notifications,
      currentCycle(),
    );
    scheduleRevision.value = schedule.revision;
    endAtMs.value = schedule.dueAtMs;
    remainingMs.value = Math.max(0, schedule.dueAtMs - Date.now());
    running.value = true;
  } catch (error) {
    showError(error);
    scheduleRevision.value = 0;
    endAtMs.value = 0;
    running.value = false;
    totalMs.value = previousTotalMs > 0 ? previousTotalMs : configuredDurationMs();
    remainingMs.value =
      previousRemainingMs > 0 ? previousRemainingMs : totalMs.value > 0 ? totalMs.value : 0;
  } finally {
    busy.value = false;
  }
}

async function pauseTimer() {
  if (busy.value) return;
  if (mode.value === "stopwatch") {
    pauseStopwatch();
    return;
  }
  busy.value = true;
  try {
    const pausedRemainingMs = Math.max(0, endAtMs.value - Date.now());
    if (!(await cancelQuietly())) return;
    running.value = false;
    remainingMs.value = pausedRemainingMs;
  } finally {
    busy.value = false;
  }
}

function toggleRunning() {
  if (busy.value) return;
  if (running.value) void pauseTimer();
  else void startTimer();
}

async function cancelQuietly(): Promise<boolean> {
  if (!scheduleRevision.value) return true;
  try {
    await api.timerCancel();
    scheduleRevision.value = 0;
    endAtMs.value = 0;
    running.value = false;
    return true;
  } catch (error) {
    showError(error);
    return false;
  }
}

async function resetTimer() {
  if (busy.value) return;
  busy.value = true;
  try {
    if (!(await cancelQuietly())) return;
    running.value = false;
    finishNotice.value = "";
    errorMessage.value = "";
    if (mode.value === "stopwatch") {
      running.value = false;
      stopwatchAccumulatedMs.value = 0;
      stopwatchStartedAt.value = 0;
      laps.value = [];
      return;
    }
    syncConfiguredTime();
  } finally {
    busy.value = false;
  }
}

async function selectMode(next: TimerMode) {
  if (busy.value || next === mode.value) return;
  busy.value = true;
  try {
    const wasRunning = running.value;
    const pausedRemainingMs = Math.max(0, endAtMs.value - Date.now());
    if (mode.value === "stopwatch") {
      if (running.value) pauseStopwatch();
    } else {
      if (!(await cancelQuietly())) return;
      running.value = false;
      if (wasRunning) remainingMs.value = pausedRemainingMs;
    }
    mode.value = next;
    finishNotice.value = "";
    errorMessage.value = "";
    if (next === "countdown") {
      syncCountdownParts(settings.value.countdownSeconds);
      totalMs.value = settings.value.countdownSeconds * 1000;
      remainingMs.value = totalMs.value;
    } else if (next === "pomodoro") {
      totalMs.value = phaseSeconds(settings.value, phase.value) * 1000;
      remainingMs.value = totalMs.value;
    }
  } finally {
    busy.value = false;
  }
}

async function skipPhase() {
  if (busy.value || mode.value !== "pomodoro") return;
  busy.value = true;
  try {
    if (!(await cancelQuietly())) return;
    advancePomodoro(false);
    finishNotice.value = `已进入${PHASE_LABEL[phase.value]}`;
  } finally {
    busy.value = false;
  }
}

function addLap() {
  if (mode.value !== "stopwatch" || !running.value) return;
  const totalMsNow = stopwatchNowMs.value;
  const previous = laps.value[0]?.totalMs ?? 0;
  laps.value.unshift({
    index: laps.value.length + 1,
    totalMs: totalMsNow,
    splitMs: Math.max(0, totalMsNow - previous),
  });
}

function onDurationChanged() {
  saveSettings();
  if (!running.value) syncConfiguredTime();
}

function onPreferencesChanged() {
  saveSettings();
  if (running.value && isTimerMode.value) void refreshNotificationIntent();
}

async function refreshNotificationIntent() {
  if (!scheduleRevision.value) return;
  if (busy.value) {
    pendingIntentRefresh = true;
    return;
  }
  busy.value = true;
  try {
    const nextRemaining = Math.min(totalMs.value, Math.max(1_000, endAtMs.value - Date.now()));
    const kind = scheduleKind();
    const schedule = await api.timerSchedule(
      kind,
      nextRemaining,
      totalMs.value,
      scheduleTitle(kind),
      scheduleBody(kind),
      settings.value.notifications,
      currentCycle(),
    );
    scheduleRevision.value = schedule.revision;
    endAtMs.value = schedule.dueAtMs;
    remainingMs.value = Math.max(0, schedule.dueAtMs - Date.now());
  } catch (error) {
    showError(error);
    scheduleRevision.value = 0;
    running.value = false;
    remainingMs.value = Math.max(0, endAtMs.value - Date.now());
  } finally {
    busy.value = false;
    if (pendingIntentRefresh && !disposed) {
      pendingIntentRefresh = false;
      void refreshNotificationIntent();
    }
  }
}

function onCountdownInput() {
  const seconds = secondsFromParts(
    countdownHours.value,
    countdownMinutes.value,
    countdownSecondsPart.value,
  );
  settings.value.countdownSeconds = Math.max(1, seconds);
  saveSettings();
  syncConfiguredTime();
}

function applyPreset(minutes: number) {
  settings.value.countdownSeconds = minutes * 60;
  syncCountdownParts(settings.value.countdownSeconds);
  saveSettings();
  syncConfiguredTime();
  errorMessage.value = "";
}

function resetSessions() {
  completedWorkSessions.value = 0;
  persistSessions();
  if (running.value) {
    void refreshNotificationIntent();
    return;
  }
  phase.value = "work";
  if (!running.value) syncConfiguredTime();
}

async function restoreSchedule() {
  try {
    const schedule = await api.timerGetSchedule();
    if (disposed) return;
    if (!schedule) {
      const overdue = endAtMs.value > 0 && endAtMs.value <= Date.now();
      if (scheduleRevision.value && overdue) {
        finishTimer(scheduleRevision.value);
        return;
      }
      if (mode.value !== "stopwatch" && running.value) {
        scheduleRevision.value = 0;
        endAtMs.value = 0;
        running.value = false;
        if (overdue) remainingMs.value = 0;
      }
      return;
    }
    if (schedule.cycle) {
      completedWorkSessions.value = schedule.cycle.completed;
      persistSessions();
    }
    if (schedule.kind === "countdown") {
      mode.value = "countdown";
      settings.value.countdownSeconds = Math.round(schedule.totalDurationMs / 1000);
      syncCountdownParts(settings.value.countdownSeconds);
    } else {
      mode.value = "pomodoro";
      phase.value = KIND_TO_PHASE[schedule.kind] ?? "work";
    }
    totalMs.value = schedule.totalDurationMs;
    remainingMs.value = Math.max(0, schedule.dueAtMs - Date.now());
    endAtMs.value = schedule.dueAtMs;
    scheduleRevision.value = schedule.revision;
    running.value = remainingMs.value > 0;
  } catch (error) {
    showError(error);
  }
}

function setDocumentTitle() {
  const nextTitle =
    mode.value === "stopwatch"
      ? `${displayTime.value} · 秒表`
      : running.value
        ? `${displayTime.value} · ${stageLabel.value}`
        : "计时器 · Kitova";
  if (document.title !== nextTitle) {
    document.title = nextTitle;
  }
}

function handleShortcut(event: KeyboardEvent) {
  const target = event.target as HTMLElement | null;
  const editing =
    target?.tagName === "INPUT" || target?.tagName === "TEXTAREA" || target?.isContentEditable;
  if (event.ctrlKey && !event.altKey && ["1", "2", "3"].includes(event.key)) {
    event.preventDefault();
    void selectMode(MODES[Number(event.key) - 1].id);
    return;
  }
  if (event.key === " " && !editing && !event.ctrlKey && !event.altKey) {
    event.preventDefault();
    toggleRunning();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    if (target instanceof HTMLSelectElement || editing) {
      target?.blur();
      return;
    }
    win.close().catch(() => {});
  }
}

onMounted(async () => {
  window.addEventListener("keydown", handleShortcut);
  document.addEventListener("visibilitychange", onVisibilityChange);
  const stopFinished = await listen<TimerFinishedPayload>(EVENTS.TIMER_FINISHED, async (event) => {
    if (disposed) return;
    finishTimer(event.payload.revision);
    await restoreSchedule();
  });
  if (disposed) {
    stopFinished();
    return;
  }
  unlistenFinished = stopFinished;
  await restoreSchedule();
  if (disposed) return;
  ready = true;
  rememberView();
  syncTickTimer();
  setDocumentTitle();
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener("keydown", handleShortcut);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  stopTickTimer();
  window.clearTimeout(finishPulseTimer);
  unlistenFinished?.();
});
</script>

<template>
  <SystemToolShell
    title="计时器"
    subtitle="番茄钟 · 倒计时 · 秒表"
    icon="&#xe916;"
    plugin-id="system"
    feature-id="timer"
  >
    <template #head-extra>
      <span class="head-status" :class="{ running, finished: finishPulse }">
        <span class="status-dot" aria-hidden="true" />
        {{ running ? "计时中" : finishPulse ? "已完成" : "就绪" }}
      </span>
    </template>

    <div class="timer-body">
      <nav class="mode-tabs" role="tablist" aria-label="计时器模式">
        <button
          v-for="item in MODES"
          :key="item.id"
          class="mode-tab"
          :class="{ active: mode === item.id }"
          type="button"
          role="tab"
          :aria-selected="mode === item.id"
          @click="selectMode(item.id)"
        >
          <span class="mode-icon" aria-hidden="true">{{ item.icon }}</span>
          {{ item.label }}
        </button>
        <span class="mode-spacer" />
        <span class="notify-indicator" :class="{ off: !settings.notifications }">
          <span aria-hidden="true">&#xe7e7;</span>
          {{ settings.notifications ? "系统提醒已开启" : "系统提醒已关闭" }}
        </span>
      </nav>

      <div class="timer-stage">
        <section class="focus-panel" :class="{ pulse: finishPulse }">
          <div class="dial" :style="ringStyle" :class="{ idle: !running && !finishPulse }">
            <div class="dial-inner">
              <span class="phase-label">{{ stageLabel }}</span>
              <strong class="clock">{{ displayTime }}</strong>
              <span class="status-line" :class="{ error: Boolean(errorMessage) }">{{
                statusText
              }}</span>
            </div>
          </div>

          <div class="controls">
            <button
              class="btn primary-control"
              type="button"
              :disabled="busy"
              @click="toggleRunning"
            >
              <span class="control-icon" aria-hidden="true">{{ primaryIcon }}</span>
              {{ primaryLabel }}
            </button>
            <button class="btn ghost" type="button" :disabled="busy" @click="resetTimer">
              重置
            </button>
            <button
              v-if="mode === 'pomodoro'"
              class="btn ghost"
              type="button"
              :disabled="busy"
              @click="skipPhase"
            >
              跳过阶段
            </button>
            <button
              v-if="mode === 'stopwatch'"
              class="btn ghost"
              type="button"
              :disabled="!running"
              @click="addLap"
            >
              计次
            </button>
          </div>

          <div v-if="mode === 'pomodoro'" class="cycle-row" aria-label="番茄周期">
            <span
              v-for="(done, index) in pomodoroDots"
              :key="index"
              class="cycle-dot"
              :class="{ done }"
              :title="`第 ${index + 1} 轮`"
            />
            <span class="cycle-copy">已完成 {{ completedWorkSessions }} 个专注轮次</span>
          </div>
        </section>

        <aside class="side-panel">
          <template v-if="mode === 'pomodoro'">
            <div class="panel-heading">
              <div>
                <span class="eyebrow">POMODORO</span>
                <h2>专注节奏</h2>
              </div>
              <button class="link-btn" type="button" title="清零已完成轮次" @click="resetSessions">
                清零轮次
              </button>
            </div>
            <label class="field-row">
              <span>专注</span>
              <span class="number-wrap"
                ><input
                  v-model.number="settings.workMinutes"
                  class="input num"
                  type="number"
                  min="1"
                  max="180"
                  :disabled="running"
                  @change="onDurationChanged"
                />
                分钟</span
              >
            </label>
            <label class="field-row">
              <span>短休息</span>
              <span class="number-wrap"
                ><input
                  v-model.number="settings.shortBreakMinutes"
                  class="input num"
                  type="number"
                  min="1"
                  max="60"
                  :disabled="running"
                  @change="onDurationChanged"
                />
                分钟</span
              >
            </label>
            <label class="field-row">
              <span>长休息</span>
              <span class="number-wrap"
                ><input
                  v-model.number="settings.longBreakMinutes"
                  class="input num"
                  type="number"
                  min="1"
                  max="120"
                  :disabled="running"
                  @change="onDurationChanged"
                />
                分钟</span
              >
            </label>
            <label class="field-row">
              <span>长休间隔</span>
              <span class="number-wrap"
                >每
                <input
                  v-model.number="settings.longBreakInterval"
                  class="input num"
                  type="number"
                  min="2"
                  max="12"
                  :disabled="running"
                  @change="onDurationChanged"
                />
                轮</span
              >
            </label>
            <label class="check-row">
              <input
                v-model="settings.autoContinue"
                type="checkbox"
                @change="onPreferencesChanged"
              />
              <span><strong>自动接续</strong><small>阶段结束后自动开始下一段</small></span>
            </label>
            <label class="check-row">
              <input
                v-model="settings.notifications"
                type="checkbox"
                @change="onPreferencesChanged"
              />
              <span><strong>Windows 通知</strong><small>窗口隐藏或宿主重启后仍会提醒</small></span>
            </label>
          </template>

          <template v-else-if="mode === 'countdown'">
            <div class="panel-heading">
              <div>
                <span class="eyebrow">COUNTDOWN</span>
                <h2>设定时长</h2>
              </div>
            </div>
            <div class="presets" aria-label="倒计时预设">
              <button
                v-for="minutes in [1, 5, 10, 25, 45]"
                :key="minutes"
                class="preset"
                type="button"
                :disabled="running"
                @click="applyPreset(minutes)"
              >
                {{ minutes }} 分
              </button>
            </div>
            <div class="time-inputs">
              <label
                ><input
                  v-model.number="countdownHours"
                  class="input"
                  type="number"
                  min="0"
                  max="23"
                  :disabled="running"
                  @change="onCountdownInput"
                /><span>时</span></label
              >
              <label
                ><input
                  v-model.number="countdownMinutes"
                  class="input"
                  type="number"
                  min="0"
                  max="59"
                  :disabled="running"
                  @change="onCountdownInput"
                /><span>分</span></label
              >
              <label
                ><input
                  v-model.number="countdownSecondsPart"
                  class="input"
                  type="number"
                  min="0"
                  max="59"
                  :disabled="running"
                  @change="onCountdownInput"
                /><span>秒</span></label
              >
            </div>
            <p class="panel-hint">
              倒计时最长 24 小时。到点时由宿主后台线程发送 Windows 通知，不依赖窗口保持前台。
            </p>
            <label class="check-row">
              <input
                v-model="settings.notifications"
                type="checkbox"
                @change="onPreferencesChanged"
              />
              <span><strong>Windows 通知</strong><small>完成时在通知中心显示提醒</small></span>
            </label>
          </template>

          <template v-else>
            <div class="panel-heading">
              <div>
                <span class="eyebrow">STOPWATCH</span>
                <h2>计次记录</h2>
              </div>
              <span class="lap-count">{{ laps.length }} 次</span>
            </div>
            <div v-if="!laps.length" class="lap-empty">
              <span aria-hidden="true">&#xe9d9;</span>
              <p>开始秒表后点击「计次」，这里会记录每个分段的时间。</p>
            </div>
            <ol v-else class="lap-list">
              <li v-for="lap in laps" :key="lap.index">
                <span class="lap-index">#{{ lap.index }}</span>
                <span class="lap-split">{{ formatStopwatch(lap.splitMs) }}</span>
                <span class="lap-total">{{ formatStopwatch(lap.totalMs) }}</span>
              </li>
            </ol>
            <button
              v-if="laps.length"
              class="btn ghost clear-laps"
              type="button"
              @click="laps = []"
            >
              清空计次
            </button>
          </template>
        </aside>
      </div>
    </div>

    <template #footer>
      <span class="item"><span class="kbd">Ctrl 1</span> 番茄钟</span>
      <span class="item"><span class="kbd">Ctrl 2</span> 倒计时</span>
      <span class="item"><span class="kbd">Ctrl 3</span> 秒表</span>
      <span class="item"><span class="kbd">Space</span> 开始 / 暂停</span>
      <span class="item"><span class="kbd">Esc</span> 收起</span>
      <span class="footer-spacer" />
      <span>{{ settings.notifications ? "Windows 通知已启用" : "通知已关闭" }}</span>
    </template>
  </SystemToolShell>
</template>

<style scoped>
.head-status {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-chrome-fg-dim);
  font-size: var(--kt-fs-xs);
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--kt-text-muted);
}

.head-status.running .status-dot {
  background: var(--kt-running);
  box-shadow: 0 0 0 3px var(--kt-running-soft);
}

.head-status.finished .status-dot {
  background: var(--kt-success);
}

.timer-body {
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--kt-bg);
}

.mode-tabs {
  flex: 0 0 48px;
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 0 var(--kt-space-4);
  background: var(--kt-surface);
  border-bottom: 1px solid var(--kt-border);
}

.mode-tab {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 0 var(--kt-space-3);
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-sm);
  white-space: nowrap;
}

.mode-tab:hover {
  color: var(--kt-text);
  background: var(--kt-surface-hover);
}

.mode-tab.active {
  color: var(--kt-accent);
  font-weight: 600;
}

.mode-tab.active::after {
  content: "";
  position: absolute;
  right: var(--kt-space-3);
  bottom: -1px;
  left: var(--kt-space-3);
  height: 2px;
  background: var(--kt-accent);
}

.mode-icon,
.notify-indicator span,
.control-icon {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-sm);
}

.mode-spacer,
.footer-spacer {
  flex: 1;
}

.notify-indicator {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.notify-indicator.off {
  opacity: 0.55;
}

.timer-stage {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(0, 1fr) 286px;
  overflow: hidden;
}

.focus-panel {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-5);
  padding: var(--kt-space-5);
  overflow: auto;
}

.focus-panel.pulse .dial {
  border-color: var(--kt-success);
  box-shadow:
    0 0 0 8px var(--kt-success-soft),
    var(--kt-shadow-pop);
}

.dial {
  position: relative;
  width: min(310px, 48vh);
  aspect-ratio: 1;
  display: grid;
  place-items: center;
  border-radius: 50%;
  background:
    radial-gradient(circle at center, var(--kt-surface) 0 64%, transparent 65%),
    conic-gradient(var(--kt-accent) calc(var(--timer-progress) * 1turn), var(--kt-border) 0);
  box-shadow:
    inset 0 0 0 1px var(--kt-border),
    var(--kt-shadow-card);
  transition:
    border-color var(--kt-dur),
    box-shadow var(--kt-dur);
}

.dial::before {
  content: "";
  position: absolute;
  inset: 12px;
  border-radius: 50%;
  border: 1px solid color-mix(in srgb, var(--kt-border) 72%, transparent);
  pointer-events: none;
}

.dial.idle {
  background:
    radial-gradient(circle at center, var(--kt-surface) 0 64%, transparent 65%),
    conic-gradient(var(--kt-border-strong) 0 1turn);
}

.dial-inner {
  position: relative;
  z-index: 1;
  width: 72%;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  text-align: center;
}

.phase-label {
  color: var(--kt-accent);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
  letter-spacing: 0.08em;
}

.clock {
  font-family: var(--kt-font-mono);
  font-size: clamp(42px, 7vw, 60px);
  font-weight: 500;
  font-variant-numeric: tabular-nums;
  letter-spacing: -0.05em;
  line-height: 1.05;
}

.status-line {
  max-width: 100%;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.status-line.error {
  color: var(--kt-danger);
}

.controls {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  flex-wrap: wrap;
}

.primary-control {
  min-width: 108px;
  height: 38px;
  font-size: var(--kt-fs-md);
  font-weight: 600;
}

.cycle-row {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 20px;
}

.cycle-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--kt-border-strong);
}

.cycle-dot.done {
  background: var(--kt-accent);
}

.cycle-copy {
  margin-left: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.side-panel {
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-3);
  padding: var(--kt-space-5) var(--kt-space-4);
  background: var(--kt-surface);
  border-left: 1px solid var(--kt-border);
}

.panel-heading {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  margin-bottom: var(--kt-space-1);
}

.panel-heading > div {
  flex: 1;
}

.eyebrow {
  color: var(--kt-accent);
  font-family: var(--kt-font-mono);
  font-size: 10px;
  letter-spacing: 0.12em;
}

.panel-heading h2 {
  margin-top: 2px;
  font-size: var(--kt-fs-lg);
  font-weight: 650;
}

.link-btn {
  padding: 2px 4px;
  color: var(--kt-text-muted);
  background: transparent;
  border: 0;
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.link-btn:hover {
  color: var(--kt-danger);
}

.field-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  padding: 9px 0;
  border-bottom: 1px solid var(--kt-border);
  color: var(--kt-text-dim);
  font-size: var(--kt-fs-sm);
}

.number-wrap {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  white-space: nowrap;
}

.input.num {
  width: 58px;
  height: 30px;
  padding: 0 6px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.check-row {
  display: flex;
  align-items: flex-start;
  gap: var(--kt-space-2);
  padding: 9px 0;
  color: var(--kt-text);
  cursor: pointer;
}

.check-row input {
  margin-top: 4px;
  accent-color: var(--kt-accent);
}

.check-row span {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.check-row strong {
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.check-row small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.4;
}

.presets {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
}

.preset {
  height: 34px;
  color: var(--kt-text-dim);
  background: var(--kt-surface-2);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  cursor: pointer;
  font-size: var(--kt-fs-xs);
}

.preset:hover {
  color: var(--kt-accent);
  background: var(--kt-accent-soft);
  border-color: var(--kt-accent);
}

.time-inputs {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-2);
}

.time-inputs label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.time-inputs .input {
  width: 100%;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.panel-hint {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.lap-count {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.lap-empty {
  flex: 1;
  min-height: 170px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  text-align: center;
}

.lap-empty > span {
  font-family: var(--kt-font-icon);
  font-size: var(--kt-icon-xl);
  color: var(--kt-border-strong);
}

.lap-empty p {
  max-width: 210px;
  font-size: var(--kt-fs-xs);
  line-height: 1.55;
}

.lap-list {
  list-style: none;
  min-height: 0;
  overflow: auto;
}

.lap-list li {
  display: grid;
  grid-template-columns: 42px 1fr auto;
  gap: var(--kt-space-2);
  align-items: center;
  padding: 8px 0;
  border-bottom: 1px solid var(--kt-border);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  font-variant-numeric: tabular-nums;
}

.lap-index {
  color: var(--kt-text-muted);
}

.lap-total {
  color: var(--kt-text-muted);
}

.clear-laps {
  align-self: flex-start;
}

.item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  white-space: nowrap;
}

.mode-tab:focus-visible,
.side-panel button:focus-visible,
.side-panel input:focus-visible,
.controls button:focus-visible {
  outline: 2px solid var(--kt-accent);
  outline-offset: 2px;
}

@media (max-width: 760px) {
  .timer-stage {
    grid-template-columns: minmax(0, 1fr) 238px;
  }

  .dial {
    width: min(270px, 44vh);
  }

  .side-panel {
    padding: var(--kt-space-4) var(--kt-space-3);
  }

  .notify-indicator {
    display: none;
  }
}

@media (max-height: 570px) {
  .dial {
    width: 230px;
  }

  .focus-panel {
    gap: var(--kt-space-3);
  }
}

@media (prefers-reduced-motion: reduce) {
  .dial,
  .head-status .status-dot {
    transition: none;
  }
}
</style>
