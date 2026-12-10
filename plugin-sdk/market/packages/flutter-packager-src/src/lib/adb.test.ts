import { describe, expect, it } from "vitest";
import type { AdbDevice, AdbMdnsService } from "../types";
import {
  adbEndpointHost,
  findConnectedNetworkDevice,
  findMdnsConnectEndpoint,
  parseAdbEndpoint,
} from "./adb";

describe("ADB helpers", () => {
  it("parses IPv4, hostname and bracketed IPv6 endpoints", () => {
    expect(parseAdbEndpoint("192.168.1.32:40283")).toEqual({
      host: "192.168.1.32",
      port: 40283,
    });
    expect(parseAdbEndpoint("pixel.local:37001")).toEqual({
      host: "pixel.local",
      port: 37001,
    });
    expect(parseAdbEndpoint("[fe80::1]:39123")).toEqual({
      host: "fe80::1",
      port: 39123,
    });
    expect(parseAdbEndpoint("emulator-5554")).toBeNull();
    expect(parseAdbEndpoint("pixel:0")).toBeNull();
  });

  it("prefers a connect service on the same host", () => {
    const services: AdbMdnsService[] = [
      {
        name: "other",
        serviceType: "_adb-tls-connect._tcp",
        kind: "connect",
        address: "192.168.1.99:38888",
      },
      {
        name: "phone",
        serviceType: "_adb-tls-connect._tcp",
        kind: "connect",
        address: "192.168.1.32:40283",
      },
    ];
    expect(findMdnsConnectEndpoint(services, "192.168.1.32")).toBe(
      "192.168.1.32:40283",
    );
  });

  it("finds an already connected network device by host", () => {
    const devices: AdbDevice[] = [
      {
        serial: "R58M123456",
        state: "device",
        model: "USB phone",
        product: null,
        device: null,
        transportId: "1",
        network: false,
      },
      {
        serial: "192.168.1.32:40283",
        state: "device",
        model: "PJZ110",
        product: "PJZ110",
        device: "OP5D0DL1",
        transportId: "2",
        network: true,
      },
    ];
    expect(findConnectedNetworkDevice(devices, "192.168.1.32")?.serial).toBe(
      "192.168.1.32:40283",
    );
    expect(adbEndpointHost(devices[1].serial)).toBe("192.168.1.32");
  });
});