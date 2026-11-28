import { describe, expect, it } from "vitest";
import { buildRequestUrl, environmentMap, prettyJson, resolveVariables } from "./http";
import { newRequest, newRow } from "./model";

describe("request variables and URL building", () => {
  it("resolves environment variables recursively by single pass", () => {
    const variables = new Map([
      ["host", "api.example.com"],
      ["base", "https://{{host}}/v1"],
    ]);
    expect(resolveVariables("{{base}}/users/{{missing}}", variables)).toBe(
      "https://{{host}}/v1/users/{{missing}}",
    );
  });

  it("appends enabled query parameters and ignores blank keys", () => {
    const request = newRequest();
    request.url = "https://example.com/search?existing=1";
    request.params = [newRow("q", "hello world"), newRow("", "ignored"), newRow("off", "x", false)];
    expect(buildRequestUrl(request, new Map())).toBe(
      "https://example.com/search?existing=1&q=hello+world",
    );
  });

  it("reports invalid and unsupported request addresses before sending", () => {
    const request = newRequest();
    request.url = "not a valid url";
    expect(() => buildRequestUrl(request, new Map())).toThrow("请求 URL 格式无效");

    request.url = "file:///C:/Windows/win.ini";
    expect(() => buildRequestUrl(request, new Map())).toThrow("只允许 http:// 或 https:// 请求");
  });

  it("reports unresolved environment variables", () => {
    const request = newRequest();
    request.url = "{{baseUrl}}/users";
    expect(() => buildRequestUrl(request, new Map())).toThrow("环境变量未解析：baseUrl");
  });

  it("builds an environment map from enabled variables", () => {
    const environment = {
      id: "env",
      name: "Test",
      variables: [newRow("baseUrl", "https://example.com"), newRow("token", "secret")],
    };
    expect(environmentMap(environment).get("baseUrl")).toBe("https://example.com");
  });

  it("pretty prints JSON and leaves plain text unchanged", () => {
    expect(prettyJson('{"ok":true}')).toBe('{\n  "ok": true\n}');
    expect(prettyJson("plain")).toBe("plain");
  });
});
