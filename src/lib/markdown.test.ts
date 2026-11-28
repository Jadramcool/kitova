import { describe, expect, it } from "vitest";
import {
  markdownExcerpt,
  prefixMarkdownLines,
  renderMarkdown,
  wrapMarkdownSelection,
} from "./markdown";

describe("markdown helpers", () => {
  it("renders common markdown while escaping raw html", () => {
    const html = renderMarkdown("# 标题\n\n**粗体**\n\n<script>alert(1)</script>");
    expect(html).toContain("<h1>标题</h1>");
    expect(html).toContain("<strong>粗体</strong>");
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
  });

  it("blocks dangerous links and remote image rendering", () => {
    const html = renderMarkdown("[x](javascript:alert(1))\n\n![远程](https://example.com/a.png)");
    expect(html.toLowerCase()).not.toContain('href="javascript:');
    expect(html).not.toContain("<img");
    expect(html).toContain("图片：远程");
  });

  it("creates readable excerpts from markdown", () => {
    expect(markdownExcerpt("## 标题\n\n- **正文**\n- [链接](https://example.com)")).toBe(
      "标题 正文 链接",
    );
  });

  it("wraps a selection or inserts a placeholder", () => {
    expect(wrapMarkdownSelection("hello", 0, 5, "**", "**", "粗体")).toEqual({
      value: "**hello**",
      selectionStart: 2,
      selectionEnd: 7,
    });
    expect(wrapMarkdownSelection("", 0, 0, "`", "`", "代码")).toEqual({
      value: "`代码`",
      selectionStart: 1,
      selectionEnd: 3,
    });
  });

  it("prefixes and removes prefixes from selected lines", () => {
    const added = prefixMarkdownLines("one\ntwo", 0, 7, "- ", "列表");
    expect(added.value).toBe("- one\n- two");
    const removed = prefixMarkdownLines(added.value, 0, added.value.length, "- ", "列表");
    expect(removed.value).toBe("one\ntwo");
  });
});
