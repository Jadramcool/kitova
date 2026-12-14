const token = new URLSearchParams(window.location.search).get("token") || "";
const elements = {
  hostLine: document.getElementById("host-line"),
  clock: document.getElementById("clock"),
  connection: document.getElementById("connection-pill"),
  updated: document.getElementById("updated-line"),
  uptime: document.getElementById("uptime"),
  latency: document.getElementById("sample-latency"),
  error: document.getElementById("error-banner"),
  resources: document.getElementById("resource-grid"),
  services: document.getElementById("service-stack"),
  providerCount: document.getElementById("provider-count"),
  fullscreenButton: document.getElementById("fullscreen-button"),
};

const history = {
  cpu: [],
  gpu: [],
  memory: [],
};

const icons = {
  cpu: '<svg viewBox="0 0 24 24"><rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 1v5M15 1v5M9 18v5M15 18v5M1 9h5M1 15h5M18 9h5M18 15h5"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/></svg>',
  gpu: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="12" r="3"/><path d="M14 9h4M14 12h4M14 15h3M6 2v3M10 2v3M14 2v3M18 2v3M6 19v3M10 19v3M14 19v3M18 19v3"/></svg>',
  memory: '<svg viewBox="0 0 24 24"><rect x="3" y="7" width="18" height="10" rx="2"/><path d="M7 7V4M11 7V4M15 7V4M19 7V4M7 17v3M11 17v3M15 17v3M19 17v3M7 11h10M7 14h6"/></svg>',
  network: '<svg viewBox="0 0 24 24"><circle cx="9" cy="18" r="2"/><circle cx="18" cy="15" r="2"/><circle cx="9" cy="5" r="2"/><path d="M9 7v9M11 17l5-1.5M11 6.5l5 7"/></svg>',
};

let polling = false;
let lastSuccessAt = 0;

function escapeHtml(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#039;");
}

function clamp(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return 0;
  return Math.min(100, Math.max(0, number));
}

function formatPercent(value, digits) {
  const precision = Number.isInteger(digits) ? digits : 0;
  return clamp(value).toFixed(precision) + "%";
}

function formatBytes(value, digits) {
  const number = Number(value);
  if (!Number.isFinite(number) || number < 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let amount = number;
  let unit = 0;
  while (amount >= 1024 && unit < units.length - 1) {
    amount /= 1024;
    unit += 1;
  }
  const precision = amount >= 100 || unit === 0 ? 0 : Number.isInteger(digits) ? digits : 1;
  return amount.toFixed(precision) + " " + units[unit];
}

function formatRate(value) {
  return formatBytes(value, 1) + "/s";
}

function formatFrequency(mhz) {
  const value = Number(mhz);
  if (!Number.isFinite(value) || value <= 0) return "—";
  return value >= 1000 ? (value / 1000).toFixed(2) + " GHz" : Math.round(value) + " MHz";
}

function formatCurrency(value, currency) {
  const number = Number(value);
  if (!Number.isFinite(number)) return "—";
  try {
    return new Intl.NumberFormat(currency === "CNY" ? "zh-CN" : "en-US", {
      style: "currency",
      currency: currency || "USD",
      maximumFractionDigits: 2,
    }).format(number);
  } catch {
    return (currency || "USD") + " " + number.toFixed(2);
  }
}

function formatTime(timestamp) {
  if (!timestamp) return "—";
  return new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  }).format(new Date(timestamp));
}

function formatUptime(seconds) {
  const value = Number(seconds);
  if (!Number.isFinite(value) || value <= 0) return "运行 —";
  const days = Math.floor(value / 86400);
  const hours = Math.floor((value % 86400) / 3600);
  const minutes = Math.floor((value % 3600) / 60);
  if (days) return "运行 " + days + "天 " + hours + "小时";
  if (hours) return "运行 " + hours + "小时 " + minutes + "分";
  return "运行 " + minutes + "分钟";
}

function ringSvg(value, className) {
  const percent = clamp(value);
  const radius = 27;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - percent / 100);
  return (
    '<svg class="' +
    (className || "service-ring") +
    '" viewBox="0 0 64 64" aria-hidden="true">' +
    '<circle class="ring-track" cx="32" cy="32" r="' +
    radius +
    '"/>' +
    '<circle class="ring-value" cx="32" cy="32" r="' +
    radius +
    '" stroke-dasharray="' +
    circumference.toFixed(3) +
    '" stroke-dashoffset="' +
    offset.toFixed(3) +
    '" transform="rotate(-90 32 32)"/>' +
    '<text class="ring-label" x="32" y="35">' +
    formatPercent(percent) +
    "</text></svg>"
  );
}

function sparkline(values, maxValue) {
  const source = values.length ? values.slice(-32) : [0, 0];
  const width = 180;
  const height = 44;
  const padding = 3;
  const observedMax = Math.max(1, ...source.map((value) => Number(value) || 0));
  const max = Number.isFinite(maxValue) && maxValue > 0 ? maxValue : observedMax * 1.18;
  const points = source.map((value, index) => {
    const x = padding + (index / Math.max(1, source.length - 1)) * (width - padding * 2);
    const y = height - padding - (Number(value) / max) * (height - padding * 2);
    return [x, y];
  });
  const line = points
    .map((point, index) => (index === 0 ? "M" : "L") + point[0].toFixed(1) + " " + point[1].toFixed(1))
    .join(" ");
  const first = points[0];
  const last = points[points.length - 1];
  const area = line + " L" + last[0].toFixed(1) + " " + height + " L" + first[0].toFixed(1) + " " + height + " Z";
  return (
    '<svg class="sparkline" viewBox="0 0 180 44" preserveAspectRatio="none" aria-hidden="true">' +
    '<path class="spark-area" d="' +
    area +
    '"/><path class="spark-line" d="' +
    line +
    '"/></svg>'
  );
}

function resourceCard(kind, title, subtitle, value, subline, values, maxValue) {
  const visual =
    kind === "memory"
      ? '<div class="card-progress" aria-label="内存使用率"><span style="width:' +
        formatPercent(parseFloat(value)) +
        '"></span></div>'
      : sparkline(values, maxValue);
  return (
    '<article class="resource-card ' +
    kind +
    '">' +
    '<div class="card-top"><span class="card-icon">' +
    icons[kind] +
    '</span><div class="card-title"><strong>' +
    escapeHtml(title) +
    "</strong><span>" +
    escapeHtml(subtitle) +
    "</span></div></div>" +
    '<div class="metric-row"><div class="metric-copy"><div class="metric-value">' +
    escapeHtml(value) +
    '</div><div class="metric-sub">' +
    subline +
    "</div></div></div>" +
    visual +
    "</article>"
  );
}

function renderResources(hardware) {
  const cpu = hardware.cpu || {};
  const memory = hardware.memory || {};
  const gpus = Array.isArray(hardware.gpus) ? hardware.gpus : [];
  const gpu = gpus[0] || null;
  const network = hardware.network || {};
  const disks = Array.isArray(hardware.disks) ? hardware.disks : [];
  const disk = disks[0] || null;

  history.cpu.push(Number(cpu.usagePercent) || 0);
  history.gpu.push(Number(gpu?.usagePercent) || 0);
  history.memory.push(Number(memory.usagePercent) || 0);
  Object.keys(history).forEach((key) => {
    history[key] = history[key].slice(-32);
  });

  const cpuSub =
    "<span>" +
    formatFrequency(cpu.frequencyMhz) +
    "</span><span>" +
    (cpu.temperatureC ? Math.round(cpu.temperatureC) + "°C" : cpu.logicalCores + " 线程") +
    "</span>";
  const gpuSub = gpu
    ? "<span>" +
      (gpu.memoryUsagePercent !== null ? formatPercent(gpu.memoryUsagePercent) + " VRAM" : "利用率") +
      "</span><span>" +
      formatBytes(gpu.usedMemoryBytes) +
      "</span>"
    : "<span>驱动未暴露 GPU 指标</span>";
  const memorySub =
    "<span>" +
    formatBytes(memory.usedBytes) +
    " / " +
    formatBytes(memory.totalBytes) +
    "</span><span>" +
    formatPercent(memory.usagePercent) +
    " 使用中</span>";

  elements.resources.innerHTML =
    resourceCard("cpu", "CPU", cpu.brand || "处理器", formatPercent(cpu.usagePercent), cpuSub, history.cpu, 100) +
    resourceCard(
      "gpu",
      "GPU",
      gpu?.name || "未检测到 GPU",
      gpu?.usagePercent !== null && gpu?.usagePercent !== undefined ? formatPercent(gpu.usagePercent) : "—",
      gpuSub,
      history.gpu,
      100,
    ) +
    resourceCard("memory", "RAM", "物理内存", formatPercent(memory.usagePercent), memorySub, history.memory, 100) +
    '<article class="resource-card network"><div class="card-top"><span class="card-icon">' +
    icons.network +
    '</span><div class="card-title"><strong>NET</strong><span>网络与磁盘</span></div></div>' +
    '<div class="rate-stack"><div class="rate-line"><i>↓</i><strong>' +
    escapeHtml(formatRate(network.receivedBytesPerSecond)) +
    '</strong><span>下载</span></div><div class="rate-line"><i>↑</i><strong>' +
    escapeHtml(formatRate(network.transmittedBytesPerSecond)) +
    '</strong><span>上传</span></div></div>' +
    '<div class="disk-line"><span>' +
    escapeHtml(disk ? disk.name : "磁盘") +
    "</span><strong>" +
    formatPercent(disk?.usagePercent) +
    '</strong><div class="card-progress"><span style="width:' +
    formatPercent(disk?.usagePercent) +
    '"></span></div></div></article>';
}

function providerBadge(provider) {
  const state = provider?.state || "error";
  if (state === "connected") return '<span class="status-badge ok"><i></i>在线</span>';
  if (state === "unconfigured") return '<span class="status-badge warn"><i></i>待配置</span>';
  if (state === "disabled") return '<span class="status-badge"><i></i>停用</span>';
  return '<span class="status-badge err"><i></i>异常</span>';
}

function serviceEmpty(message, action) {
  return (
    '<div class="service-empty"><strong>' +
    escapeHtml(message || "暂无数据") +
    "</strong><span>" +
    escapeHtml(action || "请在电脑端检查服务配置。") +
    "</span></div>"
  );
}

function compactProgress(label, value, hint) {
  return (
    '<div class="service-progress-row"><span>' +
    escapeHtml(label) +
    "</span><div class=\"service-progress\"><span style=\"width:" +
    formatPercent(value) +
    '"></span></div><strong>' +
    escapeHtml(hint) +
    "</strong></div>"
  );
}

function deepseekCard(provider) {
  const connected = provider?.state === "connected";
  const body = connected
    ? '<div class="service-main"><div class="service-main-copy"><div class="service-value">' +
      escapeHtml(formatCurrency(provider.totalBalance, provider.currency)) +
      '</div><div class="service-caption">账户余额 · ' +
      (provider.minimumBalance !== null
        ? "提醒线 " + escapeHtml(formatCurrency(provider.minimumBalance, provider.currency))
        : "未设置提醒线") +
      "</div></div>" +
      ringSvg(provider.balanceRatio || 0) +
      "</div>"
    : serviceEmpty(provider?.message || "DeepSeek 暂无数据", "在电脑端填入 DeepSeek API Key 后自动读取余额。");
  return (
    '<article class="service-card deepseek"><div class="service-head"><span class="service-icon">DS</span>' +
    '<div class="service-heading-copy"><strong>DeepSeek API</strong><span>余额与安全线</span></div>' +
    providerBadge(provider) +
    "</div>" +
    body +
    "</article>"
  );
}

function meterServiceCard(kind, mark, title, subtitle, provider, mode) {
  const meters = Array.isArray(provider?.meters) ? provider.meters : [];
  const primary =
    mode === "opencode" ? meters.find((meter) => meter.key === "monthly") || meters[0] : meters[0];
  const connected = provider?.state === "connected" && primary;
  const value = connected ? formatPercent(primary.remainingPercent) : "—";
  const label = mode === "opencode" ? "月额度" : primary?.label || "模型额度";
  const caption = connected
    ? mode === "opencode"
      ? escapeHtml(provider.planLabel || "OpenCode Go") + " · " + escapeHtml(primary.label + "剩余")
      : escapeHtml(primary.label) + " · agy CLI"
    : provider?.message || title + " 暂无数据";
  const body = connected
    ? '<div class="service-main"><div class="service-main-copy"><div class="service-value">' +
      value +
      ' <small>剩余</small></div><div class="service-caption">' +
      caption +
      "</div></div></div>" +
      compactProgress(label, primary.remainingPercent, formatPercent(primary.remainingPercent))
    : serviceEmpty(caption, mode === "opencode" ? "使用有 Usage Read 权限的 Console API Key。" : "安装并登录 Antigravity CLI v1.5.22+。");
  return (
    '<article class="service-card ' +
    kind +
    '"><div class="service-head"><span class="service-icon">' +
    mark +
    '</span><div class="service-heading-copy"><strong>' +
    escapeHtml(title) +
    "</strong><span>" +
    escapeHtml(subtitle) +
    "</span></div>" +
    providerBadge(provider) +
    "</div>" +
    body +
    "</article>"
  );
}

function renderServices(ai) {
  if (!ai) {
    elements.services.innerHTML = serviceEmpty("AI 服务尚未刷新");
    elements.providerCount.textContent = "0 / 3 已连接";
    return;
  }
  const providers = [ai.deepseek, ai.opencode, ai.antigravity];
  const connected = providers.filter((provider) => provider?.state === "connected").length;
  elements.providerCount.textContent = connected + " / 3 已连接";
  elements.services.innerHTML =
    deepseekCard(ai.deepseek) +
    meterServiceCard("opencode", "OC", "OpenCode Go", "5 小时 / 周 / 月额度", ai.opencode, "opencode") +
    meterServiceCard("antigravity", "AG", "Gemini Anti-gravity", "模型组配额", ai.antigravity, "antigravity");
}

function setConnection(state, label) {
  elements.connection.classList.remove("online", "error");
  if (state === "online") elements.connection.classList.add("online");
  if (state === "error") elements.connection.classList.add("error");
  const text = elements.connection.querySelector("span");
  if (text) text.textContent = label;
}

function showError(message) {
  const text = message || "";
  elements.error.hidden = !text;
  elements.error.textContent = text;
}

function renderSnapshot(payload) {
  const hardware = payload.hardware;
  lastSuccessAt = Date.now();
  document.body.classList.remove("stale");
  showError("");
  setConnection("online", "已连接");
  elements.hostLine.textContent = hardware.host.hostName + " · " + hardware.host.osName;
  elements.updated.textContent = formatTime(hardware.sampledAtMs) + " · " + hardware.sampleDurationMs + " ms";
  elements.uptime.textContent = formatUptime(hardware.host.uptimeSeconds);
  elements.latency.textContent = "采样 " + hardware.sampleDurationMs + " ms";
  renderResources(hardware);
  renderServices(payload.ai);
}

async function poll() {
  if (polling || document.hidden) return;
  if (!token) {
    setConnection("error", "缺少令牌");
    showError("访问地址缺少 token，请重新扫描电脑端二维码。");
    return;
  }
  polling = true;
  try {
    const response = await fetch("/api/snapshot?token=" + encodeURIComponent(token), {
      cache: "no-store",
      headers: { Accept: "application/json" },
    });
    if (!response.ok) {
      throw new Error(response.status === 401 ? "访问令牌无效或已失效，请重新扫码。" : "电脑端返回 HTTP " + response.status);
    }
    renderSnapshot(await response.json());
  } catch (error) {
    setConnection("error", "已断开");
    showError(error instanceof Error ? error.message : String(error));
    if (!lastSuccessAt || Date.now() - lastSuccessAt > 5000) {
      document.body.classList.add("stale");
    }
  } finally {
    polling = false;
  }
}

function updateClock() {
  elements.clock.textContent = new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(new Date());
}

const OLED_SHIFT_PATTERN = [
  [0, 0], [1, -1], [-1, 1], [2, 1], [-2, -1], [1, 2], [-1, -2], [0, 0],
];
let oledShiftIndex = 0;
let oledDimTimer;
let oledRestTimer;

function applyOledShift() {
  const shift = OLED_SHIFT_PATTERN[oledShiftIndex % OLED_SHIFT_PATTERN.length];
  document.documentElement.style.setProperty("--oled-shift-x", shift[0] + "px");
  document.documentElement.style.setProperty("--oled-shift-y", shift[1] + "px");
  oledShiftIndex += 1;
}

function scheduleOledDim() {
  window.clearTimeout(oledDimTimer);
  window.clearTimeout(oledRestTimer);
  document.body.classList.remove("oled-dim", "oled-rest");
  oledDimTimer = window.setTimeout(() => document.body.classList.add("oled-dim"), 60_000);
  oledRestTimer = window.setTimeout(() => {
    document.body.classList.add("oled-dim", "oled-rest");
  }, 240_000);
}

function startOledCare() {
  document.documentElement.dataset.oledCare = "active";
  applyOledShift();
  window.setInterval(applyOledShift, 45_000);
  for (const eventName of ["pointerdown", "touchstart", "keydown"]) {
    document.addEventListener(eventName, scheduleOledDim, { passive: true });
  }
  scheduleOledDim();
}

function fullscreenElement() {
  return document.fullscreenElement || document.webkitFullscreenElement || null;
}

function syncFullscreenButton() {
  const active = !!fullscreenElement();
  elements.fullscreenButton.classList.toggle("active", active);
  elements.fullscreenButton.setAttribute("aria-pressed", String(active));
  elements.fullscreenButton.setAttribute("aria-label", active ? "退出全屏" : "一键全屏");
  const label = elements.fullscreenButton.querySelector("span");
  if (label) label.textContent = active ? "退出" : "全屏";
}

async function toggleFullscreen() {
  try {
    if (fullscreenElement()) {
      const exit = document.exitFullscreen || document.webkitExitFullscreen;
      if (exit) await exit.call(document);
    } else {
      const root = document.documentElement;
      const request = root.requestFullscreen || root.webkitRequestFullscreen;
      if (!request) {
        throw new Error("当前浏览器不支持一键全屏");
      }
      await request.call(root);
      await requestLandscapeLock();
    }
  } catch (error) {
    showError(error instanceof Error ? error.message : String(error));
    window.setTimeout(() => showError(""), 4000);
  } finally {
    syncFullscreenButton();
  }
}

async function requestLandscapeLock() {
  try {
    if (screen.orientation && typeof screen.orientation.lock === "function") {
      await screen.orientation.lock("landscape-primary");
    }
  } catch {
    // CSS 横屏布局是 iOS Safari 和不支持方向锁浏览器的兜底。
  }
}

updateClock();
startOledCare();
void requestLandscapeLock();
document.addEventListener("pointerdown", () => void requestLandscapeLock(), { once: true });
void poll();
window.setInterval(updateClock, 1000);
window.setInterval(poll, 1000);
document.addEventListener("visibilitychange", () => {
  if (!document.hidden) void poll();
});
window.addEventListener("online", () => void poll());
elements.fullscreenButton.addEventListener("click", () => void toggleFullscreen());
document.addEventListener("fullscreenchange", syncFullscreenButton);
document.addEventListener("webkitfullscreenchange", syncFullscreenButton);
syncFullscreenButton();
