import { describe, expect, it } from "vitest";
import {
  assess,
  detectScheme,
  displayHost,
  hasMixedScripts,
  isIpLiteral,
  isShortLinkHost,
} from "./risk";

/**
 * 安全规则测试。
 *
 * 这里断言的是「能不能打开」与「有没有提示」，不是 UI 文案排版；
 * 任何破坏性结论（canOpen=false）都必须由 danger 项支撑。
 */

describe("scheme 识别", () => {
  it("取出第一个 scheme（大小写不敏感）", () => {
    expect(detectScheme("https://a.com")).toBe("https");
    expect(detectScheme("JavaScript:alert(1)")).toBe("javascript");
    expect(detectScheme("你好")).toBeNull();
    expect(detectScheme("")).toBeNull();
  });
});

describe("URL 基础规则", () => {
  it("干净的 https 链接无风险且可打开", () => {
    const result = assess("https://example.com/path");
    expect(result.level).toBe("ok");
    expect(result.items).toHaveLength(0);
    expect(result.canOpen).toBe(true);
    expect(result.openUrl).toBe("https://example.com/path");
  });

  it("http 未加密：警告但可打开", () => {
    const result = assess("http://example.com");
    expect(result.level).toBe("warn");
    expect(result.canOpen).toBe(true);
    expect(result.items.some((item) => item.code === "insecure-http")).toBe(true);
  });

  it("危险 scheme 禁止打开", () => {
    for (const url of [
      "javascript:alert(1)",
      "data:text/html,<script>alert(1)</script>",
      "file:///C:/Windows/System32/cmd.exe",
      "vbscript:msgbox(1)",
      "ms-msdt:/id",
      "shell:startup",
    ]) {
      const result = assess(url);
      expect(result.level, url).toBe("danger");
      expect(result.canOpen, url).toBe(false);
      expect(result.openUrl, url).toBeNull();
    }
  });

  it("非 http 的正常 scheme（mailto / tel / sms）不产生风险，但不可打开", () => {
    for (const url of ["mailto:a@b.com", "tel:+8613800000000", "SMSTO:+8613800000000:hi"]) {
      const result = assess(url);
      expect(result.level, url).toBe("ok");
      expect(result.canOpen, url).toBe(false);
    }
  });
});

describe("主机与链接形态", () => {
  it("IP 字面量给警告", () => {
    const result = assess("https://192.168.1.10/panel");
    expect(result.items.some((item) => item.code === "ip-host")).toBe(true);
    expect(result.canOpen).toBe(true);
  });

  it("IPv6 字面量同样识别", () => {
    expect(isIpLiteral("[::1]")).toBe(true);
    const result = assess("http://[::1]/");
    expect(result.items.some((item) => item.code === "ip-host")).toBe(true);
  });

  it("xn-- 国际化域名给警告", () => {
    const result = assess("https://xn--80ak6aa92e.com/");
    expect(result.items.some((item) => item.code === "international-host")).toBe(true);
  });

  it("拉丁 + 西里尔混用被判定为混合脚本", () => {
    expect(hasMixedScripts("аpple.com")).toBe(true);
    expect(hasMixedScripts("apple.com")).toBe(false);
    expect(hasMixedScripts("例子.测试")).toBe(false);
  });

  it("短链域名给警告（含子域）", () => {
    expect(isShortLinkHost("bit.ly")).toBe(true);
    expect(isShortLinkHost("www.t.cn")).toBe(true);
    expect(isShortLinkHost("example.com")).toBe(false);
    const result = assess("https://bit.ly/abc");
    expect(result.items.some((item) => item.code === "short-link")).toBe(true);
    expect(result.canOpen).toBe(true);
  });

  it("URL 里带账号密码给警告", () => {
    const result = assess("https://user:pass@example.com/");
    expect(result.items.some((item) => item.code === "credentials-in-url")).toBe(true);
  });
});

describe("可执行文件与长度", () => {
  it.each([".exe", ".msi", ".bat", ".cmd", ".ps1", ".scr", ".js", ".vbs", ".jar"])(
    "路径以 %s 结尾时禁止打开",
    (suffix) => {
      const result = assess(`https://example.com/download/setup${suffix}`);
      expect(result.level).toBe("danger");
      expect(result.canOpen).toBe(false);
      expect(result.items.some((item) => item.code === "executable")).toBe(true);
    },
  );

  it("后缀出现在查询串里不算可执行文件", () => {
    const result = assess("https://example.com/page?file=setup.exe");
    expect(result.items.some((item) => item.code === "executable")).toBe(false);
  });

  it("超长内容给警告", () => {
    const result = assess("a".repeat(1801));
    expect(result.items.some((item) => item.code === "long-content")).toBe(true);
  });

  it("版本 ≥30 只提示「码很密」", () => {
    const result = assess("https://example.com", { version: 30 });
    expect(result.level).toBe("info");
    expect(result.items.some((item) => item.code === "dense-code")).toBe(true);
  });
});

describe("边界", () => {
  it("空内容没有风险也不可打开", () => {
    const result = assess("   ");
    expect(result.level).toBe("ok");
    expect(result.canOpen).toBe(false);
    expect(result.items).toHaveLength(0);
  });

  it("畸形 http 地址给结构警告但不升级为 danger", () => {
    const result = assess("http://");
    expect(result.level).toBe("warn");
    expect(result.canOpen).toBe(false);
  });

  it("displayHost 对非 URL 返回占位", () => {
    expect(displayHost("https://example.com/a")).toBe("example.com");
    expect(displayHost("hello")).toBe("未知主机");
  });
});
