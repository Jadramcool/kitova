const token = new URLSearchParams(window.location.search).get("token") || "";
const RING_RADIUS = 32;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

const el = {
  clockHm: document.getElementById("clock-hm"),
  clockSec: document.getElementById("clock-sec"),
  dateLabel: document.getElementById("date-label"),
  hostLabel: document.getElementById("host-label"),
  weatherBlock: document.getElementById("weather-block"),
  weatherIcon: document.getElementById("weather-icon"),
  weatherTemp: document.getElementById("weather-temp"),
  weatherMeta: document.getElementById("weather-meta"),
  mediaStrip: document.getElementById("media-strip"),
  mediaTitle: document.getElementById("media-title"),
  mediaSub: document.getElementById("media-sub"),
  mediaTime: document.getElementById("media-time"),
  mediaProgressTrack: document.getElementById("media-progress-track"),
  mediaProgressFill: document.getElementById("media-progress-fill"),
  hardwareStrip: document.getElementById("hardware-strip"),
  connDot: document.getElementById("conn-dot"),
  aiList: document.getElementById("ai-list"),
  processZone: document.getElementById("process-zone"),
  hudOverlay: document.getElementById("hud-overlay"),
  btnFullscreen: document.getElementById("btn-fullscreen"),
  lblFullscreen: document.getElementById("lbl-fullscreen"),
  btnLayout: document.getElementById("btn-layout"),
  lblLayout: document.getElementById("lbl-layout"),
  btnOled: document.getElementById("btn-oled"),
  lblOled: document.getElementById("lbl-oled"),
  hudWakelog: document.getElementById("hud-wakelock"),
  errorBanner: document.getElementById("error-banner"),
};

const state = {
  polling: false,
  lastSuccessAt: 0,
  lastPayload: null,
  layoutOverride: localStorage.getItem("sysai_proc_layout") || "",
  oledOverride: localStorage.getItem("sysai_oled_mode") || "",
  mergedTab: localStorage.getItem("sysai_merged_tab") || "cpu",
  aiMeterIndex: {
    opencode: 0,
    antigravity: 0,
  },
  wakeLock: null,
  hudTimer: null,
  dimTimer: null,
  restTimer: null,
  shiftIndex: 0,
  fullscreenBusy: false,
};

const WEATHER_ICONS = {
  sun: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M4.93 19.07l1.41-1.41M17.66 6.34l1.41-1.41"/></svg>',
  moon: '<svg viewBox="0 0 24 24"><path d="M21 12.79A9 9 0 1 1 11.21 3a7 7 0 0 0 9.79 9.79Z"/></svg>',
  "partly-sun": '<svg viewBox="0 0 24 24"><path d="M12 2v2M4.93 4.93l1.41 1.41M2 12h2M6.34 17.66l-1.41 1.41M17.65 16.65A4.5 4.5 0 0 0 17 8h-1.26A6 6 0 1 0 6 14.5"/><path d="M8 19h9a3 3 0 0 0 0-6h-1.26A4.5 4.5 0 1 0 8 19Z"/></svg>',
  "partly-moon": '<svg viewBox="0 0 24 24"><path d="M17.5 19H8a4 4 0 0 1-.8-7.92A5.5 5.5 0 0 1 17.8 11.5 3.5 3.5 0 0 1 17.5 19Z"/></svg>',
  cloud: '<svg viewBox="0 0 24 24"><path d="M17.5 19H7a4.5 4.5 0 0 1-.4-8.98A6 6 0 0 1 18.2 11a4 4 0 0 1-.7 8Z"/></svg>',
  fog: '<svg viewBox="0 0 24 24"><path d="M4 10h16M4 14h16M6 18h12M7 7a5 5 0 0 1 10 0"/></svg>',
  rain: '<svg viewBox="0 0 24 24"><path d="M17.5 16H7a4.5 4.5 0 0 1-.4-8.98A6 6 0 0 1 18.2 8a4 4 0 0 1-.7 8Z"/><path d="M8 19v2M12 19v2M16 19v2"/></svg>',
  snow: '<svg viewBox="0 0 24 24"><path d="M17.5 16H7a4.5 4.5 0 0 1-.4-8.98A6 6 0 0 1 18.2 8a4 4 0 0 1-.7 8Z"/><path d="M8 20h.01M12 20h.01M16 20h.01"/></svg>',
  storm: '<svg viewBox="0 0 24 24"><path d="M17.5 15H7a4.5 4.5 0 0 1-.4-8.98A6 6 0 0 1 18.2 7a4 4 0 0 1-.7 8Z"/><path d="M13 15l-2 4h3l-2 3"/></svg>',
};

const OLED_SHIFT_PATTERN = [
  [0, 0],
  [2, -1],
  [4, 1],
  [5, -2],
  [3, 3],
  [1, 4],
  [-2, 3],
  [-4, 2],
  [-5, 0],
  [-4, -2],
  [-2, -4],
  [0, -3],
  [3, -3],
  [4, 0],
  [1, 2],
  [-1, -1],
];

function escapeHtml(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#039;");
}

function clamp(value) {
  const num = Number(value);
  if (!Number.isFinite(num)) return 0;
  return Math.min(100, Math.max(0, num));
}

function formatPercent(value, digits = 0) {
  return clamp(value).toFixed(digits) + "%";
}

function formatBytes(value, digits = 1) {
  const num = Number(value);
  if (!Number.isFinite(num) || num < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let amount = num;
  let unit = 0;
  while (amount >= 1024 && unit < units.length - 1) {
    amount /= 1024;
    unit += 1;
  }
  const precision = amount >= 100 || unit === 0 ? 0 : digits;
  return amount.toFixed(precision) + units[unit];
}

function formatCompactRate(value) {
  const num = Number(value);
  if (!Number.isFinite(num) || num <= 0) return "0B/s";
  const units = ["B/s", "K/s", "M/s", "G/s"];
  let amount = num;
  let unit = 0;
  while (amount >= 1024 && unit < units.length - 1) {
    amount /= 1024;
    unit += 1;
  }
  const precision = amount >= 10 || unit === 0 ? 0 : 1;
  return amount.toFixed(precision) + units[unit];
}

function formatDuration(seconds) {
  const total = Number(seconds);
  if (!Number.isFinite(total) || total < 0) return "";
  const mins = Math.floor(total / 60);
  const secs = Math.floor(total % 60);
  return String(mins).padStart(2, "0") + ":" + String(secs).padStart(2, "0");
}

function formatCompactReset(value) {
  if (!value) return "";
  const target = Date.parse(value);
  if (!Number.isFinite(target)) return "";
  const deltaMins = Math.max(0, Math.round((target - Date.now()) / 60_000));
  if (deltaMins <= 1) return "即将重置";
  if (deltaMins < 60) return deltaMins + "m";
  const hours = Math.round(deltaMins / 60);
  if (hours < 48) return hours + "h";
  return Math.round(hours / 24) + "d";
}

function formatCurrency(value, currency) {
  const num = Number(value);
  if (!Number.isFinite(num)) return "—";
  const symbol = currency === "CNY" ? "¥" : "$";
  return symbol + num.toFixed(2);
}

function formatTempPower(tempC, powerW) {
  const hasTemp = tempC !== null && tempC !== undefined && Number.isFinite(Number(tempC));
  const hasPower = powerW !== null && powerW !== undefined && Number.isFinite(Number(powerW));
  const tempText = hasTemp ? Math.round(Number(tempC)) + "°C" : "--°C";
  const powerText = hasPower ? Math.round(Number(powerW)) + "W" : "--W";
  return tempText + " · " + powerText;
}

function applyDynamicStyles(root) {
  root.querySelectorAll("[data-bar-width]").forEach((node) => {
    node.style.width = node.getAttribute("data-bar-width") || "0%";
  });
  root.querySelectorAll("[data-ring-offset]").forEach((node) => {
    node.style.strokeDashoffset = node.getAttribute("data-ring-offset") || "0";
  });
}

function updateClock() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const ss = String(now.getSeconds()).padStart(2, "0");
  const weekdays = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];
  el.clockHm.textContent = hh + ":" + mm;
  el.clockSec.textContent = ss;
  el.dateLabel.textContent =
    now.getMonth() + 1 + "月" + now.getDate() + "日 · " + weekdays[now.getDay()];
}

function renderWeather(weather, display) {
  if (display && display.showWeather === false) {
    el.weatherBlock.hidden = true;
    return;
  }
  if (!weather || weather.state === "disabled") {
    el.weatherBlock.hidden = true;
    return;
  }
  el.weatherBlock.hidden = false;
  if (weather.state !== "ready") {
    el.weatherIcon.innerHTML = WEATHER_ICONS.cloud;
    el.weatherTemp.textContent = "--°";
    el.weatherMeta.textContent = weather.message || "同步中";
    return;
  }
  el.weatherIcon.innerHTML = WEATHER_ICONS[weather.icon] || WEATHER_ICONS.cloud;
  el.weatherTemp.textContent =
    weather.temperatureC !== null && weather.temperatureC !== undefined
      ? Math.round(weather.temperatureC) + "°"
      : "--°";
  const parts = [];
  if (weather.city) parts.push(weather.city);
  if (weather.condition) parts.push(weather.condition);
  el.weatherMeta.textContent = parts.join(" · ");
}

function renderMedia(media, display) {
  if (display && display.showMedia === false) {
    el.mediaStrip.hidden = true;
    return;
  }
  el.mediaStrip.hidden = false;
  const eq = el.mediaStrip.querySelector(".media-eq");
  if (!media || !media.available) {
    eq.className = "media-eq idle";
    el.mediaTitle.textContent = "未在播放媒体";
    el.mediaSub.textContent = "Windows 媒体会话待机";
    el.mediaTime.textContent = "";
    el.mediaProgressTrack.hidden = true;
    return;
  }

  const isPlaying = media.status === "playing";
  eq.className = "media-eq " + (isPlaying ? "playing" : "paused");
  el.mediaTitle.textContent = media.title || "未知曲目";
  const subParts = [];
  if (media.artist) subParts.push(media.artist);
  if (media.sourceApp) subParts.push(media.sourceApp);
  if (!isPlaying) subParts.push("已暂停");
  el.mediaSub.textContent = subParts.join(" · ") || "正在播放";

  if (media.durationSeconds && media.durationSeconds > 0 && media.positionSeconds !== null) {
    el.mediaTime.textContent =
      formatDuration(media.positionSeconds) + " / " + formatDuration(media.durationSeconds);
    const pct = clamp((media.positionSeconds / media.durationSeconds) * 100);
    el.mediaProgressTrack.hidden = false;
    el.mediaProgressFill.style.width = pct.toFixed(1) + "%";
  } else {
    el.mediaTime.textContent = "";
    el.mediaProgressTrack.hidden = true;
  }
}

function ringSlotHtml(kind, label, valueText, percent, subText, compactVal = false, warn = false) {
  const pct = clamp(percent);
  const offset = RING_CIRCUMFERENCE * (1 - pct / 100);
  return (
    '<div class="ring-slot ' +
    kind +
    (warn ? " warn" : "") +
    '"><div class="gauge-box"><svg class="gauge-svg" viewBox="0 0 80 80" aria-hidden="true">' +
    '<circle class="gauge-track" cx="40" cy="40" r="' +
    RING_RADIUS +
    '"/><circle class="gauge-arc" cx="40" cy="40" r="' +
    RING_RADIUS +
    '" stroke-dasharray="' +
    RING_CIRCUMFERENCE.toFixed(2) +
    '" data-ring-offset="' +
    offset.toFixed(2) +
    '"/></svg><div class="gauge-center"><span class="gauge-val' +
    (compactVal ? " compact" : "") +
    '">' +
    escapeHtml(valueText) +
    '</span><span class="gauge-label">' +
    escapeHtml(label) +
    '</span></div></div><div class="ring-sub">' +
    escapeHtml(subText) +
    "</div></div>"
  );
}

function renderHardware(hardware) {
  const cpu = hardware.cpu || {};
  const gpu = Array.isArray(hardware.gpus) ? hardware.gpus[0] || null : null;
  const mem = hardware.memory || {};
  const net = hardware.network || {};

  const cpuPct = clamp(cpu.usagePercent);
  const gpuPct = gpu?.usagePercent !== null && gpu?.usagePercent !== undefined ? clamp(gpu.usagePercent) : 0;
  const gpuText = gpu?.usagePercent !== null && gpu?.usagePercent !== undefined ? formatPercent(gpuPct) : "—";
  const ramPct = clamp(mem.usagePercent);

  const downRate = Number(net.receivedBytesPerSecond) || 0;
  const upRate = Number(net.transmittedBytesPerSecond) || 0;
  const totalRate = downRate + upRate;
  const netPct = totalRate > 0 ? Math.min(100, (Math.log10(totalRate + 1024) / 8) * 100) : 0;

  const cpuSub = formatTempPower(cpu.temperatureC, cpu.powerWatts);
  const gpuSub = gpu ? formatTempPower(gpu.temperatureC, gpu.powerWatts) : "--°C · --W";
  const ramSub = formatBytes(mem.usedBytes, 1) + "/" + formatBytes(mem.totalBytes, 0);
  const netSub = "↓" + formatCompactRate(downRate) + " ↑" + formatCompactRate(upRate);

  el.hardwareStrip.innerHTML =
    ringSlotHtml("cpu", "CPU", formatPercent(cpuPct), cpuPct, cpuSub, false, cpuPct >= 88) +
    ringSlotHtml("gpu", "GPU", gpuText, gpuPct, gpuSub, false, gpuPct >= 88) +
    ringSlotHtml("ram", "RAM", formatPercent(ramPct), ramPct, ramSub, false, ramPct >= 88) +
    ringSlotHtml("net", "NET", formatCompactRate(totalRate), netPct, netSub, true, false);

  applyDynamicStyles(el.hardwareStrip);
}

function meterPriority(meter) {
  const key = String(meter?.key || "").toLowerCase();
  const label = String(meter?.label || "").toLowerCase();
  const joined = key + " " + label;
  if (
    joined.includes("rolling") ||
    joined.includes("5h") ||
    joined.includes("5小时") ||
    joined.includes("5 小时") ||
    joined.includes("fivehour") ||
    joined.includes("5-hour")
  ) {
    return 0;
  }
  if (joined.includes("daily") || joined.includes("每日")) return 1;
  if (joined.includes("weekly") || joined.includes("每周") || joined.includes("week")) return 2;
  if (joined.includes("monthly") || joined.includes("每月") || joined.includes("month")) return 3;
  return 4;
}

function sortMetersByPriority(meters) {
  if (!Array.isArray(meters)) return [];
  return [...meters].sort((a, b) => meterPriority(a) - meterPriority(b));
}

function shortWindowLabel(label) {
  return String(label || "")
    .replaceAll(" ", "")
    .replace(/^.*·/, "")
    .trim();
}

function barToneClass(remainingPercent) {
  if (remainingPercent <= 15) return " critical";
  if (remainingPercent <= 30) return " low";
  return "";
}

function pipsHtml(count, activeIndex) {
  if (count <= 1) return "";
  let html = '<span class="ai-pips" aria-hidden="true">';
  for (let i = 0; i < count; i += 1) {
    html += '<i class="' + (i === activeIndex ? "active" : "") + '"></i>';
  }
  return html + "</span>";
}

function aiRowHtml(kind, name, provider, valueText, barPercent, windowTag, subText, count, activeIndex) {
  const st = provider?.state || "error";
  const pct = clamp(barPercent);
  const tone = st === "connected" ? barToneClass(pct) : "";
  const switchable = count > 1 ? ' data-switchable="true"' : "";
  return (
    '<div class="ai-row" data-ai-provider="' +
    kind +
    '"' +
    switchable +
    '><div class="ai-name"><span class="ai-dot ' +
    st +
    '"></span><strong>' +
    escapeHtml(name) +
    "</strong>" +
    (windowTag ? '<span class="ai-window">' + escapeHtml(windowTag) + "</span>" : "") +
    pipsHtml(count, activeIndex) +
    '</div><div class="ai-bar ' +
    kind +
    tone +
    '"><span data-bar-width="' +
    pct.toFixed(1) +
    '%"></span></div><div class="ai-val">' +
    escapeHtml(valueText) +
    (subText ? "<small>" + escapeHtml(subText) + "</small>" : "") +
    "</div></div>"
  );
}

function renderAi(ai) {
  if (!ai) {
    el.aiList.innerHTML = '<div class="proc-empty">AI 服务等待刷新</div>';
    return;
  }

  const ds = ai.deepseek;
  const dsVal = ds?.state === "connected" ? formatCurrency(ds.totalBalance, ds.currency) : "未配置";
  const dsPct = ds?.state === "connected" ? (ds.balanceRatio ?? (ds.totalBalance > 0 ? 100 : 0)) : 0;

  const oc = ai.opencode;
  const ocMeters = sortMetersByPriority(oc?.meters);
  const ocIdx = ocMeters.length ? state.aiMeterIndex.opencode % ocMeters.length : 0;
  const ocPrimary = ocMeters[ocIdx] || null;
  const ocConnected = oc?.state === "connected" && ocPrimary;
  const ocVal = ocConnected ? formatPercent(ocPrimary.remainingPercent) : "未配置";
  const ocPct = ocConnected ? ocPrimary.remainingPercent : 0;
  const ocTag = ocConnected ? shortWindowLabel(ocPrimary.label) : "";
  const ocSub = ocConnected ? formatCompactReset(ocPrimary.resetsAt) : "";

  const ag = ai.antigravity;
  const agMeters = sortMetersByPriority(ag?.meters);
  const agIdx = agMeters.length ? state.aiMeterIndex.antigravity % agMeters.length : 0;
  const agPrimary = agMeters[agIdx] || null;
  const agConnected = ag?.state === "connected" && agPrimary;
  const agVal = agConnected ? formatPercent(agPrimary.remainingPercent) : "未检测";
  const agPct = agConnected ? agPrimary.remainingPercent : 0;
  const agTag = agConnected ? shortWindowLabel(agPrimary.label) : "";
  const agSub = agConnected ? formatCompactReset(agPrimary.resetsAt) : "";

  el.aiList.innerHTML =
    aiRowHtml("deepseek", "DeepSeek", ds, dsVal, dsPct, "", "", 1, 0) +
    aiRowHtml("opencode", "OpenCode", oc, ocVal, ocPct, ocTag, ocSub, ocMeters.length, ocIdx) +
    aiRowHtml(
      "antigravity",
      "Antigravity",
      ag,
      agVal,
      agPct,
      agTag,
      agSub,
      agMeters.length,
      agIdx,
    );

  applyDynamicStyles(el.aiList);
}

function effectiveProcessLayout(display) {
  if (window.innerWidth < 680) return "merged";
  return state.layoutOverride || display?.processLayout || "split";
}

function processRowsHtml(items, mode) {
  if (!Array.isArray(items) || !items.length) {
    return '<div class="proc-empty">采样中…</div>';
  }
  return items
    .slice(0, 5)
    .map((item) => {
      const val =
        mode === "cpu" ? formatPercent(item.cpuPercent, 1) : formatBytes(item.memoryBytes, 1);
      const bar = mode === "cpu" ? clamp(item.cpuPercent) : clamp(item.memoryPercent);
      const count = item.processCount > 1 ? " ×" + item.processCount : "";
      return (
        '<div class="proc-row"><span class="proc-name">' +
        escapeHtml(item.displayName + count) +
        '</span><span class="proc-val">' +
        escapeHtml(val) +
        '</span><div class="proc-bar ' +
        mode +
        '"><span data-bar-width="' +
        bar.toFixed(1) +
        '%"></span></div></div>'
      );
    })
    .join("");
}

function renderProcesses(hardware, display) {
  const layout = effectiveProcessLayout(display);
  const procs = hardware?.processes || { topCpu: [], topMemory: [] };
  el.processZone.className = "process-zone " + layout;

  if (layout === "merged") {
    const mode = state.mergedTab === "mem" ? "mem" : "cpu";
    const items = mode === "cpu" ? procs.topCpu : procs.topMemory;
    el.processZone.innerHTML =
      '<div class="proc-col"><header class="proc-head"><span class="zone-title">后台进程占用</span>' +
      '<div class="proc-tabs" role="tablist"><button class="proc-tab' +
      (mode === "cpu" ? " active" : "") +
      '" data-proc-tab="cpu" type="button">CPU</button><button class="proc-tab' +
      (mode === "mem" ? " active" : "") +
      '" data-proc-tab="mem" type="button">内存</button></div></header>' +
      '<div class="proc-list">' +
      processRowsHtml(items, mode) +
      "</div></div>";
  } else {
    el.processZone.innerHTML =
      '<div class="proc-col"><header class="proc-head"><span class="zone-title">CPU 占用</span></header>' +
      '<div class="proc-list">' +
      processRowsHtml(procs.topCpu, "cpu") +
      "</div></div>" +
      '<div class="proc-col"><header class="proc-head"><span class="zone-title">内存占用</span></header>' +
      '<div class="proc-list">' +
      processRowsHtml(procs.topMemory, "mem") +
      "</div></div>";
  }

  applyDynamicStyles(el.processZone);
  syncHudLabels(display);
}

function effectiveOledMode(display) {
  return state.oledOverride || display?.oledProtection || "standard";
}

function applyOledMode(display) {
  const mode = effectiveOledMode(display);
  document.body.classList.toggle("oled-strict", mode === "strict");
}

function syncHudLabels(display) {
  const layout = effectiveProcessLayout(display);
  el.lblLayout.textContent = layout === "merged" ? "单卡榜" : "双列榜";
  const oled = effectiveOledMode(display);
  el.lblOled.textContent = "防烧屏: " + (oled === "strict" ? "强效" : "标准");
  el.hudWakelog.textContent = state.wakeLock ? "常亮中" : "自动息屏";
}

function renderSnapshot(payload) {
  state.lastPayload = payload;
  state.lastSuccessAt = Date.now();
  document.body.classList.remove("stale");
  el.errorBanner.hidden = true;
  el.connDot.className = "conn-dot online";
  el.hostLabel.textContent = payload.hardware?.host?.hostName || "本机";

  applyOledMode(payload.display);
  renderWeather(payload.weather, payload.display);
  renderMedia(payload.media, payload.display);
  renderHardware(payload.hardware || {});
  renderAi(payload.ai);
  renderProcesses(payload.hardware, payload.display);
}

async function poll() {
  if (state.polling || document.hidden) return;
  if (!token) {
    el.connDot.className = "conn-dot error";
    el.errorBanner.hidden = false;
    el.errorBanner.textContent = "访问地址缺少 token，请重新扫描电脑端二维码。";
    return;
  }
  state.polling = true;
  try {
    const response = await fetch("/api/snapshot?token=" + encodeURIComponent(token), {
      cache: "no-store",
      headers: { Accept: "application/json" },
    });
    if (!response.ok) {
      throw new Error(
        response.status === 401 ? "访问令牌已失效，请重新扫码。" : "HTTP " + response.status,
      );
    }
    renderSnapshot(await response.json());
  } catch (error) {
    el.connDot.className = "conn-dot error";
    el.errorBanner.hidden = false;
    el.errorBanner.textContent = error instanceof Error ? error.message : String(error);
    if (!state.lastSuccessAt || Date.now() - state.lastSuccessAt > 5000) {
      document.body.classList.add("stale");
    }
  } finally {
    state.polling = false;
  }
}

function applyOledShift() {
  const shift = OLED_SHIFT_PATTERN[state.shiftIndex % OLED_SHIFT_PATTERN.length];
  document.documentElement.style.setProperty("--oled-shift-x", shift[0] + "px");
  document.documentElement.style.setProperty("--oled-shift-y", shift[1] + "px");
  state.shiftIndex += 1;
}

function scheduleOledDim() {
  window.clearTimeout(state.dimTimer);
  window.clearTimeout(state.restTimer);
  document.body.classList.remove("oled-dim", "oled-rest");
  const strict = document.body.classList.contains("oled-strict");
  state.dimTimer = window.setTimeout(
    () => document.body.classList.add("oled-dim"),
    strict ? 30_000 : 60_000,
  );
  state.restTimer = window.setTimeout(
    () => document.body.classList.add("oled-dim", "oled-rest"),
    strict ? 90_000 : 180_000,
  );
}

async function requestWakeLock() {
  if (!("wakeLock" in navigator) || document.hidden) return;
  try {
    state.wakeLock = await navigator.wakeLock.request("screen");
    state.wakeLock.addEventListener("release", () => {
      state.wakeLock = null;
      syncHudLabels(state.lastPayload?.display);
    });
    syncHudLabels(state.lastPayload?.display);
  } catch {
    state.wakeLock = null;
  }
}

function showHud() {
  el.hudOverlay.hidden = false;
  window.clearTimeout(state.hudTimer);
  state.hudTimer = window.setTimeout(() => {
    el.hudOverlay.hidden = true;
  }, 4000);
}

function fullscreenElement() {
  return document.fullscreenElement || document.webkitFullscreenElement || null;
}

function syncFullscreenButton() {
  const active = !!fullscreenElement();
  el.btnFullscreen.setAttribute("aria-pressed", String(active));
  el.lblFullscreen.textContent = active ? "退出全屏" : "全屏";
}

function waitMs(ms) {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function waitForViewportSettle(timeoutMs) {
  return new Promise((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      window.removeEventListener("orientationchange", finish);
      window.removeEventListener("resize", finish);
      resolve();
    };
    window.addEventListener("orientationchange", finish, { once: true });
    window.addEventListener("resize", finish, { once: true });
    window.setTimeout(finish, timeoutMs);
  });
}

async function requestLandscapeLock() {
  try {
    if (screen.orientation && typeof screen.orientation.lock === "function") {
      await screen.orientation.lock("landscape-primary");
    }
  } catch {
    // CSS portrait-to-landscape 90deg rotation acts as fallback.
  }
}

async function toggleFullscreen() {
  if (state.fullscreenBusy) return;
  state.fullscreenBusy = true;
  el.hudOverlay.hidden = true;
  document.body.classList.add("fs-transition");
  await waitMs(90);

  try {
    if (fullscreenElement()) {
      try {
        screen.orientation?.unlock?.();
      } catch {
        // Ignore unlock errors on unsupported browsers.
      }
      const exit = document.exitFullscreen || document.webkitExitFullscreen;
      if (exit) await exit.call(document);
      await waitForViewportSettle(180);
    } else {
      const root = document.documentElement;
      const req = root.requestFullscreen || root.webkitRequestFullscreen;
      if (req) await req.call(root);
      await requestLandscapeLock();
      await waitForViewportSettle(200);
    }
  } catch {
    // Ignore unsupported fullscreen errors silently in companion mode.
  } finally {
    syncFullscreenButton();
    document.body.classList.remove("fs-transition");
    state.fullscreenBusy = false;
  }
}

document.addEventListener("click", (event) => {
  const target = event.target;
  if (target instanceof Element) {
    const aiRow = target.closest("[data-ai-provider]");
    if (aiRow) {
      const provider = aiRow.getAttribute("data-ai-provider");
      if (provider === "opencode" || provider === "antigravity") {
        const meters = state.lastPayload?.ai?.[provider]?.meters;
        if (Array.isArray(meters) && meters.length > 1) {
          state.aiMeterIndex[provider] = (state.aiMeterIndex[provider] + 1) % meters.length;
          renderAi(state.lastPayload.ai);
          return;
        }
      }
    }

    const tabBtn = target.closest("[data-proc-tab]");
    if (tabBtn) {
      state.mergedTab = tabBtn.getAttribute("data-proc-tab") || "cpu";
      localStorage.setItem("sysai_merged_tab", state.mergedTab);
      if (state.lastPayload) {
        renderProcesses(state.lastPayload.hardware, state.lastPayload.display);
      }
      return;
    }
    if (target.closest("#hud-pill")) {
      showHud();
      return;
    }
  }
  if (el.hudOverlay.hidden) {
    showHud();
  } else {
    el.hudOverlay.hidden = true;
  }
});

el.btnFullscreen.addEventListener("click", (event) => {
  event.stopPropagation();
  void toggleFullscreen();
});

el.btnLayout.addEventListener("click", () => {
  const current = effectiveProcessLayout(state.lastPayload?.display);
  const next = current === "split" ? "merged" : "split";
  state.layoutOverride = next;
  localStorage.setItem("sysai_proc_layout", next);
  if (state.lastPayload) {
    renderProcesses(state.lastPayload.hardware, state.lastPayload.display);
  }
  showHud();
});

el.btnOled.addEventListener("click", () => {
  const current = effectiveOledMode(state.lastPayload?.display);
  const next = current === "standard" ? "strict" : "standard";
  state.oledOverride = next;
  localStorage.setItem("sysai_oled_mode", next);
  applyOledMode(state.lastPayload?.display);
  scheduleOledDim();
  syncHudLabels(state.lastPayload?.display);
  showHud();
});

for (const name of ["pointerdown", "touchstart", "keydown"]) {
  document.addEventListener(
    name,
    () => {
      scheduleOledDim();
      void requestWakeLock();
    },
    { passive: true },
  );
}

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) {
    void poll();
    void requestWakeLock();
  }
});

document.addEventListener("fullscreenchange", syncFullscreenButton);
document.addEventListener("webkitfullscreenchange", syncFullscreenButton);
window.addEventListener("resize", () => {
  if (state.lastPayload) {
    renderProcesses(state.lastPayload.hardware, state.lastPayload.display);
  }
});

updateClock();
applyOledShift();
scheduleOledDim();
syncFullscreenButton();
syncHudLabels(null);
void requestWakeLock();
void poll();
window.setInterval(updateClock, 1000);
window.setInterval(poll, 1000);
window.setInterval(applyOledShift, 30_000);
