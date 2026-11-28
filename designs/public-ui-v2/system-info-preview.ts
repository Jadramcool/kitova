import { createApp } from "vue";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../src/styles/tokens.css";
import "../../src/styles/base.css";
import { initTheme } from "../../src/composables/useTheme";

const gib = 1024 ** 3;
const theme = new URLSearchParams(location.search).get("theme");
if (theme === "light" || theme === "dark") {
  localStorage.setItem("kitova.theme", theme);
}
initTheme();
const snapshot = {
  hostName: "jay",
  osName: "Windows",
  osVersion: "11 (26200)",
  kernelVersion: "26200",
  architecture: "x86_64",
  uptimeSecs: 15826,
  bootTimeSecs: 1793449115,
  sampledAtMs: Date.now(),
  cpu: {
    brand: "13th Gen Intel(R) Core(TM) i9-13900H",
    vendor: "GenuineIntel",
    physicalCores: 14,
    logicalCores: 20,
    currentFrequencyMhz: 3369,
    utilityPercent: 28.8,
    busyPercent: 18.7,
    powerWatts: 30.9,
    temperatureC: 47.6,
  },
  memory: {
    totalBytes: 31.63 * gib,
    usedBytes: 22.79 * gib,
    availableBytes: 8.84 * gib,
    usagePercent: 72.1,
    swapTotalBytes: 34 * gib,
    swapUsedBytes: 1.7 * gib,
  },
  memoryConsumers: [
    { pid: 18432, name: "chrome.exe", memoryBytes: 2.1 * gib, memoryPercent: 6.7 },
    { pid: 12480, name: "Code.exe", memoryBytes: 1.5 * gib, memoryPercent: 4.8 },
    { pid: 22104, name: "kitova.exe", memoryBytes: 420 * 1024 ** 2, memoryPercent: 1.3 },
  ],
  gpus: [
    {
      name: "NVIDIA GeForce RTX 4070 Laptop GPU",
      vendor: "NVIDIA Corporation",
      driverVersion: "32.0.16.1656",
      usagePercent: 17.6,
      totalMemoryBytes: 7.76 * gib,
      usedMemoryBytes: 2.1 * gib,
      memoryUsagePercent: 27,
      temperatureC: 68,
      powerWatts: 52.4,
    },
    {
      name: "Intel(R) Iris(R) Xe Graphics",
      vendor: "Intel Corporation",
      driverVersion: "31.0.101.4502",
      usagePercent: 4.2,
      totalMemoryBytes: 128 * 1024 ** 2,
      usedMemoryBytes: 42 * 1024 ** 2,
      memoryUsagePercent: 33,
      temperatureC: null,
      powerWatts: null,
    },
  ],
  battery: {
    present: true,
    chargePercent: 79,
    acOnline: true,
    charging: true,
    discharging: false,
    powerWatts: 11.7,
    estimatedSecs: 4_264,
    healthPercent: 73.3,
    designCapacityMwh: 90_001,
    fullChargeCapacityMwh: 66_006,
    remainingCapacityMwh: 52_145,
    maxCapacityMwh: 66_006,
  },
  networks: [
    {
      name: "以太网 3",
      ipv4: ["192.168.31.182"],
      receiveBytesPerSec: 3190,
      transmitBytesPerSec: 1410,
      totalReceivedBytes: 14081063511,
      totalTransmittedBytes: 1312641860,
      linkSpeedBps: 1_000_000_000,
    },
    {
      name: "vEthernet (WSL)",
      ipv4: ["172.27.208.1"],
      receiveBytesPerSec: 0,
      transmitBytesPerSec: 0,
      totalReceivedBytes: 11194,
      totalTransmittedBytes: 167457,
      linkSpeedBps: 10_000_000_000,
    },
  ],
  displays: [
    {
      name: "Generic PnP Monitor",
      deviceId: "\\\\.\\DISPLAY5",
      primary: true,
      width: 3840,
      height: 2160,
      refreshHz: 165,
      scalePercent: 100,
      positionX: 0,
      positionY: 0,
      bitsPerPixel: 32,
      maxRefreshHz: 165,
      orientation: "landscape",
      outputTechnology: "HDMI",
      hdrEnabled: true,
      bitsPerColor: 10,
      adapterVendor: "NVIDIA",
    },
    {
      name: "Generic PnP Monitor",
      deviceId: "\\\\.\\DISPLAY1",
      primary: false,
      width: 2560,
      height: 1600,
      refreshHz: 240,
      scalePercent: 100,
      positionX: -2560,
      positionY: 0,
      bitsPerPixel: 32,
      maxRefreshHz: 240,
      orientation: "landscape",
      outputTechnology: "DisplayPort",
      hdrEnabled: false,
      bitsPerColor: 10,
      adapterVendor: "Intel",
    },
  ],
  disks: [
    {
      name: "C:\\",
      mountPoint: "C:\\",
      fileSystem: "NTFS",
      kind: "SSD",
      totalBytes: 952.8 * gib,
      usedBytes: 638.5 * gib,
      availableBytes: 314.3 * gib,
      usagePercent: 67,
      removable: false,
    },
    {
      name: "存储",
      mountPoint: "D:\\",
      fileSystem: "NTFS",
      kind: "SSD",
      totalBytes: 1.9 * 1024 ** 4,
      usedBytes: 1.54 * 1024 ** 4,
      availableBytes: 360.2 * gib,
      usagePercent: 81.1,
      removable: false,
    },
    {
      name: "文档",
      mountPoint: "E:\\",
      fileSystem: "NTFS",
      kind: "磁盘",
      totalBytes: 119.2 * gib,
      usedBytes: 0.2 * gib,
      availableBytes: 119 * gib,
      usagePercent: 0.1,
      removable: true,
    },
  ],
  warnings: [],
};

const batteryPreview = new URLSearchParams(location.search).get("battery");
if (batteryPreview === "discharging") {
  Object.assign(snapshot.battery, {
    acOnline: false,
    charging: false,
    discharging: true,
    powerWatts: 69.7,
    estimatedSecs: 2_340,
    remainingCapacityMwh: 50_180,
  });
}

mockWindows("system-info");
let previewTick = 0;
const nvidiaLoads = [17.6, 22.4, 35.1, 48.7, 61.2, 54.8, 42.3, 29.6, 18.4];
const intelLoads = [4.2, 7.8, 12.4, 8.1, 5.6, 3.8, 6.9, 9.2, 5.4];

function livePreviewSnapshot() {
  const next = structuredClone(snapshot);
  previewTick += 1;
  next.sampledAtMs = Date.now();
  if (next.gpus[0]) {
    next.gpus[0].usagePercent = nvidiaLoads[previewTick % nvidiaLoads.length];
    next.gpus[0].temperatureC = 68 + (previewTick % 5);
    next.gpus[0].powerWatts = 52.4 + (previewTick % 6) * 1.8;
  }
  if (next.gpus[1]) {
    next.gpus[1].usagePercent = intelLoads[previewTick % intelLoads.length];
  }
  return next;
}

mockIPC(
  (command, payload) => {
    if (command === "system_info_snapshot") return livePreviewSnapshot();
    if (command === "network_speed_test") {
      const provider = String((payload as { provider?: unknown } | undefined)?.provider ?? "baidu");
      const speeds = {
        baidu: 286.4,
        github: 82.7,
        youtube: 154.2,
        custom: 428.6,
      } as const;
      const urls = {
        baidu: "https://www.baidu.com/",
        github: "https://github.com/",
        youtube: "https://www.youtube.com/",
        custom: "https://example.com/large-file.bin",
      } as const;
      const key = provider in speeds ? (provider as keyof typeof speeds) : "baidu";
      return {
        provider: key,
        requestedUrl: urls[key],
        finalUrl: urls[key],
        statusCode: 200,
        ttfbMs: key === "youtube" ? 164 : key === "github" ? 96 : 42,
        elapsedMs: key === "github" ? 4_820 : 3_280,
        downloadedBytes: key === "github" ? 3.2 * 1024 ** 2 : 5.8 * 1024 ** 2,
        contentLengthBytes: null,
        downloadMbps: speeds[key],
        stopReason: "completed",
        startedAtMs: Date.now() - 4_900,
        finishedAtMs: Date.now(),
      };
    }
    if (command === "plugin:window|is_maximized") return false;
    return null;
  },
  { shouldMockEvents: true },
);

window.location.hash = "#/system-info";
const { default: App } = await import("../../src/App.vue");
createApp(App).mount("#app");

if (new URLSearchParams(location.search).get("memory") === "processes") {
  window.setTimeout(() => {
    document.querySelectorAll<HTMLButtonElement>(".memory-tabs button")[1]?.click();
  }, 100);
}
