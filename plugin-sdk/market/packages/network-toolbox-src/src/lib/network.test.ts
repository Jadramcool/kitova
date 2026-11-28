import { describe, expect, it } from "vitest";
import {
  calculateThroughput,
  clampThrottleMbps,
  formatBytes,
  formatLinkSpeed,
  formatMbps,
  formatMegabytesPerSecond,
  formatRate,
  primaryAdapter,
} from "./network";
import type { AdapterInfo } from "../types";

const adapter = (overrides: Partial<AdapterInfo> = {}): AdapterInfo => ({
  id: 1,
  name: "以太网",
  description: "Ethernet",
  status: "Up",
  mediaType: "802.3",
  isDefault: false,
  linkSpeedMbps: 1000,
  ipv4: ["192.168.1.8"],
  ipv6: [],
  gateways: ["192.168.1.1"],
  dns: ["1.1.1.1"],
  receivedBytes: 0,
  sentBytes: 0,
  ...overrides,
});

describe("network helpers", () => {
  it("formats link speed and throughput", () => {
    expect(formatLinkSpeed(1000)).toBe("1 Gbps");
    expect(formatLinkSpeed(250)).toBe("250 Mbps");
    expect(formatRate(1_048_576)).toBe("1.00 MB/s");
    expect(formatBytes(2_181_038_080)).toBe("2.03 GB");
    expect(formatMbps(88.456)).toBe("88.46");
    expect(formatMbps(942.3)).toBe("942.3");
    expect(formatMegabytesPerSecond(358.2)).toBe("44.78 MB/s");
  });

  it("clamps user-entered throttle values", () => {
    expect(clampThrottleMbps(0)).toBe(0.1);
    expect(clampThrottleMbps(12.46)).toBe(12.5);
    expect(clampThrottleMbps(Number.NaN)).toBe(10);
  });

  it("calculates deltas and ignores counter rollback", () => {
    expect(
      calculateThroughput({ receivedBytes: 100, sentBytes: 50 }, { receivedBytes: 1_100, sentBytes: 550 }, 1000),
    ).toEqual({ receivedBytesPerSec: 1000, sentBytesPerSec: 500 });
    expect(
      calculateThroughput({ receivedBytes: 100, sentBytes: 50 }, { receivedBytes: 10, sentBytes: 5 }, 1000),
    ).toEqual({ receivedBytesPerSec: 0, sentBytesPerSec: 0 });
  });

  it("prefers the default route then an addressed adapter", () => {
    const second = adapter({ id: 2, name: "WLAN", isDefault: false, ipv4: ["10.0.0.2"] });
    const third = adapter({ id: 3, name: "VPN", ipv4: [] });
    expect(primaryAdapter([second, third], null)?.id).toBe(2);
    expect(primaryAdapter([second, third], 3)?.id).toBe(3);
  });
});