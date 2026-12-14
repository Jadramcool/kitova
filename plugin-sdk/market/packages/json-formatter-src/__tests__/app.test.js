import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { beforeAll, describe, expect, it } from "vitest";

const htmlPath = resolve(__dirname, "..", "index.html");

const calls = [];
const chromeState = { footerStatus: "", footerTone: "", activeTab: "" };
const chromeTabHandlers = [];
function fakeInvoke(command, args) {
  calls.push({ command, args });
  if (command === "storage_load") return Promise.resolve({});
  if (command === "storage_save") return Promise.resolve(null);
  if (command === "clipboard_write") return Promise.resolve(null);
  if (command === "clipboard_read") return Promise.resolve('{"pasted":true}');
  return Promise.reject(new Error("unknown " + command));
}

const fakeWindow = {
  isMaximized: () => Promise.resolve(false),
  onResized: () => Promise.resolve(() => {}),
  onThemeChanged: () => Promise.resolve(() => {}),
  theme: () => Promise.resolve("light"),
};

function mount() {
  const html = readFileSync(htmlPath, "utf8");
  const body = html.slice(html.indexOf("<body>") + 6, html.indexOf("</body>"));
  document.body.innerHTML = body.replace(/<script[\s\S]*?<\/script>/g, "");
  window.__TAURI__ = {
    core: { invoke: fakeInvoke },
    window: { getCurrentWindow: () => fakeWindow },
  };
  window.KitovaChrome = {
    setState: (state) => Object.assign(chromeState, state),
    onTab: (handler) => chromeTabHandlers.push(handler),
    requestClose: () => {},
  };
}

function wait(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function lastCall(command) {
  const found = calls.filter((c) => c.command === command);
  return found[found.length - 1];
}

beforeAll(async () => {
  mount();
  await import("../js/app.js");
  await wait(20);
}, 30_000);

describe("插件界面", () => {
  it("向宿主提交标题栏页签和 footer 模型", () => {
    expect(chromeState.tabs.map((tab) => tab.id)).toEqual(["edit", "diff"]);
    expect(chromeState.activeTab).toBe("edit");
    expect(chromeState.footerStatus).toContain("就绪");
  });

  it("kitova:theme 切换宿主主题", () => {
    window.dispatchEvent(new CustomEvent("kitova:theme", { detail: { theme: "dark" } }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    window.dispatchEvent(new CustomEvent("kitova:theme", { detail: { theme: "light" } }));
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("首次使用默认字号 14px", () => {
    expect(document.documentElement.style.fontSize).toBe("");
    expect(document.documentElement.style.getPropertyValue("--json-content-size")).toBe("14px");
    expect(document.getElementById("fontVal").textContent).toBe("14");
  });

  it("格式化按 2 空格缩进", () => {
    const input = document.getElementById("input");
    input.value = '{"a":1,"b":[1,2]}';
    document.getElementById("btnFormat").click();
    expect(input.value).toBe('{\n  "a": 1,\n  "b": [\n    1,\n    2\n  ]\n}');
    expect(chromeState.footerStatus).toContain("已格式化");
  });

  it("压缩去掉空白", () => {
    const input = document.getElementById("input");
    input.value = '{\n  "a": 1\n}';
    document.getElementById("btnMinify").click();
    expect(input.value).toBe('{"a":1}');
  });

  it("非法 JSON 报出行列", () => {
    const input = document.getElementById("input");
    input.value = '{"a": }';
    document.getElementById("btnFormat").click();
    expect(chromeState.footerStatus).toContain("行");
    expect(chromeState.footerTone).toBe("err");
  });

  it("右侧树形随编辑内容自动渲染", async () => {
    const input = document.getElementById("input");
    input.value = '{"a":1}';
    document.getElementById("btnFormat").click();
    await wait(220);
    expect(document.querySelectorAll("#treeBox .tree-row").length).toBe(2);
    expect(document.getElementById("byteInfo").textContent).toContain("B");
  });

  it("双击树行切换展开/折叠", async () => {
    const input = document.getElementById("input");
    input.value = '{"a":{"b":1}}';
    document.getElementById("btnFormat").click();
    await wait(220);
    const rows = () => document.querySelectorAll("#treeBox .tree-row").length;
    expect(rows()).toBe(3);
    const rootRow = document.querySelector("#treeBox .tree-row");
    // 真实双击：第一击选中（不重建 DOM），第二击在同一节点上触发 dblclick
    rootRow.dispatchEvent(new Event("click", { bubbles: true }));
    expect(document.querySelector("#treeBox .tree-row")).toBe(rootRow);
    expect(rootRow.classList.contains("is-selected")).toBe(true);
    rootRow.dispatchEvent(new Event("dblclick", { bubbles: true }));
    expect(rows()).toBe(1);
    document.querySelector("#treeBox .tree-row").dispatchEvent(new Event("dblclick", { bubbles: true }));
    expect(rows()).toBe(3);
  });

  it("点折叠按钮后只剩根节点", async () => {
    const input = document.getElementById("input");
    input.value = '{"a":{"b":1}}';
    document.getElementById("btnFormat").click();
    await wait(220);
    document.getElementById("btnCollapse").click();
    expect(document.querySelectorAll("#treeBox .tree-row").length).toBe(1);
    document.getElementById("btnExpand").click();
    expect(document.querySelectorAll("#treeBox .tree-row").length).toBe(3);
  });

  it("比对用独立页签并给出差异", () => {
    chromeTabHandlers[0]("diff");
    expect(document.getElementById("view-diff").hidden).toBe(false);
    expect(document.getElementById("view-edit").hidden).toBe(true);
    document.getElementById("diffA").value = '{"a":1}';
    document.getElementById("diffB").value = '{"a":2}';
    document.getElementById("btnDiffJson").click();
    expect(document.querySelectorAll("#diffBox .diff-row").length).toBe(1);
    expect(chromeState.footerStatus).toContain("结构差异 1 处");
    chromeTabHandlers[0]("edit");
    expect(document.getElementById("view-edit").hidden).toBe(false);
  });

  it("导出菜单里的复制为 YAML 会写剪贴板", async () => {
    document.getElementById("input").value = '{"a":1}';
    document.getElementById("btnExport").click();
    expect(document.getElementById("exportMenu").hidden).toBe(false);
    document.querySelector('#exportMenu button[data-copy="yaml"]').click();
    await wait(10);
    expect(lastCall("clipboard_write").args.text).toBe("a: 1\n");
    expect(chromeState.footerStatus).toContain("YAML");
  });

  it("更多菜单的示例动作会填充内容", () => {
    document.getElementById("btnMore").click();
    document.querySelector('#moreMenu button[data-act="sample"]').click();
    expect(document.getElementById("input").value).toContain("Kitova");
    expect(chromeState.footerStatus).toContain("示例");
  });

  it("文档库入口已移除，只留快照", () => {
    expect(document.getElementById("btnSave")).toBe(null);
    expect(document.getElementById("docChip")).toBe(null);
    document.getElementById("btnMore").click();
    document.querySelector('#moreMenu button[data-act="history"]').click();
    const dialog = document.getElementById("historyDialog");
    expect(dialog.hidden).toBe(false);
    expect(dialog.querySelector("#docName")).toBe(null);
    expect(dialog.querySelector("#btnSaveDoc")).toBe(null);
    expect(dialog.querySelector("#btnSaveAs")).toBe(null);
    expect(dialog.querySelector("#docList")).toBe(null);
    document.getElementById("btnCloseHistory").click();
    expect(dialog.hidden).toBe(true);
  });

  it("快照弹窗记录快照并写回宿主存储", async () => {
    const input = document.getElementById("input");
    input.value = '{"snapShot":1}';
    input.dispatchEvent(new Event("input", { bubbles: true }));
    document.getElementById("btnMore").click();
    document.querySelector('#moreMenu button[data-act="history"]').click();
    document.getElementById("btnSnapshot").click();
    await wait(20);
    expect(lastCall("storage_save").args.data.snapshots.length).toBe(1);
    expect(document.querySelectorAll("#snapList .doc-row").length).toBe(1);
    document.getElementById("btnCloseHistory").click();
    expect(document.getElementById("historyDialog").hidden).toBe(true);
  });

  it("导出菜单点 CSV 会触发下载而不报错", () => {
    document.getElementById("input").value = '[{"a":1},{"a":2}]';
    const created = [];
    const original = document.createElement.bind(document);
    document.createElement = (tag) => {
      const el = original(tag);
      if (tag === "a") el.click = () => created.push(el.download);
      return el;
    };
    try {
      document.getElementById("btnExport").click();
      document.querySelector('#exportMenu button[data-export="csv"]').click();
    } finally {
      document.createElement = original;
    }
    expect(created[0]).toMatch(/\.csv$/);
    expect(chromeState.footerStatus).toContain("已导出");
  });
  it("拖动字号滑块只改 JSON 内容字号并持久化", async () => {
    const range = document.getElementById("rngFont");
    expect(range).toBeTruthy();
    range.value = "18";
    range.dispatchEvent(new Event("input"));
    expect(document.documentElement.style.fontSize).toBe("");
    expect(document.documentElement.style.getPropertyValue("--json-content-size")).toBe("18px");
    expect(chromeState.footerStatus).toContain("18px");
    expect(document.getElementById("fontVal").textContent).toBe("18");
    await wait(520);
    expect(lastCall("storage_save").args.data.settings.fontSize).toBe(18);
  });

  it("双击滑块恢复自动字号", () => {
    document.getElementById("rngFont").dispatchEvent(new Event("dblclick"));
    expect(document.documentElement.style.fontSize).toBe("");
    expect(document.documentElement.style.getPropertyValue("--json-content-size")).toBe("");
    expect(chromeState.footerStatus).toContain("自动");
  });

  it("工具栏设置控件使用固定 px 尺寸（拖拽不受字号影响）", () => {
    const css = readFileSync(resolve(__dirname, "..", "css", "app.css"), "utf8");
    expect(css).toContain('.zoom input[type="range"] { width: 84px;');
    expect(css).not.toMatch(/\.zoom input\[type="range"\] \{ width: [\d.]+rem/);
  });

  it("字号只作用于 JSON 内容，不改变全局界面字号", () => {
    const css = readFileSync(resolve(__dirname, "..", "css", "app.css"), "utf8");
    expect(css).toContain("--kt-fs-md: 14px;");
    expect(css).toContain("--json-content-size: 14px;");
    expect(css).toContain("--fs-mono: var(--json-content-size);");

    const range = document.getElementById("rngFont");
    range.value = "20";
    range.dispatchEvent(new Event("input"));
    expect(document.documentElement.style.fontSize).toBe("");
    expect(document.documentElement.style.getPropertyValue("--json-content-size")).toBe("20px");
    expect(document.getElementById("fontVal").textContent).toBe("20");
  });

  it("右键树行接管默认菜单并给出复制项", async () => {
    const input = document.getElementById("input");
    input.value = '{"a":{"b":1}}';
    document.getElementById("btnFormat").click();
    await wait(220);
    document.getElementById("btnExpand").click();
    expect(document.querySelectorAll("#treeBox .tree-row").length).toBe(3);
    const row = document.querySelector("#treeBox .tree-row");
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 40, clientY: 60 });
    row.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    const menu = document.getElementById("ctxMenu");
    expect(menu.hidden).toBe(false);
    const labels = Array.from(menu.querySelectorAll("button")).map((b) => b.firstChild.textContent);
    expect(labels).toContain("复制键名");
    expect(labels).toContain("复制值");
    expect(labels).toContain("复制路径");
    expect(labels).toContain("折叠此节点");
    expect(row.classList.contains("is-selected")).toBe(true);
    Array.from(menu.querySelectorAll("button")).find((b) => b.firstChild.textContent === "折叠此节点").click();
    expect(document.querySelectorAll("#treeBox .tree-row").length).toBe(1);
  });

  it("右键复制路径与键值对写剪贴板", async () => {
    const row = document.querySelector("#treeBox .tree-row");
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 20, clientY: 20 }));
    const menu = document.getElementById("ctxMenu");
    const pick = (label) => Array.from(menu.querySelectorAll("button")).find((b) => b.firstChild.textContent === label);
    pick("复制路径").click();
    await wait(10);
    expect(lastCall("clipboard_write").args.text).toBe("$");
    row.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 20, clientY: 20 }));
    pick("复制键值对").click();
    await wait(10);
    const text = lastCall("clipboard_write").args.text;
    expect(text.startsWith('"$": ')).toBe(true);
    expect(text).toContain('"b": 1');
  });

  it("右键编辑区可以粘贴剪贴板内容", async () => {
    const input = document.getElementById("input");
    input.value = '{"a":1}';
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.selectionStart = input.value.length;
    input.selectionEnd = input.value.length;
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 });
    input.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    const menu = document.getElementById("ctxMenu");
    const labels = Array.from(menu.querySelectorAll("button")).map((b) => b.textContent);
    expect(labels).toContain("粘贴");
    expect(labels).toContain("全选");
    Array.from(menu.querySelectorAll("button")).find((b) => b.textContent === "粘贴").click();
    await wait(20);
    expect(input.value).toContain('{"pasted":true}');
  });

  it("右键空白处给出整页动作并点击后关闭菜单", () => {
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 10, clientY: 10 });
    document.querySelector(".app-main").dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    const menu = document.getElementById("ctxMenu");
    expect(menu.hidden).toBe(false);
    const labels = Array.from(menu.querySelectorAll("button")).map((b) => b.textContent);
    expect(labels).toContain("格式化");
    expect(labels).toContain("展开全部树节点");
    Array.from(menu.querySelectorAll("button")).find((b) => b.textContent === "折叠全部树节点").click();
    expect(menu.hidden).toBe(true);
  });

  it("Ctrl+加号调大字号且不超过上限", () => {
    for (let i = 0; i < 20; i += 1) {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "+", ctrlKey: true, bubbles: true }));
    }
    expect(document.documentElement.style.fontSize).toBe("");
    expect(document.documentElement.style.getPropertyValue("--json-content-size")).toBe("22px");
  });

  it("Ctrl+S 只记录快照，不再有文档保存", async () => {
    const input = document.getElementById("input");
    input.value = '{"snapTwo":2}';
    input.dispatchEvent(new Event("input", { bubbles: true }));
    const snapCount = lastCall("storage_save").args.data.snapshots.length;
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "s", ctrlKey: true, bubbles: true }));
    await wait(20);
    expect(lastCall("storage_save").args.data.snapshots.length).toBe(snapCount + 1);
    expect(chromeState.footerStatus).toContain("快照");
  });

  it("Ctrl+O 打开本地文件选择框", () => {
    const picker = document.getElementById("fileOpen");
    const original = picker.click;
    let opened = 0;
    picker.click = () => {
      opened += 1;
    };
    try {
      document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "o", ctrlKey: true, bubbles: true }));
    } finally {
      picker.click = original;
    }
    expect(opened).toBe(1);
  });

  it("导出菜单可复制美化/压缩 JSON，更多菜单分组齐全", () => {
    document.getElementById("btnExport").click();
    const copies = Array.from(document.querySelectorAll("#exportMenu button[data-copy]")).map((b) => b.dataset.copy);
    expect(copies).toContain("json");
    expect(copies).toContain("min");
    document.getElementById("btnMore").click();
    const acts = Array.from(document.querySelectorAll("#moreMenu button[data-act]")).map((b) => b.dataset.act);
    expect(acts).toContain("open-file");
    expect(acts).toContain("snapshot");
    expect(acts).toContain("help");
    const titles = Array.from(document.querySelectorAll("#moreMenu .menu-title")).map((n) => n.textContent);
    expect(titles).toEqual(["编辑", "从文件或其它格式导入", "从树中取值", "存储", "帮助"]);
  });

  it("帮助对话框显示版本、快捷键与存储占用", () => {
    document.getElementById("btnMore").click();
    document.querySelector('#moreMenu button[data-act="help"]').click();
    const dialog = document.getElementById("helpDialog");
    expect(dialog.hidden).toBe(false);
    const body = document.getElementById("helpBody").textContent;
    expect(body).toContain("JSON 工具 v1.0.0");
    expect(body).toContain("Ctrl + S");
    expect(body).toContain("本地存储");
    expect(body).toContain("快照");
    expect(body).not.toContain("文档");
    document.body.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(dialog.hidden).toBe(true);
  });

  it("没有文件名时导出用时间戳命名", async () => {
    const created = [];
    const original = document.createElement.bind(document);
    document.createElement = (tag) => {
      const el = original(tag);
      if (tag === "a") el.click = () => created.push(el.download);
      return el;
    };
    try {
      document.getElementById("input").value = '{"a":1}';
      document.getElementById("btnExport").click();
      document.querySelector('#exportMenu button[data-export="json"]').click();
    } finally {
      document.createElement = original;
    }
    expect(created.length).toBe(1);
    expect(created[0]).toMatch(/^json-\d{8}-\d{4}\.json$/);
  });

  it("工具栏下拉用 fixed 定位并贴按钮（不被工具栏裁切）", () => {
    window.innerWidth = 620;
    window.innerHeight = 520;
    document.getElementById("btnMore").click();
    const menu = document.getElementById("moreMenu");
    expect(menu.hidden).toBe(false);
    expect(menu.style.left.endsWith("px")).toBe(true);
    expect(menu.style.top.endsWith("px")).toBe(true);
    const css = readFileSync(resolve(__dirname, "..", "css", "app.css"), "utf8");
    const block = css.slice(css.indexOf(".menu {"), css.indexOf(".menu[hidden]"));
    expect(block).toContain("position: fixed");
    expect(block).not.toContain("position: absolute");
    expect(menu.parentElement).toBe(document.body);
    expect(document.getElementById("exportMenu").parentElement).toBe(document.body);
    document.getElementById("btnMore").click();
    expect(menu.hidden).toBe(true);
  });
});
