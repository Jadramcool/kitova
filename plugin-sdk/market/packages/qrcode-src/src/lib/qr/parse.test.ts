import { describe, expect, it } from "vitest";
import {
  PARSED_KIND_LABEL,
  parseGeo,
  parseMailto,
  parsePayload,
  parseSms,
  parseVcard,
  parseWifi,
  urlParts,
} from "./parse";

/**
 * 结构化解析测试：前缀识别、字段提取、容错与降级。
 *
 * 关键约束：解析失败时**不能丢掉原始串**，只能降级为文本并说明原因。
 */

function fieldValue(kindText: string, key: string): string | undefined {
  return parsePayload(kindText).fields.find((field) => field.key === key)?.value;
}

describe("网址", () => {
  it("拆出域名与路径，并提供回填数据", () => {
    const parsed = parsePayload("https://example.com/a/b?x=1");
    expect(parsed.kind).toBe("url");
    expect(parsed.label).toBe(PARSED_KIND_LABEL.url);
    expect(fieldValue("https://example.com/a/b?x=1", "host")).toBe("example.com");
    expect(fieldValue("https://example.com/a/b?x=1", "path")).toBe("/a/b?x=1");
    expect(parsed.reuse).toEqual({
      type: "url",
      fields: { url: "https://example.com/a/b?x=1", title: "" },
    });
  });

  it("不完整网址降级为文本并说明", () => {
    const parsed = parsePayload("https://");
    expect(parsed.kind).toBe("text");
    expect(parsed.notes.join("")).toContain("网址");
    expect(parsed.raw).toBe("https://");
    expect(parsed.reuse?.type).toBe("text");
  });

  it("urlParts 对畸形输入返回 null", () => {
    expect(urlParts("not a url")).toBeNull();
  });
});

describe("WiFi", () => {
  it("字段顺序任意、键大小写不敏感", () => {
    const parsed = parsePayload("wifi:s:Office\\;5G;t:WPA;p:p@ss\\;word;h:true;;");
    expect(parsed.kind).toBe("wifi");
    expect(fieldValue(parsed.raw, "ssid")).toBe("Office;5G");
    expect(fieldValue(parsed.raw, "security")).toBe("WPA / WPA2");
    expect(parsed.fields.find((field) => field.key === "password")?.value).toBe("p@ss;word");
    expect(parsed.fields.find((field) => field.key === "password")?.secret).toBe(true);
    expect(parsed.reuse).toEqual({
      type: "wifi",
      fields: { ssid: "Office;5G", security: "WPA", password: "p@ss;word", hidden: true },
    });
  });

  it("开放网络没有密码字段", () => {
    const parsed = parsePayload("WIFI:T:nopass;S:Free;;");
    expect(parsed.kind).toBe("wifi");
    expect(parsed.fields.some((field) => field.key === "password")).toBe(false);
    expect(parsed.reuse?.fields).toMatchObject({ security: "nopass" });
  });

  it("缺 SSID 时降级为文本", () => {
    const parsed = parsePayload("WIFI:T:WPA;P:12345678;;");
    expect(parsed.kind).toBe("text");
    expect(parsed.notes.join("")).toContain("字段不完整");
  });

  it("parseWifi 对无前缀内容返回 null", () => {
    expect(parseWifi("hello")).toBeNull();
  });
});

describe("vCard", () => {
  const card = [
    "BEGIN:VCARD",
    "VERSION:3.0",
    "N:;张三;;;",
    "FN:张三",
    "ORG:Kitova;研发部",
    "TITLE:工程师",
    "TEL;TYPE=CELL:+8613800000000",
    "TEL;TYPE=WORK:010-0000",
    "EMAIL:zhang@example.com",
    "URL:https://example.com",
    "ADR;TYPE=WORK:;;北京市;朝阳区;;;中国",
    "NOTE:备注\\,含逗号",
    "END:VCARD",
  ].join("\r\n");

  it("解析姓名 / 公司 / 部门 / 电话 / 地址", () => {
    const parsed = parsePayload(card);
    expect(parsed.kind).toBe("vcard");
    expect(fieldValue(card, "name")).toBe("张三");
    expect(fieldValue(card, "company")).toBe("Kitova");
    expect(fieldValue(card, "department")).toBe("研发部");
    expect(fieldValue(card, "cell")).toBe("+8613800000000");
    expect(fieldValue(card, "phone")).toBe("010-0000");
    expect(fieldValue(card, "email")).toBe("zhang@example.com");
    expect(fieldValue(card, "address")).toBe("北京市 朝阳区 中国");
    expect(fieldValue(card, "note")).toBe("备注,含逗号");
  });

  it("兼容 \\n 行尾，并提供回填字段", () => {
    const lf = card.replace(/\r\n/g, "\n");
    const parsed = parsePayload(lf);
    expect(parsed.kind).toBe("vcard");
    expect(parsed.reuse).toMatchObject({
      type: "vcard",
      fields: {
        name: "张三",
        company: "Kitova",
        phone: "+8613800000000",
        tel: "010-0000",
        email: "zhang@example.com",
        note: "备注,含逗号",
      },
    });
  });

  it("缺姓名时降级为文本", () => {
    const parsed = parsePayload("BEGIN:VCARD\r\nVERSION:3.0\r\nEMAIL:a@b.com\r\nEND:VCARD");
    expect(parsed.kind).toBe("text");
    expect(parsed.notes.join("")).toContain("名片");
  });

  it("parseVcard 容忍缺 END 行与折叠行", () => {
    // RFC 6350 的折叠：续行以一个空格开头，展开时**吃掉这个空格**
    const folded = "BEGIN:VCARD\r\nFN:张\r\n 三\r\nEND:VCARD";
    expect(parseVcard(folded)?.name).toBe("张三");
  });
});

describe("邮件 / 短信 / 电话 / 地理", () => {
  it("mailto 解析收件人、主题与正文（百分号编码）", () => {
    const parsed = parsePayload(
      `mailto:a@b.com?subject=${encodeURIComponent("你好 世界")}&body=Hello%20World`,
    );
    expect(parsed.kind).toBe("email");
    expect(fieldValue(parsed.raw, "to")).toBe("a@b.com");
    expect(fieldValue(parsed.raw, "subject")).toBe("你好 世界");
    expect(fieldValue(parsed.raw, "body")).toBe("Hello World");
    expect(parseMailto("mailto:")).toBeNull();
  });

  it("SMSTO 与 sms: 两种写法", () => {
    const a = parsePayload("SMSTO:+8613800000000:Hello");
    expect(a.kind).toBe("sms");
    expect(fieldValue(a.raw, "number")).toBe("+8613800000000");
    expect(fieldValue(a.raw, "body")).toBe("Hello");

    const b = parsePayload("sms:+8613800000000?body=Hi");
    expect(b.kind).toBe("sms");
    expect(fieldValue(b.raw, "body")).toBe("Hi");
    expect(parseSms("smsto:")).toBeNull();
  });

  it("tel 前缀大小写不敏感", () => {
    const parsed = parsePayload("TEL:+8613800000000");
    expect(parsed.kind).toBe("tel");
    expect(fieldValue(parsed.raw, "number")).toBe("+8613800000000");
  });

  it("geo 支持 ?z= 并保留回填", () => {
    const parsed = parsePayload("geo:39.9042,116.4074?z=15");
    expect(parsed.kind).toBe("geo");
    expect(fieldValue(parsed.raw, "lat")).toBe("39.904200");
    expect(fieldValue(parsed.raw, "lng")).toBe("116.407400");
    expect(parsed.reuse?.fields).toEqual({ lat: "39.904200", lng: "116.407400" });
    expect(parseGeo("geo:1,2")?.zoom).toBe("");
  });

  it("geo 越界降级为文本", () => {
    const parsed = parsePayload("geo:91,0");
    expect(parsed.kind).toBe("text");
    expect(parsed.notes.join("")).toContain("位置");
  });
});

describe("只读类型与兜底", () => {
  it("日历事件可解析但不可回填", () => {
    const parsed = parsePayload(
      "BEGIN:VEVENT\r\nSUMMARY:会议\r\nDTSTART:20261028T100000\r\nLOCATION:会议室\r\nEND:VEVENT",
    );
    expect(parsed.kind).toBe("vevent");
    expect(fieldValue(parsed.raw, "summary")).toBe("会议");
    expect(parsed.reuse).toBeNull();
  });

  it("OTP 不展示密钥", () => {
    const parsed = parsePayload("otpauth://totp/ACME:alice?secret=JBSWY3DPEHPK3PXP&issuer=ACME");
    expect(parsed.kind).toBe("otp");
    expect(fieldValue(parsed.raw, "issuer")).toBe("ACME");
    expect(fieldValue(parsed.raw, "account")).toBe("alice");
    expect(parsed.fields.some((field) => field.value.includes("JBSWY3DPEHPK3PXP"))).toBe(false);
    expect(parsed.reuse).toBeNull();
  });

  it("普通文本落到文本类型，原始串保留", () => {
    const parsed = parsePayload("  你好  ");
    expect(parsed.kind).toBe("text");
    expect(parsed.raw).toBe("  你好  ");
    expect(parsed.fields[0].value).toBe("  你好  ");
    expect(parsed.reuse).toEqual({ type: "text", fields: { content: "  你好  " } });
  });

  it("危险 scheme 只做说明，不改变原始内容", () => {
    const parsed = parsePayload("javascript:alert(1)");
    expect(parsed.kind).toBe("text");
    expect(parsed.raw).toBe("javascript:alert(1)");
    expect(parsed.notes.join("")).toContain("不支持的协议");
  });

  it("空内容也返回可渲染结果", () => {
    const parsed = parsePayload("");
    expect(parsed.kind).toBe("text");
    expect(parsed.notes.join("")).toContain("为空");
  });
});
