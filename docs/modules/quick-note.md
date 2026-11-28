# 速记

> 全局热键唤起的轻量便签。目标不是做完整笔记软件，而是把临时文字、截图和口述内容
> 快速落到本地，再一键收起。

## 入口与窗口

- 系统插件功能：`plugin:system:quick-note`（`module` / `host`）。
- 默认全局热键：`Ctrl+Alt+N`；再次按下收起，也可在工具箱卡片或设置页改键。
- 窗口 label：`quick-note`；860×620，最小 640×460，无边框、置顶、关闭即释放 WebView。
- 前端路由：`index.html#/quick-note`；实现：`src/QuickNoteView.vue`。

## 能力

- **标题与正文**：标题独立编辑（最多 120 字符），正文单独保存；旧数据没有标题时仍可读取，
  列表会用正文首行作为回退标题。左侧搜索同时匹配标题与正文。
- **Markdown 正文**：正文源码按 Markdown 保存，编辑器提供标题 / 粗体 / 斜体 / 代码 / 列表 /
  引用 / 链接快捷工具。正文支持三种视图并共享同一份 Markdown：
  - `源码`：只显示 Markdown 源码；
  - `分栏`：左侧输入源码，右侧同步渲染；
  - `即时`：Tiptap/ProseMirror 单区域即时渲染，输入 `#`、`-`、`>`、代码块、粗体等语法会直接转换。

  `Ctrl+1/2/3` 可快速切换三种视图；旧纯文本记录本身就是合法 Markdown，无需转换。

- **文字**：多条速记，自动保存；`Ctrl+N` 新建，`Ctrl+Enter` 保存并收起，`Esc` 收起。
- **贴图**：在编辑区 `Ctrl+V` 粘贴截图、拖入图片，或用「添加贴图」选择文件。
  仅接受 PNG / JPEG / WebP / GIF，单张 8 MB，单条最多 12 张。
- **语音输入**：调用 Windows 本机 `System.Speech` 听写一次，最长等待 15 秒；识别文本插入
  当前光标位置。该路径不依赖 WebView 麦克风权限或云端语音服务。

## 数据与边界

- 落盘：`%APPDATA%\app.kitova.desktop\quick-notes.json`，使用 `store::atomic` 原子写。
- 上限：200 条、单条文本 200 KB、贴图总量 48 MB。
- 数据版本 3；每条记录显式保存 `format: "markdown"`，旧数据缺字段时自动按 Markdown 读取。
- 预览关闭原始 HTML，拒绝 `javascript:` / `data:` / `file:` 等危险链接；Markdown 图片语法只显示
  文字占位，实际贴图仍通过独立附件区管理，避免远程图片跟踪。
- 即时渲染使用 `@tiptap/markdown` 双向解析 / 序列化；切回源码或分栏时仍得到标准 Markdown。
- 贴图只允许位图 data URL，拒绝 SVG / 远程 URL，避免把可执行内容带进页面。
- 速记命令只授权给宿主窗口，不向 web 插件开放。
- 语音识别依赖 Windows 语音识别语言包与默认麦克风；不可用时页面显示原始错误，不伪造成功。

## 代码位置

- 宿主：`src-tauri/src/quick_note.rs`
- 前端：`src/QuickNoteView.vue`、`src/components/system-tools/SystemToolShell.vue`
- 类型 / API：`src/types/quickNote.ts`、`src/api/index.ts`
- 功能声明：`src-tauri/system-plugin/plugin.json`、`src-tauri/src/toolbox/run.rs`
