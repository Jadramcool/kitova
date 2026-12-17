import { Editor } from "@tiptap/core";
import { afterEach, describe, expect, it } from "vitest";
import { createTiptapMarkdownExtensions, safeTiptapUrl } from "./tiptapMarkdown";

let editor: Editor | undefined;

afterEach(() => {
  editor?.destroy();
  editor = undefined;
});

describe("tiptap markdown", () => {
  it("parses markdown into rich text and serializes it back", () => {
    editor = new Editor({
      element: document.createElement("div"),
      extensions: createTiptapMarkdownExtensions(),
      content: "## 标题\n\n正文 **粗体**\n\n- 一\n- 二",
      contentType: "markdown",
    });

    expect(editor.getHTML()).toContain("<h2>标题</h2>");
    expect(editor.getHTML()).toContain("<strong>粗体</strong>");
    const markdown = editor.getMarkdown();
    expect(markdown).toContain("## 标题");
    expect(markdown).toContain("**粗体**");
    expect(markdown).toContain("- 一");
  });

  it("supports rich-text commands used by the instant toolbar", () => {
    editor = new Editor({
      element: document.createElement("div"),
      extensions: createTiptapMarkdownExtensions(),
      content: "选中文本",
      contentType: "markdown",
    });
    editor.commands.selectAll();
    editor.chain().focus().toggleBold().run();
    expect(editor.getMarkdown()).toContain("**选中文本**");
  });

  it("rejects dangerous editor links", () => {
    const validate = (url: string) => !/^javascript:/i.test(url);
    expect(safeTiptapUrl("javascript:alert(1)", validate)).toBe(false);
    expect(safeTiptapUrl("ms-msdt:/id", validate)).toBe(false);
    expect(safeTiptapUrl("data:text/html,hi", validate)).toBe(false);
    expect(safeTiptapUrl("file:///C:/Windows/win.ini", validate)).toBe(false);
    expect(safeTiptapUrl("https://example.com", validate)).toBe(true);
    expect(safeTiptapUrl("mailto:user@example.com", validate)).toBe(true);
  });

  it("does not turn raw html or dangerous links into executable markup", () => {
    editor = new Editor({
      element: document.createElement("div"),
      extensions: createTiptapMarkdownExtensions(),
      content: '<img src=x onerror="alert(1)">\n\n[x](javascript:alert(1))',
      contentType: "markdown",
    });
    const html = editor.getHTML().toLowerCase();
    expect(html).not.toContain("<img");
    expect(html).not.toContain("onerror");
    expect(html).not.toContain('href="javascript:');
  });
});
