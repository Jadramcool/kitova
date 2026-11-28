import { describe, expect, it } from "vitest";
import {
  batteryEstimateLabel,
  batteryPowerLabel,
  batterySourceLabel,
  batteryStateLabel,
  buildSystemInfoSummary,
  buildSparkline,
  formatBatteryEstimate,
  formatBatteryHealth,
  formatBatteryPower,
  formatBytes,
  formatDuration,
  formatFrequency,
  formatLatency,
  formatLinkSpeed,
  formatMbps,
  formatRate,
  formatUptime,
  loadLabel,
  loadTone,
  shortDisplayId,
  sortDisks,
} from "./systemInfo";
import type { SystemDiskInfo, SystemInfoSnapshot } from "../types/systemInfo";

describe("system info formatting", () => {
  it("formats byte capacities without trailing zeroes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1024 ** 3)).toBe("1 GB");
    expect(formatBytes(1.5 * 1024 ** 3)).toBe("1.5 GB");
    expect(formatBytes(2 * 1024 ** 4)).toBe("2 TB");
  });

  it("formats uptime with at most two useful units", () => {
    expect(formatUptime(0)).toBe("不足 1 分钟");
    expect(formatUptime(59)).toBe("不足 1 分钟");
    expect(formatUptime(60)).toBe("1 分钟");
    expect(formatUptime(3_900)).toBe("1 小时 5 分钟");
    expect(formatUptime(90_000)).toBe("1 天 1 小时");
  });

  it("uses warning and danger only for high load", () => {
    expect(loadTone(84.9)).toBe("normal");
    expect(loadTone(85)).toBe("warning");
    expect(loadTone(95)).toBe("danger");
    expect(loadLabel(85)).toBe("偏高");
    expect(loadLabel(95)).toBe("紧张");
  });

  it("sorts fixed disks before removable volumes", () => {
    const disk = (mountPoint: string, removable: boolean): SystemDiskInfo => ({
      name: mountPoint,
      mountPoint,
      fileSystem: "NTFS",
      kind: "SSD",
      totalBytes: 1,
      usedBytes: 0,
      availableBytes: 1,
      usagePercent: 0,
      removable,
    });
    expect(sortDisks([disk("E:\\", true), disk("D:\\", false), disk("C:\\", false)])).toEqual([
      disk("C:\\", false),
      disk("D:\\", false),
      disk("E:\\", true),
    ]);
  });

  it("builds a readable, shareable system summary", () => {
    const snapshot: SystemInfoSnapshot = {
      hostName: "jay",
      osName: "Windows",
      osVersion: "11 (26200)",
      kernelVersion: "26200",
      architecture: "x86_64",
      uptimeSecs: 3_900,
      bootTimeSecs: 1_700_000_000,
      sampledAtMs: 1_700_003_900_000,
      cpu: {
        brand: "Test CPU",
        vendor: "Test",
        physicalCores: 4,
        logicalCores: 8,
        currentFrequencyMhz: 3368.99,
        utilityPercent: 28.5,
        busyPercent: 18.7,
        powerWatts: 30.9,
        temperatureC: 47.6,
      },
      memory: {
        totalBytes: 16 * 1024 ** 3,
        usedBytes: 8 * 1024 ** 3,
        availableBytes: 8 * 1024 ** 3,
        usagePercent: 50,
        swapTotalBytes: 0,
        swapUsedBytes: 0,
      },
      memoryConsumers: [
        {
          pid: 1234,
          name: "browser.exe",
          memoryBytes: 2 * 1024 ** 3,
          memoryPercent: 12.5,
        },
      ],
      gpus: [
        {
          name: "Test GPU",
          vendor: "Test",
          driverVersion: "1.2.3",
          usagePercent: 25,
          totalMemoryBytes: 8 * 1024 ** 3,
          usedMemoryBytes: 2 * 1024 ** 3,
          memoryUsagePercent: 25,
          temperatureC: 62,
          powerWatts: 45.5,
        },
      ],
      battery: {
        present: true,
        chargePercent: 79,
        acOnline: true,
        charging: true,
        discharging: false,
        powerWatts: 11.7,
        estimatedSecs: 3_600,
        healthPercent: 73.3,
        designCapacityMwh: 90_001,
        fullChargeCapacityMwh: 66_006,
        remainingCapacityMwh: 52_145,
        maxCapacityMwh: 66_006,
      },
      networks: [
        {
          name: "Wi-Fi",
          ipv4: ["192.168.1.10"],
          receiveBytesPerSec: 1024,
          transmitBytesPerSec: 512,
          totalReceivedBytes: 100_000,
          totalTransmittedBytes: 50_000,
          linkSpeedBps: 2_400_000_000,
        },
      ],
      displays: [
        {
          name: "Test Display",
          deviceId: "\\\\.\\DISPLAY1",
          primary: true,
          width: 2560,
          height: 1600,
          refreshHz: 240,
          scalePercent: 150,
          positionX: 0,
          positionY: 0,
          bitsPerPixel: 32,
          maxRefreshHz: 240,
          orientation: "landscape",
          outputTechnology: "DisplayPort",
          hdrEnabled: true,
          bitsPerColor: 10,
          adapterVendor: "NVIDIA",
        },
      ],
      disks: [
        {
          name: "System",
          mountPoint: "C:\\",
          fileSystem: "NTFS",
          kind: "SSD",
          totalBytes: 500 * 1024 ** 3,
          usedBytes: 400 * 1024 ** 3,
          availableBytes: 100 * 1024 ** 3,
          usagePercent: 80,
          removable: false,
        },
      ],
      warnings: [],
    };

    const summary = buildSystemInfoSummary(snapshot);
    expect(summary).toContain("Kitova 系统摘要");
    expect(summary).toContain("设备：jay");
    expect(summary).toContain(
      "CPU：Test CPU · 4 物理核 / 8 逻辑核 · 性能容量 28.5%（正常） · 3.37 GHz · 30.9 W 封装功耗 · 48°C(ACPI)",
    );
    expect(summary).toContain("内存：8 GB / 16 GB（50.0%，正常）");
    expect(summary).toContain("内存占用 Top 3：");
    expect(summary).toContain("- browser.exe (PID 1234)：2 GB · 占整机 12.5%");
    expect(summary).toContain(
      "- Test GPU：实时 25.0% · 2 GB / 8 GB 专用显存 · 62°C · 45.5 W · 驱动 1.2.3",
    );
    expect(summary).toContain("网络：Wi-Fi · 192.168.1.10 · 链路 2.4 Gbps · ↓ 1 KB/s ↑ 512 B/s");
    expect(summary).toContain("- Test Display：2560 × 1600 @ 240 Hz · 150% · 主屏");
    expect(summary).toContain(
      "电池：79% · 正在充电 · 充电速度 11.7 W · 预计充满 1 小时 · 健康度 73% · 已接通电源",
    );
    expect(summary).toContain("- C:\\：100 GB 可用 / 500 GB（已用 80%）");
    expect(summary).not.toContain("提示：");
  });

  it("formats link speed and battery state without guesses", () => {
    expect(formatLinkSpeed(null)).toBe("未报告");
    expect(formatLinkSpeed(100_000_000)).toBe("100 Mbps");
    expect(formatLinkSpeed(2_500_000_000)).toBe("2.5 Gbps");
    expect(formatFrequency(3_368.99)).toBe("3.37 GHz");
    expect(formatRate(1536)).toBe("1.5 KB/s");
    expect(formatMbps(8.456)).toBe("8.46 Mbps");
    expect(formatMbps(28.46)).toBe("28.5 Mbps");
    expect(formatMbps(286.4)).toBe("286 Mbps");
    expect(formatLatency(0.3)).toBe("<1 ms");
    expect(formatLatency(83.6)).toBe("84 ms");
    expect(formatDuration(850)).toBe("850 ms");
    expect(formatDuration(2_450)).toBe("2.5 s");
    expect(shortDisplayId("\\\\.\\DISPLAY5")).toBe("DISPLAY5");
    expect(
      batteryStateLabel({
        present: false,
        chargePercent: null,
        acOnline: null,
        charging: null,
        discharging: null,
        powerWatts: null,
        estimatedSecs: null,
        healthPercent: null,
        designCapacityMwh: null,
        fullChargeCapacityMwh: null,
        remainingCapacityMwh: null,
        maxCapacityMwh: null,
      }),
    ).toBe("未检测到电池");
  });

  it("labels battery details by power direction and never invents missing values", () => {
    const battery = {
      present: true,
      chargePercent: 64,
      acOnline: false,
      charging: false,
      discharging: true,
      powerWatts: 14.25,
      estimatedSecs: 7_200,
      healthPercent: 86.8,
      designCapacityMwh: 90_001,
      fullChargeCapacityMwh: 78_120,
      remainingCapacityMwh: 50_000,
      maxCapacityMwh: 78_120,
    };
    expect(batteryStateLabel(battery)).toBe("使用电池");
    expect(batteryPowerLabel(battery)).toBe("耗电速度");
    expect(batteryEstimateLabel(battery)).toBe("预计可用");
    expect(batterySourceLabel(battery)).toBe("电池供电");
    expect(formatBatteryPower(battery)).toBe("14.3 W");
    expect(formatBatteryEstimate(battery)).toBe("2 小时");
    expect(formatBatteryHealth(battery.healthPercent)).toBe("87%");
    expect(
      formatBatteryPower({
        ...battery,
        powerWatts: null,
      }),
    ).toBe("未报告");
    expect(formatBatteryEstimate({ ...battery, estimatedSecs: null })).toBe("未报告");
    expect(formatBatteryHealth(null)).toBe("未报告");
  });

  it("builds normalized sparkline paths", () => {
    expect(buildSparkline([], 100, 30).line).toBe("M0.00 28.00L100.00 28.00");
    const sparkline = buildSparkline([0, 50, 100], 100, 30);
    expect(sparkline.line).toBe("M0.00 28.00L50.00 15.00L100.00 2.00");
    expect(sparkline.area).toBe("M0.00 28.00L50.00 15.00L100.00 2.00L100 30L0 30Z");
    expect(buildSparkline([50, 100], 100, 30, 50, 100).line).toBe("M0.00 28.00L100.00 2.00");
  });
});
