import { describe, expect, it } from "vitest";
import {
  collectJsonContainerPaths,
  decodeNetworkBody,
  isJsonPathWithin,
  parseNetworkBody,
  parseQueryParameters,
} from "./networkFormatting";

describe("network formatting", () => {
  it("formats JSON by content type or body shape", () => {
    const response = parseNetworkBody('{"code":200,"data":{"items":[1,2]}}', "application/json");
    const inferred = parseNetworkBody('{"ok":true}', "");

    expect(response.kind).toBe("json");
    expect(response.value).toEqual({ code: 200, data: { items: [1, 2] } });
    expect(inferred.kind).toBe("json");
  });

  it("keeps malformed JSON readable and reports the parse error", () => {
    const result = parseNetworkBody('{"code":', "application/problem+json");

    expect(result.kind).toBe("text");
    expect(result.error).toContain("JSON 解析失败");
    expect(result.text).toBe('{"code":');
  });

  it("parses form and query parameters without losing duplicates", () => {
    const form = parseNetworkBody(
      "name=%E5%BC%A0%E4%B8%89&role=admin&role=owner",
      "application/x-www-form-urlencoded; charset=utf-8",
    );
    const query = parseQueryParameters(
      "/api/tapster/list?name=%E5%BC%A0%E4%B8%89&tag=a&tag=b#result",
    );

    expect(form.kind).toBe("form");
    expect(form.entries).toEqual([
      { name: "name", value: "张三" },
      { name: "role", value: "admin" },
      { name: "role", value: "owner" },
    ]);
    expect(query).toEqual([
      { name: "name", value: "张三" },
      { name: "tag", value: "a" },
      { name: "tag", value: "b" },
    ]);
  });

  it("decodes UTF-8 bodies and detects binary content", () => {
    const textBody = [...new TextEncoder().encode('{"名称":"测试"}')];
    const binaryBody = [0, 1, 2, 3, 4, 5];

    expect(decodeNetworkBody(textBody)).toEqual({ text: '{"名称":"测试"}', binary: false });
    expect(decodeNetworkBody(binaryBody)).toEqual({ text: "", binary: true });
  });

  it("collects expandable paths only for objects and arrays", () => {
    const paths = collectJsonContainerPaths({
      code: 200,
      data: [{ name: "A/B~C" }, null],
    });

    expect(paths).toEqual(["$", "$/data", "$/data/0"]);
  });

  it("distinguishes a subtree path from a sibling with the same prefix", () => {
    expect(isJsonPathWithin("$/data", "$/data")).toBe(true);
    expect(isJsonPathWithin("$/data", "$/data/0/name")).toBe(true);
    expect(isJsonPathWithin("$/data", "$/database")).toBe(false);
    expect(isJsonPathWithin("$", "$/data/0")).toBe(true);
  });
});
