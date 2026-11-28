import { describe, expect, it } from "vitest";
import {
  PAYLOAD_FIELDS,
  PAYLOAD_LABEL,
  PAYLOAD_TYPES,
  buildPayload,
  defaultFields,
  escapeVcardValue,
  escapeWifiValue,
  formatCoord,
  hasHttpScheme,
  isPayloadType,
  isSensitivePayload,
  normalizeFields,
  utf8Bytes,
  withHttps,
} from "./payload";

/**
 * 载荷拼装的 golden 测试。
 *
 * 断言的是**逐字**结果：二维码里写进去的就是这些字符串，多一个空格、
 * 少一个分号都会让扫码端识别成另一种格式。格式定义见 docs/modules/qrcode.md。
 */

function build(type: Parameters<typeof buildPayload>[0], fields: Record<string, string | boolean>) {
  return buildPayload(type, fields);
}

describe("类型元信息", () => {
  it("8 类内容齐全且都有中文标签", () => {
    expect(PAYLOAD_TYPES).toHaveLength(8);
    expect(PAYLOAD_TYPES.map((item) => item.value)).toEqual([
      "text",
      "url",
      "wifi",
      "vcard",
      "email",
      "sms",
      "tel",
      "geo",
    ]);
    for (const item of PAYLOAD_TYPES) expect(PAYLOAD_LABEL[item.value]).toBeTruthy();
  });

  it("敏感类型只有 WiFi 与名片", () => {
    expect(isSensitivePayload("wifi")).toBe(true);
    expect(isSensitivePayload("vcard")).toBe(true);
    expect(isSensitivePayload("text")).toBe(false);
    expect(isSensitivePayload("unknown")).toBe(false);
  });

  it("字段声明与类型一一对应", () => {
    for (const item of PAYLOAD_TYPES) {
      expect(PAYLOAD_FIELDS[item.value].length).toBeGreaterThan(0);
    }
  });
});

describe("文本", () => {
  it("原样保留（含换行与 emoji）", () => {
    const content = "第一行\n第二行 🙂";
    const result = build("text", { content });
    expect(result.ok).toBe(true);
    expect(result.text).toBe(content);
  });

  it("空内容报错且不可编码", () => {
    const result = build("text", { content: "   " });
    expect(result.ok).toBe(false);
    expect(result.text).toBe("   ");
    expect(result.issues[0]).toMatchObject({ level: "error", field: "content" });
  });
});

describe("网址", () => {
  it("https 原样输出", () => {
    const result = build("url", { url: "https://example.com/a?b=1", title: "" });
    expect(result.ok).toBe(true);
    expect(result.text).toBe("https://example.com/a?b=1");
    expect(result.issues).toHaveLength(0);
  });

  it("http 给出未加密警告但仍可生成", () => {
    const result = build("url", { url: "http://example.com" });
    expect(result.ok).toBe(true);
    expect(result.issues.some((i) => i.level === "warning" && /未加密/.test(i.message))).toBe(true);
  });

  it("缺少 scheme 报错（可用补全按钮修复）", () => {
    const result = build("url", { url: "example.com" });
    expect(result.ok).toBe(false);
    expect(result.issues[0].message).toContain("http://");
    expect(withHttps("example.com")).toBe("https://example.com");
  });

  it("含空格报错；超长/非 ASCII 只警告", () => {
    expect(build("url", { url: "https://exa mple.com" }).ok).toBe(false);
    const long = `https://example.com/${"a".repeat(1800)}`;
    expect(build("url", { url: long }).ok).toBe(true);
    expect(build("url", { url: long }).issues.some((i) => i.level === "warning")).toBe(true);
    expect(build("url", { url: "https://例子.测试" }).ok).toBe(true);
    expect(
      build("url", { url: "https://例子.测试" }).issues.some((i) => i.level === "warning"),
    ).toBe(true);
  });
});

describe("WiFi", () => {
  it("WPA golden：值内分号被转义、结尾双分号", () => {
    const result = build("wifi", {
      ssid: "Office;5G",
      security: "WPA",
      password: "p@ss;word",
      hidden: false,
    });
    expect(result.ok).toBe(true);
    expect(result.text).toBe("WIFI:T:WPA;S:Office\\;5G;P:p@ss\\;word;;");
  });

  it("隐藏网络追加 H:true;", () => {
    const result = build("wifi", {
      ssid: "Office",
      security: "WPA",
      password: "12345678",
      hidden: true,
    });
    expect(result.text).toBe("WIFI:T:WPA;S:Office;P:12345678;H:true;;");
  });

  it("开放网络不写密码段，并忽略已填密码", () => {
    const result = build("wifi", {
      ssid: "Free",
      security: "nopass",
      password: "should-not-appear",
      hidden: false,
    });
    expect(result.ok).toBe(true);
    expect(result.text).toBe("WIFI:T:nopass;S:Free;;");
    expect(result.text).not.toContain("should-not-appear");
    expect(result.issues.some((i) => /开放网络不需要密码/.test(i.message))).toBe(true);
  });

  it("SSID 超过 32 字节阻止生成", () => {
    const result = build("wifi", {
      ssid: "汉".repeat(11), // 33 字节
      security: "nopass",
      password: "",
      hidden: false,
    });
    expect(utf8Bytes("汉".repeat(11))).toBe(33);
    expect(result.ok).toBe(false);
    expect(result.issues[0].message).toContain("32 字节");
  });

  it("WPA 密码长度异常只警告（仍可生成）", () => {
    const result = build("wifi", {
      ssid: "Office",
      security: "WPA",
      password: "short",
      hidden: false,
    });
    expect(result.ok).toBe(true);
    expect(result.issues.some((i) => i.level === "warning" && /8–63/.test(i.message))).toBe(true);
  });

  it("WEP 允许 5/13 字符与 10/26 位十六进制", () => {
    const valid = build("wifi", { ssid: "Old", security: "WEP", password: "abcde", hidden: false });
    expect(valid.ok).toBe(true);
    expect(valid.issues).toHaveLength(0);
    const hex = build("wifi", {
      ssid: "Old",
      security: "WEP",
      password: "a1b2c3d4e5",
      hidden: false,
    });
    expect(hex.ok).toBe(true);
    expect(hex.issues).toHaveLength(0);
    const invalid = build("wifi", { ssid: "Old", security: "WEP", password: "abc", hidden: false });
    expect(invalid.issues.some((i) => i.level === "warning")).toBe(true);
  });
});

describe("名片 vCard", () => {
  it("只有姓名时的 golden（CRLF、N 与 FN）", () => {
    const result = build("vcard", { ...defaultFields("vcard"), name: "张三" });
    expect(result.ok).toBe(true);
    expect(result.text).toBe("BEGIN:VCARD\r\nVERSION:3.0\r\nN:;张三;;;\r\nFN:张三\r\nEND:VCARD");
  });

  it("全字段顺序正确且值被转义", () => {
    const result = build("vcard", {
      name: "张,三",
      company: "Kitova;Inc",
      title: "工程师",
      phone: "+86 138",
      tel: "010-0000",
      email: "a@b.com",
      url: "https://example.com",
      address: "北京市;朝阳区",
      note: "第一行\n第二行",
    });
    expect(result.ok).toBe(true);
    expect(result.text).toContain("N:;张\\,三;;;");
    expect(result.text).toContain("FN:张\\,三");
    expect(result.text).toContain("ORG:Kitova\\;Inc;");
    expect(result.text).toContain("TITLE:工程师");
    expect(result.text).toContain("TEL;TYPE=CELL:+86 138");
    expect(result.text).toContain("TEL;TYPE=WORK:010-0000");
    expect(result.text).toContain("EMAIL:a@b.com");
    expect(result.text).toContain("URL:https://example.com");
    expect(result.text).toContain("ADR;TYPE=WORK:;;北京市\\;朝阳区;;;;");
    expect(result.text).toContain("NOTE:第一行\\n第二行");
    expect(result.text.endsWith("END:VCARD")).toBe(true);
  });

  it("姓名为空阻止生成", () => {
    expect(build("vcard", { ...defaultFields("vcard"), name: " " }).ok).toBe(false);
  });
});

describe("邮件", () => {
  it("完整 golden：空格编码成 %20，中文按 UTF-8 百分号编码", () => {
    const result = build("email", {
      to: "a@b.com",
      subject: "你好 世界",
      body: "Hello World",
    });
    expect(result.ok).toBe(true);
    expect(result.text).toBe(
      `mailto:a@b.com?subject=${encodeURIComponent("你好 世界")}&body=Hello%20World`,
    );
    expect(result.text).toContain("%20");
    expect(result.text).not.toContain("+");
  });

  it("无主题 / 正文时省略查询串", () => {
    expect(build("email", { to: "a@b.com", subject: "", body: "" }).text).toBe("mailto:a@b.com");
  });

  it("邮箱格式非法阻止生成", () => {
    expect(build("email", { to: "not-an-email" }).ok).toBe(false);
  });
});

describe("短信 / 电话", () => {
  it("SMSTO golden", () => {
    expect(build("sms", { number: "+8613800000000", body: "Hello" }).text).toBe(
      "SMSTO:+8613800000000:Hello",
    );
  });

  it("无正文时只写号码", () => {
    expect(build("sms", { number: "+8613800000000", body: "" }).text).toBe("SMSTO:+8613800000000");
  });

  it("号码含非法字符阻止生成", () => {
    expect(build("sms", { number: "abc" }).ok).toBe(false);
    expect(build("tel", { number: "123abc" }).ok).toBe(false);
  });

  it("tel golden", () => {
    expect(build("tel", { number: "+8613800000000" }).text).toBe("tel:+8613800000000");
  });
});

describe("地理位置", () => {
  it("固定 6 位小数", () => {
    const result = build("geo", { lat: "39.9042", lng: "116.4074" });
    expect(result.ok).toBe(true);
    expect(result.text).toBe("geo:39.904200,116.407400");
    expect(formatCoord(1)).toBe("1.000000");
  });

  it("越界阻止生成", () => {
    expect(build("geo", { lat: "91", lng: "0" }).ok).toBe(false);
    expect(build("geo", { lat: "0", lng: "181" }).ok).toBe(false);
    expect(build("geo", { lat: "", lng: "" }).ok).toBe(false);
  });
});

describe("工具函数", () => {
  it("WiFi 转义先转反斜杠，再转特殊字符", () => {
    expect(escapeWifiValue("a;b")).toBe("a\\;b");
    expect(escapeWifiValue("a\\b")).toBe("a\\\\b");
    expect(escapeWifiValue('a"b:c,d')).toBe('a\\"b\\:c\\,d');
    // 反斜杠 + 分号：反斜杠先变两个，再给分号加一个
    expect(escapeWifiValue("a\\;b")).toBe("a\\\\\\;b");
  });

  it("vCard 转义反斜杠 / 分号 / 逗号 / 换行", () => {
    expect(escapeVcardValue("a\\b;c,d\ne")).toBe("a\\\\b\\;c\\,d\\ne");
  });

  it("scheme 判断与补全", () => {
    expect(hasHttpScheme("https://a.com")).toBe(true);
    expect(hasHttpScheme("HTTP://a.com")).toBe(true);
    expect(hasHttpScheme("ftp://a.com")).toBe(false);
    expect(withHttps("//a.com/x")).toBe("https://a.com/x");
    expect(withHttps("  ")).toBe("");
  });

  it("UTF-8 字节数：中文 3 字节、emoji 4 字节", () => {
    expect(utf8Bytes("中文")).toBe(6);
    expect(utf8Bytes("🙂")).toBe(4);
  });

  it("normalizeFields 丢掉未知字段并补默认值", () => {
    const fields = normalizeFields("text", { content: "hi", extra: "x" });
    expect(fields).toEqual({ content: "hi" });
    const wifi = normalizeFields("wifi", { security: "bogus" });
    expect(wifi.security).toBe("WPA");
    expect(wifi.ssid).toBe("");
  });

  it("isPayloadType 只认 8 类", () => {
    expect(isPayloadType("wifi")).toBe(true);
    expect(isPayloadType("unknown")).toBe(false);
    expect(isPayloadType("toString")).toBe(false);
  });
});
