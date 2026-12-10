import type { AdbDevice, AdbMdnsService } from "../types";

export interface ParsedAdbEndpoint {
  host: string;
  port: number;
}

export function parseAdbEndpoint(value: string): ParsedAdbEndpoint | null {
  const endpoint = value.trim();
  if (!endpoint || endpoint.startsWith("-")) return null;
  const bracketed = /^\[([^\]]+)\]:(\d{1,5})$/.exec(endpoint);
  if (bracketed) {
    const port = Number(bracketed[2]);
    return port > 0 && port <= 65535 ? { host: bracketed[1], port } : null;
  }
  const separator = endpoint.lastIndexOf(":");
  if (separator <= 0 || endpoint.slice(0, separator).includes(":")) return null;
  const port = Number(endpoint.slice(separator + 1));
  if (!Number.isInteger(port) || port <= 0 || port > 65535) return null;
  return { host: endpoint.slice(0, separator), port };
}

export function adbEndpointHost(value: string): string {
  return parseAdbEndpoint(value)?.host ?? "";
}

export function sameAdbHost(left: string, right: string): boolean {
  return normalizeHost(left) === normalizeHost(right);
}

export function findMdnsConnectEndpoint(
  services: AdbMdnsService[],
  host: string,
): string {
  return (
    services.find(
      (service) =>
        service.kind === "connect" &&
        parseAdbEndpoint(service.address) &&
        sameAdbHost(adbEndpointHost(service.address), host),
    )?.address ?? ""
  );
}

export function findConnectedNetworkDevice(
  devices: AdbDevice[],
  host = "",
): AdbDevice | null {
  return (
    devices.find(
      (device) =>
        device.state === "device" &&
        device.network &&
        (!host || sameAdbHost(adbEndpointHost(device.serial), host)),
    ) ?? null
  );
}

export function isNetworkEndpoint(value: string): boolean {
  return Boolean(parseAdbEndpoint(value));
}

export function adbDeviceLabel(device: AdbDevice): string {
  return device.model || device.product || device.serial;
}

function normalizeHost(value: string): string {
  return value.trim().replace(/^\[|\]$/g, "").toLocaleLowerCase();
}