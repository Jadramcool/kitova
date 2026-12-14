# Kitova 插件开发指南

插件是**纯 HTML/JS**，跑在宿主分配的独立 WebView 窗口里（崩溃隔离）。
宿主通过 `plugin://` 协议提供你的静态资源，并注入 `window.__TAURI__` 供你回调宿主能力。

---

## 1. 插件目录结构

```
<插件目录>/
├─ plugin.json        清单（必需）
├─ index.html         入口页面（entry 指向它）
└─ …                  其它资源（CSS / JS / 图片 / 你自己的 exe）
```

> **目录名规则**：装在 `%APPDATA%\app.kitova.desktop\plugins\` 下的插件，
> 目录名**必须等于** `plugin.json` 的 `id`，否则会被跳过。
> 开发目录（见第 6 节）不受此限制。

---

## 2. plugin.json

最小可用清单只需要三个字段：

```json
{
  "id": "my-plugin",
  "name": "我的插件",
  "version": "0.1.0"
}
```

完整字段：

| 字段          | 必填 | 说明                                                             |
| ------------- | ---- | ---------------------------------------------------------------- |
| `id`          | ✅   | 唯一 ID，`^[a-z0-9_-]{1,64}$`（小写字母 / 数字 / `-` / `_`）     |
| `name`        | ✅   | 显示名称，≤ 32 字符                                              |
| `version`     | ✅   | 语义化版本，`^\d+\.\d+\.\d+$`                                    |
| `apiVersion`  |      | 插件 API 版本，当前为 `1`；缺省按 `1` 兼容处理                   |
| `minHostVersion` |   | 最低宿主版本，如 `0.1.0`；宿主版本不足时插件加载失败              |
| `description` |      | 一句话描述，≤ 200 字符                                           |
| `entry`       |      | 入口 HTML，默认 `index.html`，必须是插件目录内的相对路径        |
| `hotkey`      |      | 全局热键，如 `ctrl+alt+shift+h`（需同时声明 `hotkey` 权限）      |
| `permissions` |      | 权限集合，缺省 = `["storage"]`（见第 4 节）                      |
| `features`    |      | 暴露给「工具箱」的功能（见第 5 节）                              |
| `window`      |      | 插件窗口尺寸 / 最小尺寸 / 是否无边框 / 是否可缩放（见第 3.6 节） |
| `native`      |      | 原生 sidecar 进程配置（见第 3.5 节）                             |
| `system`      |      | **宿主保留**：仅供宿主自带的系统插件声明，普通插件声明会被判为加载失败 |

编辑器补全：`plugin-sdk/schema/plugin.schema.json` 是 JSON Schema，
在 `plugin.json` 顶部加一行即可获得补全与校验：

```json
{ "$schema": "../plugin-sdk/schema/plugin.schema.json", "id": "my-plugin", … }
```

---

## 3. 宿主 API

宿主注入 `window.__TAURI__`（`withGlobalTauri`），用 `invoke` 调用：

```js
const { invoke } = window.__TAURI__.core;
```

**插件能调用的宿主能力只有下面这些。** 插件窗口的 Tauri ACL 只放了核心 IPC，
剪贴板、通知等能力命令都不在你的白名单里 —— 想用必须经宿主能力桥，而桥会查权限。

### 3.1 KV 存储 —— 需要 `storage`

按插件身份自动隔离，你不用管命名空间。

```js
const data = await invoke("storage_load"); // → 任意 JSON 对象
await invoke("storage_save", { data: { count: 1 } });
```

存储落盘在 `%APPDATA%\app.kitova.desktop\plugin-storage\<插件ID>\store.json`。
Windows 上文件正文使用当前用户的 DPAPI 加密；插件仍按普通 JSON 对象读写，
旧版明文存储会在首次读取后自动迁移。

### 3.2 读剪贴板 —— 需要 `clipboard:read`

```js
const text = await invoke("clipboard_read"); // → string（可能为空串）
```

### 3.3 写剪贴板 —— 需要 `clipboard:write`

```js
await invoke("clipboard_write", { text: "要复制的内容" });
```

### 3.4 系统通知 —— 需要 `notification`

```js
await invoke("notify", { title: "标题", body: "正文" });
```

### 3.5 调用原生进程 —— 需要 `native`

先在清单里声明 sidecar：

```json
{
  "permissions": ["native"],
  "native": { "command": "native/my-sidecar.exe", "args": [] }
}
```

```js
const result = await invoke("native_call", {
  method: "info", // 方法名由你自己定义
  params: { key: "value" },
});
```

宿主负责**拉起与回收**：首次 `native_call` 时启动进程，插件窗口销毁时结束它。
进程与宿主之间是 JSON-RPC（stdin/stdout），具体协议由你实现
（参考 `plugin-sdk/market/packages/sysinfo-src/native/sysinfo-sidecar/`）。

普通方法 5 秒超时；`save_image` / `pick_images` 这两个会等用户操作的方法放宽到 180 秒，
避免用户还在选目录时宿主就报超时。

`command` 必须在插件目录内 —— 绝对路径和 `..` 会被拒绝。

### 3.6 窗口尺寸与外观（`window`）

插件窗口默认 520×460、有系统标题栏。需要完整工作台时，在清单里声明：

```json
{
  "window": {
    "width": 1080,
    "height": 720,
    "minWidth": 900,
    "minHeight": 600,
    "decorations": false,
    "chrome": "host",
    "resizable": true
  }
}
```

| 字段          | 默认             | 约束 / 说明 |
| ------------- | ---------------- | ----------- |
| `width`       | 520              | 320–3840，越界会夹到范围内 |
| `height`      | 460              | 240–2160 |
| `minWidth`    | 360              | 200–3840，且不会大于 `width` |
| `minHeight`   | 320              | 160–2160，且不会大于 `height` |
| `decorations` | true             | 兼容字段；声明 `chrome` 后以 `chrome` 为准 |
| `chrome`      | 按 `decorations` | `native` / `host` / `custom` |
| `resizable`   | true             | 是否允许用户缩放 |

窗口外壳模式：

- `native`：系统原生标题栏，插件只写内容；
- `host`：Kitova 提供标题栏、页签、置顶/最小化/最大化/关闭和 Footer，插件 iframe 只写内容；
- `custom`：无边框，插件自绘完整标题栏与窗控。

旧清单不写 `chrome` 时，`decorations: true` 仍按 `native` 解析，
`decorations: false` 仍按 `custom` 解析。

Host 模式下，宿主会自动注入 `window.KitovaChrome`。插件不要再绘制自己的标题栏和 Footer：

```js
window.KitovaChrome?.setState({
  title: "JSON 工具",
  badge: "仅本地处理",
  tabs: [
    { id: "edit", label: "编辑" },
    { id: "diff", label: "比对" },
  ],
  activeTab: "edit",
  footerItems: [{ keys: ["Ctrl", "Enter"], label: "格式化" }],
  footerStatus: "已就绪",
  footerTone: "ok",
});

window.KitovaChrome?.onTab((id) => {
  // 切换插件内部视图
});
```

需要保存时调用 `window.KitovaChrome?.requestClose()`。需要阻止关闭（例如文件操作仍在执行）时，注册 Host Chrome 的关闭前检查：

```js
const dispose = window.KitovaChrome?.onBeforeClose(() => {
  if (busy) return false;
  return true;
});
```

Host Chrome 的关闭按钮和系统关闭请求都会先执行该检查，允许后才由顶层窗口 `destroy()`。Host iframe 内不要直接用 `getCurrentWindow().onCloseRequested()` 做窗口生命周期控制。二维码、JSON 工具与文件工具箱是当前 Host Chrome 参考实现。

### 3.6.1 统一窗口桥：`KitovaWindow`

宿主会自动向每个插件 HTML 注入 `window.KitovaWindow`。它屏蔽了 Host iframe 和 Custom 顶层窗口的差异，插件无需自己判断当前 `chrome` 模式。

```js
await window.KitovaWindow?.close();
await window.KitovaWindow?.minimize();
await window.KitovaWindow?.toggleMaximize();
await window.KitovaWindow?.setAlwaysOnTop(true);

const maximized = await window.KitovaWindow?.isMaximized();
const pinned = await window.KitovaWindow?.isAlwaysOnTop();
```

`close()` / `requestClose()` / `destroy()` 是等价别名：

| 窗口模式 | 实际行为 |
| --- | --- |
| `host` | 通过宿主关闭握手，执行 `before-close` 检查后销毁顶层窗口 |
| `custom` | 直接调用当前 Tauri Window 的 `destroy()` |
| `native` | 系统标题栏负责，插件通常无需调用 |

新插件应优先使用 `KitovaWindow.close()`。不要再使用浏览器 `window.close()`；Custom Chrome 也不需要直接操作 `getCurrentWindow()`。
`KitovaChrome.requestClose()` 仅为 Host Chrome 兼容入口保留。

### 3.7 项目右键菜单：`KitovaContextMenu`

宿主会接管所有插件页面的 `contextmenu` 事件，不再显示 WebView2 默认菜单，
并自动注入 `window.KitovaContextMenu`。这个能力只改变前端交互，不需要额外声明权限。

注册当前页面的菜单来源：

```js
const dispose = window.KitovaContextMenu?.use((context) => {
  const row = context.target?.closest?.("[data-entry-id]");
  if (!row) return null; // 交给默认菜单

  return [
    {
      label: "复制 ID",
      shortcut: "Ctrl+C",
      action: () => navigator.clipboard.writeText(row.dataset.entryId),
    },
    {
      label: "删除",
      danger: true,
      action: () => removeEntry(row.dataset.entryId),
    },
  ];
});

// 页面卸载时注销
dispose?.();
```

也可以直接显示或关闭菜单：

```js
window.KitovaContextMenu?.show(
  [
    { label: "复制内容", action: () => copyCurrentValue() },
    { separator: true },
    { label: "导出", disabled: !hasResult, action: () => exportResult() },
  ],
  { x: 240, y: 180 },
);

window.KitovaContextMenu?.close();
```

菜单项支持 `label`、`shortcut`、`icon`、`disabled`、`danger`、`checked`
和 `action`（兼容 `run` / `onSelect`）。`{ separator: true }` 或 `"-"` 表示分隔线。
`use()` 返回清理函数；provider 返回 `null` / `undefined` 时继续交给更早注册的 provider，
全部未命中时使用宿主的剪切、复制、粘贴、全选和重新加载菜单。
TypeScript 插件可引用 `plugin-sdk/types/kitova-globals.d.ts` 获得窗口全局类型。

### 3.8 快捷面板输入 —— 需要 `quick-input:read`

快捷面板捕获用户主动按 `Ctrl+V` 粘贴的文本、JSON、文件和图片。只有功能在
`quickInput` 中声明了兼容类型时才会出现在结果里。插件通过自动注入的
`window.KitovaQuickInput.onAvailable` 接收通知，再用一次性命令取走内容：

```json
{
  "permissions": ["storage", "quick-input:read"],
  "features": [
    {
      "id": "open-images",
      "kind": "action",
      "name": "处理粘贴图片",
      "permissions": ["storage", "quick-input:read"],
      "quickInput": ["images"]
    }
  ]
}
```

```js
window.KitovaQuickInput?.onAvailable(async ({ id }) => {
  const payload = await invoke("quick_input_take", { id });
  // payload.types / text / json / files
});
```

- 类型：`text`、`json`、`files`、`images`。
- JSON 文本同时带 `text`；图片同时带 `files`。
- 数据只存在宿主内存 10 分钟，绑定到当前插件功能，取一次后立即删除。
- `files[]` 的 `data` 是标准 Base64；单次最多 50 个文件、总计 32 MB。
- 这是“用户显式粘贴并选择该工具”的能力，不是后台读取剪贴板权限。

---

### 3.9 提供快捷面板实时结果 —— `launcher:provide`

在清单中声明顶层 `launcherProvider.entry` 和 `launcher:provide` 权限，宿主会自动创建不可见的 provider WebView；用户不需要先打开完整插件窗口。页面通过 `window.KitovaLauncher.registerProvider({ name, search })` 注册。快捷面板每次接受非空输入后，宿主把 query 和 `AbortSignal` 交给 provider；provider 返回本次结果。用户选中后，`onActivate(handler)` 收到插件自己的结果 ID。

```json
{
  "launcherProvider": { "entry": "provider.html" },
  "permissions": ["launcher:provide"]
}
```

```js
const disposeProvider = await window.KitovaLauncher?.registerProvider({
  name: "我的搜索",
  async search(query, { signal }) {
    const items = await searchMyData(query, signal);
    return items.map((item) => ({
      id: item.id,
      title: item.title,
      subtitle: item.subtitle,
    }));
  },
});

window.KitovaLauncher?.onActivate((id) => {
  openCurrentResult(id);
});
```

`registerProvider()` 返回一个异步注销函数。一个插件页面只有一个 provider，重复注册会替换旧 provider；页面卸载时调用注销函数。后台页面和完整插件窗口共用同一个 `plugin-{id}` WebView：完整窗口关闭后，下一次快捷面板查询可以重新创建隐藏 provider；撤权、停用、卸载或切页后宿主会清理它。

每次 query 最多 1.5 秒；单 provider 最多 50 条、全局面板最多 256 条。`id` 非空且不能重复，`id` / `title` / `subtitle` 分别最多 2048 / 512 / 2048 UTF-8 字节。必须检查 `signal.aborted`，不要让旧查询覆盖新结果。provider 抛错只标记该 provider，不影响其他 provider。宿主生成的 opaque key 不应由插件缓存，宿主也不会执行插件返回的路径或命令。

完整生命周期、失败语义和验收步骤见[接入指南](../docs/PLUGIN_LAUNCHER_RESULTS.md)；类型声明见 [`types/kitova-globals.d.ts`](types/kitova-globals.d.ts)。不要把它与上一节的粘贴输入通道或 `Ctrl+K` 主窗口命令面板混为一谈。

## 4. 权限模型

### 4.1 可用权限

| 权限              | 能力                       | 强制位置           |
| ----------------- | -------------------------- | ------------------ |
| `storage`         | KV 存储读写                | `storage_*` 命令   |
| `clipboard:read`  | 读剪贴板                   | `clipboard_read`   |
| `clipboard:write` | 写剪贴板                   | `clipboard_write`  |
| `notification`    | 发系统通知                 | `notify`           |
| `hotkey`          | 注册全局热键（配合 `hotkey` 字段） | 热键注册服务 |
| `native`          | 拉起并调用自带 sidecar     | `native_call`      |
| `quick-input:read` | 读取快捷面板交给当前功能的一次性输入 | `quick_input_take` |
| `launcher:provide` | 注册快捷面板实时结果 provider | `launcher_register_provider` / `launcher_query_response` |

> 旧名 `clipboard` 等价于 `clipboard:read` + `clipboard:write`，仍可用。
>
> **`window` 权限不在可用清单里**；窗口外观请用清单里的 `window` 对象，
> 不要用权限表达。名字仍被识别（老清单不会失效），但宿主侧没有对应的权限校验点。

### 4.2 三条必须知道的规则

**① 必须声明，否则调不通。**
校验的是**你声明的清单**，不是用户点了什么：

```rust
// capability/mod.rs
if !covers(&meta.permissions, &[permission.as_str().to_string()]) {
    return Err("插件未声明 'xxx' 权限（请在 plugin.json 的 permissions 中声明）");
}
```

一个只声明 `["storage"]` 的插件，**即使已授权也读不到剪贴板**。
所以「少声明」不是「用户可以不批」，而是那个能力直接不可用。

**② 缺省即 `storage`。**
完全不写 `permissions` 会被兜底成 `["storage"]` —— 因此**每个插件都需要用户授权**
（授权是「全量同意」，见下）。

**③ 清单变了就要重新授权。**
判定是 `granted ⊇ permissions`。你升级后新增一个权限，旧授权记录覆盖不住，
插件会自动退回「待授权」，并关掉已打开的窗口。别指望静默升级。

### 4.3 当前的授权粒度

用户在面板上只有一个「授权并启用」按钮 —— **等于全量同意你声明的所有权限**，
不支持部分授权。所以：

- 只声明真正需要的权限，用户更容易点同意
- 多声明**换不来任何额外能力**，只会让同意页更长、信任成本更高

---

## 5. 把功能放进工具箱：features

不声明 `features` 时，你的插件就是一个「独立窗口应用」。
声明之后，每个功能会**有机会**出现在主面板的**工具箱**里，用户可以直接执行或打开。

> 不声明也**不会从工具箱消失**：宿主会自动补一条以插件显示名命名的打开动作
> （`kind: action`、`host: true`，执行 = 打开你的插件窗口）。
> `features` 的用途是把**更细粒度**的能力暴露出来（比如一个不需要开窗口的动作、
> 一个需要独立窗口的界面）。

> ⚠️ **声明 ≠ 一定显示。** 用户可以在「插件」页点你这个插件的「功能」按钮，
> 逐项把功能移出工具箱（缺省是全部启用）。被移出的功能：
> 不出现在工具箱，也不能执行（宿主会返回「已从工具箱移出（未启用）」）。
> 这是用户对自己界面的控制权，插件无法干预 —— 所以别把插件的关键能力
> 只依赖「用户一定会打开某个 action」，需要独立界面的用 `module`。

```json
{
  "id": "clipboard-history",
  "name": "剪贴板历史",
  "version": "0.1.0",
  "permissions": ["storage", "clipboard:read"],
  "features": [
    {
      "id": "clear",
      "kind": "action",
      "name": "清空剪贴板历史",
      "icon": "\ue74d",
      "description": "一键清掉记录"
    },
    {
      "id": "history",
      "kind": "module",
      "name": "剪贴板历史",
      "icon": "\ue77f",
      "description": "完整界面，独立窗口打开",
      "entry": "modules/history.html",
      "permissions": ["clipboard:read"]
    },
    {
      "id": "json",
      "kind": "module",
      "name": "JSON 格式化",
      "icon": "\ue943",
      "description": "完整界面，独立窗口打开",
      "entry": "modules/json.html"
    }
  ]
}
```

### 三种 kind

| kind     | 形态               | 工具箱里的操作 | 现状                                       |
| -------- | ------------------ | -------------- | ------------------------------------------ |
| `action` | 一次性执行，无界面 | ▶ 执行         | 可用                                       |
| `widget` | 常驻卡片           | —              | **暂不可用**：看板子系统已移除，没有承载物 |
| `module` | 完整界面，独立窗口 | 🪟 打开        | 可用                                       |

> `widget` 仍然可以声明 —— 清单格式没变，宿主照旧校验它（`kind` 枚举、`entry`、`size`）。
> 但当前版本**没有看板**可以承接它：执行时会返回
> 「「功能名」是常驻组件，当前版本还没有看板可以承载它」。
> 需要独立界面的写 `module`，纯后台动作写 `action`。

### 字段

| 字段          | 必填 | 说明                                                        |
| ------------- | ---- | ----------------------------------------------------------- |
| `id`          | ✅   | 插件内唯一，`^[a-z0-9_-]{1,64}$`                            |
| `kind`        | ✅   | `action` / `widget` / `module`                              |
| `name`        | ✅   | 显示名称                                                    |
| `icon`        |      | 系统图标字体的码位（见下）；缺省为 `\ue7c4`                  |
| `description` |      | 一句话说明                                                  |
| `entry`       |      | **`module` 必填**（`widget` 亦必填，但该 kind 暂不可用）；普通 `action` **不应**有；`headless` action 必填 |
| `headless`    |      | 仅普通插件 `action`：在隐藏 WebView 执行 `entry`，不打开可见窗口 |
| `permissions` |      | 该功能需要的能力，**必须是插件 `permissions` 的子集**       |
| `quickInput`  |      | 可接收的快捷面板类型：`text` / `json` / `files` / `images`；非空时须声明 `quick-input:read` |
| `size`        |      | **已无效果**：原本是看板卡片推荐尺寸，看板移除后宿主不再读它 |
| `host`        |      | **宿主保留**：表示功能由宿主实现（不需要 `entry`），仅系统插件可用 |

> **`icon` 请用系统图标字体的码位，不要用 emoji。**
>
> 值是图标字体里那个字符本身。写 JSON 时用 `\uXXXX` 转义，例如：
>
> ```json
> "icon": "\ue77f"   // 剪贴板
> ```
>
> 宿主统一按 Segoe Fluent Icons（Win11）/ Segoe MDL2 Assets（Win10）渲染，
> 这样图标**尺寸走设计令牌、颜色跟随文字（`currentColor`）**，深/浅色主题都自适应；
> emoji 是彩色位图，在深色底上突兀，不同机器上渲染宽度也不一致。
>
> ⚠️ **码位必须同时存在于 Fluent Icons 与 MDL2 Assets**，否则在另一代 Windows
> 上会显示成豆腐块。挑选时注意：`\ue917`（秒表）这类**只在 Fluent Icons 里有**，
> MDL2 里应换成 `\ue916`。本项目已核对的 8 个系统工具图标可作参考
> （`src-tauri/system-plugin/plugin.json`）。
>
> 常用对照（两套字体都有）：`\ue77f` 剪贴板 · `\ue70b` 便签 · `\ue916` 秒表 ·
> `\uea80` 显示器 · `\ue840` 图钉 · `\ue72b` 返回 · `\ued1a` 隐藏 · `\ue756` 运行
>
> 想省事也可以用 emoji（向后兼容），但界面观感会与系统图标不一致。

> **`size` 现在不起作用。** 它原本是看板卡片的推荐尺寸（2 列网格、`w` 1~2、`h` 1~4），
> 看板子系统移除后宿主不再读取这个字段 —— 留在清单里只会被原样解析、不报错。
> 新写的插件不必声明它。

### 校验规则（非法项会被剔除并打日志）

- `id` 合法且在插件内唯一
- 普通 `action` 不应有 `entry`；`headless` action 必须有安全的 `entry`；`widget` / `module` 必须有 `entry`（`host` 功能除外）
- `entry` 必须是插件目录内的安全相对路径（禁 `..`、禁绝对路径）
- `permissions` 必须是插件已声明权限的子集；从工具箱启动该功能时，能力桥会按这个列表执行 Feature 级最小权限检查
- `quickInput` 非空时，插件和功能都必须声明 `quick-input:read`；`widget` / `host` 功能不能接收快捷输入
- 功能页如果会调用能力桥，必须在 `features[].permissions` 里完整声明所需能力；省略等于空权限
- 从插件页直接打开完整插件时不带 Feature 范围，仍使用插件级 `permissions`
- `host` 只允许出现在系统插件（`system: true`）里，普通插件声明会被剔除
- 普通插件目录里声明 `system: true` → 整个插件被判为加载失败（防伪造免授权插件）

> **`host` 是干什么的**：宿主自带能力（置顶 / 隐藏窗口、计时器…）需要一个「归属插件」，
> 但它们的实现是 Rust，不在 WebView 里。所以系统插件
> （`src-tauri/system-plugin/plugin.json`）用 `host: true` 声明这些功能，
> 宿主据此把自己的 Win32 实现挂上去。第三方插件用不到这个字段 —— 你的功能应该写成
> 真实的 `entry` 页面。

### 插件 action 怎么被「执行」：KitovaAction

用户在工具箱里点一个 `action`，宿主做的事情是：**把插件窗口打开（或聚焦），
并告诉它跑哪个功能**。动作逻辑仍然写在你的页面里 —— 宿主不替你实现它。

页面引一行桥脚本，注册一个处理函数即可：

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  KitovaAction.onRun(function (featureId) {
    if (featureId === "do-thing") {
      // 你的逻辑
    }
  });
</script>
```

> 路径以 `/<插件ID>/__kitova/actions.js` 开头。第一个路径段是插件 ID，
> 宿主据此校验窗口身份并返回当前版本，**不要把桥脚本复制进插件目录**。

**两个入口的差异由桥抹平，你不用管**：宿主在窗口是新建的时候把动作写进 URL
（`?kt_action=<功能ID>`），窗口已经开着的时候直接派发事件（**不重新加载**，
你页面里的状态不会丢）。桥把两者统一成 `onRun` 的回调。

`onRun` 可以注册多个处理函数；在注册**之前**到达的动作会排队、注册时补发 ——
所以 `onRun` 写在脚本加载完成的哪个时刻都行。

> 若你不想用桥，也可以自己处理这两个入口：启动时读 `location.search` 的
> `kt_action`，并在 `window` 上监听 `kitova:action` 事件（`event.detail.id` 即功能 ID）。

### 无头动作：不开窗口执行

给 `action` 声明 `headless: true` 和专用 `entry`，宿主会创建隐藏 WebView 执行它，
不打开可见窗口，并把返回值作为执行结果：

```json
{
  "id": "clean",
  "kind": "action",
  "name": "清理缓存",
  "entry": "actions/clean.html",
  "headless": true,
  "permissions": ["storage"]
}
```

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  KitovaAction.onRun(async (featureId, context) => {
    if (featureId !== "clean") return { ok: false, message: "未知动作" };
    await window.__TAURI__.core.invoke("storage_save", { data: {} });
    return { ok: true, message: "缓存已清理" };
  });
</script>
```

- 返回 `{ ok, message }` 或字符串；抛错视为失败；15 秒无结果视为超时。
- 原始 `kitova:action` 事件里可用 `event.detail.requestId`，然后调用
  `KitovaAction.respond(requestId, result)`。
- 隐藏窗口仍按 Feature 的 `permissions` 做能力校验，不显示 UI。
- `headless` 只允许普通插件的 `action`，不能用于 `module` / `widget` / `host` 功能。

### 动态入口：KitovaDynamicFeatures

插件可以在运行时向工具箱 / 快捷面板注册条目。清单声明后台页与权限：

```json
{
  "permissions": ["storage", "dynamic-features:register"],
  "dynamicFeatures": { "entry": "background.html" }
}
```

```html
<script src="/my-plugin/__kitova/dynamic-features.js"></script>
<script>
  KitovaDynamicFeatures.register([
    { id: "work", name: "工作模式", description: "启动工作应用", featureId: "run-scene" },
  ]);
</script>
```

- `featureId` 指向本插件静态 features 中的 action / module，推荐使用 `headless` action；无头动作可通过 `context.entryId` 知道是哪一个动态条目触发的。
- `register` 会用本次列表整体替换；传空数组清空。
- 后台页由宿主在授权后自动启动（隐藏窗口），停用 / 撤权 / 卸载时清空。

### module 功能入口：KitovaFeature

一个插件可以声明多个 `module` 功能，并为每个功能提供独立的 `entry`。
宿主打开功能时使用该功能的 `entry`；如果插件窗口已经打开且入口相同，
宿主派发 `kitova:feature` 事件而不是重新加载页面。

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  KitovaFeature.onOpen(function (featureId) {
    // 在同一页面里切换到 featureId 对应的视图
  });
</script>
```

新窗口 / 不同入口导航时，功能 ID 会以 `?kt_feature=<id>` 传给页面；
桥脚本会把它和后续事件统一成 `KitovaFeature.onOpen(cb)`。
不需要桥时，也可以自行读取 `kt_feature` 并监听 `kitova:feature`。

### widget 能力桥：已随看板移除

早期版本里 widget 页面跑在看板的**沙箱 iframe** 中，宿主会在
`plugin://localhost/<插件ID>/__kitova/bridge.js` 注入 `window.KitovaWidget`
（`storageLoad` / `storageSave` / `clipboardRead` / `clipboardWrite` / `notify`），
让 iframe 里的页面在不直连 IPC 的前提下调用受限能力。

看板子系统已经整体移除（前端卡片宿主 + Rust 侧布局/渲染），这个桥也随之消失：
`__kitova/bridge.js` **不再被拦截**，引它会 404，`window.KitovaWidget` 不存在。
现在宿主提供 `/<插件ID>/__kitova/actions.js`（动作通道）、
`/<插件ID>/__kitova/chrome.js`（Host Chrome 与统一 `KitovaWindow` 通道）与
`/<插件ID>/__kitova/quick-input.js`（快捷面板输入通道，HTML 响应自动注入）。

需要常驻界面请写成 `module`：它跑在独立插件窗口里，身份由窗口 label 推导，
可以直调能力桥命令（`invoke`），不需要任何 iframe 通道。

---

## 6. 开发与调试

### 6.1 用开发目录（强烈建议）

默认宿主只扫描 `%APPDATA%\app.kitova.desktop\plugins\` —— 意味着你得把源码**复制出仓库**
才能调试。用环境变量把它指到你的仓库目录：

```powershell
# 单个目录
$env:KITOVA_PLUGIN_DIR = "D:\code\my-plugins"
pnpm run tauri dev

# 多个目录用 ; 分隔
$env:KITOVA_PLUGIN_DIR = "D:\code\my-plugins;D:\code\other"
```

行为：

- **和已安装目录一起扫描**，不是替换（你的插件还是要用户授权才能用）
- **同名插件开发目录优先** —— 可以用本地版本覆盖已安装版本
- 开发目录里的**目录名不必等于插件 ID**（仓库目录名通常是给人看的）
- 开发目录也在**文件监控**范围内：改完保存，宿主自动重扫 + 重注册热键 + 刷新界面
- 界面上这些插件会带 **「开发中」** 标签，「插件」页左侧也有对应的分类

### 6.2 调试手段

| 手段                  | 位置                                                              |
| --------------------- | ----------------------------------------------------------------- |
| 插件页右下角的「权限」 | 查看该插件的权限清单与**实际授权状态**（逐项 ✅ / ⬜）            |
| 插件页「加载失败」分类 | 清单解析失败的原因 + 目录路径，可一键复制                         |
| 宿主控制台            | `pnpm run tauri dev` 的终端，会打印扫描 / 跳过 / 热键注册的细节    |
| 开发者工具            | 开发构建的 WebView2 DevTools 快捷键；浏览器默认右键菜单已被接管   |

### 6.3 常见问题

**插件没出现**
看「插件」页左侧的**「加载失败」**分类 —— 清单语法错误、`id` 与目录名不一致等
都会在那里给出原因和路径。宿主终端也会打印一行。

**改了代码没生效**
宿主对插件目录有 700ms 抖动合并的监控，保存后稍等一下。
另外：改 **`plugin.json` 的 `permissions`** 会让授权失效，需要重新授权；
改**宿主 Rust 代码**必须重启 `tauri dev`（热重载只覆盖插件侧）。

**调用报「未声明 xxx 权限」**
在 `plugin.json` 的 `permissions` 里加上它。注意：加完要**重新授权**。

**`Alt+Space` 注册失败**
被别的程序占了（比如 uTools）。不影响其它热键，换个组合即可。

---

## 7. 安全模型（为什么有这些限制）

插件是**未签名的 HTML/JS**，市场源可以由用户填任意 URL 或本地路径，
所以宿主做了三层防护：

1. **ACL 剥掉 IPC**：插件窗口只有 `core:default`，剪贴板 / 通知等命令不在白名单，
   只能经能力桥调用，而桥会按权限强制校验
2. **CSP 断外联**：`connect-src 'self' ipc:` —— 插件无法 `fetch` 把数据发出去，
   想联网必须声明 `native` 起自己的进程
   - 唯一例外是 `flutter-packager` 的文档级 `frame-src`：允许嵌入自身 sidecar 启动的
     `127.0.0.1` / `localhost` DevTools 页面；`connect-src` 不会随之下放
3. **身份不可伪造**：插件身份从**窗口 label** 推导（`plugin-<id>`），不是前端传入的
4. **每插件独立 WebView2 数据目录**：`localStorage` / IndexedDB 不跨插件共享；静态资源协议还会校验当前窗口 label
5. **Feature 最小权限**：从工具箱启动某个功能时，能力桥会同时检查该 Feature 的 `permissions`

这五层是 Kitova 当前的主要安全机制（没有上架审核，也没有签名校验）。
`native` 权限会运行普通 Windows 子进程，等同于当前用户权限，必须视为高风险授权。

---

## 8. 参考

| 资源                                          | 内容                                     |
| --------------------------------------------- | ---------------------------------------- |
| `plugin-sdk/examples/hello-plugin/`           | 最小可运行示例（存储 / 剪贴板 / 通知）   |
| `plugin-sdk/examples/dev-plugin/`             | 开发目录示例：`action`（动作通道）+ `module`（独立窗口直调 `invoke`）两种形态 |
| `plugin-sdk/schema/plugin.schema.json`        | 清单 JSON Schema，编辑器补全用           |
| `plugin-sdk/market/packages/*-src/`           | 12 个插件源码目录（含原生 sidecar、Vue 插件；当前默认市场上架 JSON、图片、文件、API、本地搜索与 Flutter 工具） |
| `docs/ARCHITECTURE.md` §3                     | 三层功能模型与工具箱的职责划分           |
| `docs/ARCHITECTURE.md`                        | 宿主分层与安全边界                       |
