import { describe, expect, it } from "vitest";
import { parseCurl, toCurl, tokenizeCurl } from "./curl";
import { newRequest, newRow } from "./model";

describe("cURL import and export", () => {
  it("tokenizes quoted values and escaped newlines", () => {
    expect(tokenizeCurl("curl -H 'A: b c' -d '{\"x\":1}' https://example.com")).toEqual([
      "curl",
      "-H",
      "A: b c",
      "-d",
      '{"x":1}',
      "https://example.com",
    ]);
  });

  it("imports method, headers and JSON body", () => {
    const request = parseCurl(
      "curl 'https://api.example.com/users' -X POST -H 'Authorization: Bearer abc' -H 'Content-Type: application/json' --data-raw '{\"name\":\"Ada\"}'",
    );
    expect(request.method).toBe("POST");
    expect(request.url).toBe("https://api.example.com/users");
    expect(request.headers.find((header) => header.key === "Authorization")?.value).toBe("Bearer abc");
    expect(request.body.mode).toBe("json");
    expect(request.body.content).toContain('"Ada"');
  });

  it("imports form-urlencoded bodies", () => {
    const request = parseCurl(
      "curl -X POST https://example.com/login -H 'Content-Type: application/x-www-form-urlencoded' -d 'user=ada&pass=secret'",
    );
    expect(request.body.mode).toBe("urlencoded");
    expect(request.body.form.map((row) => [row.key, row.value])).toEqual([
      ["user", "ada"],
      ["pass", "secret"],
    ]);
  });

  it("moves imported query parameters into the params tab", () => {
    const request = parseCurl(
      "curl 'https://api.example.com/permissions?permissions=%5B%22read%22%2C%22write%22%5D&empty=&flag' -H 'Authorization: Bearer abc'",
    );
    expect(request.url).toBe("https://api.example.com/permissions");
    expect(request.params.map((row) => [row.key, row.value])).toEqual([
      ["permissions", '["read","write"]'],
      ["empty", ""],
      ["flag", ""],
    ]);
  });

  it("exports a request that can be parsed again", () => {
    const request = newRequest("Demo");
    request.method = "POST";
    request.url = "https://example.com/api";
    request.params = [newRow("q", "hello world")];
    request.headers = [newRow("Accept", "application/json")];
    request.body = { mode: "json", content: '{"ok":true}', form: [newRow()] };
    const command = toCurl(request);
    expect(command).toContain("curl -X POST");
    expect(command).toContain("-H 'Accept: application/json'");
    expect(command).toContain("https://example.com/api?q=hello+world");
    const parsed = parseCurl(command);
    expect(parsed.method).toBe("POST");
    expect(parsed.body.mode).toBe("json");
    expect(parsed.params.map((row) => [row.key, row.value])).toEqual([["q", "hello world"]]);
  });

  it("rejects non-curl input", () => {
    expect(() => parseCurl("wget https://example.com")).toThrow("不是 curl");
  });
});
