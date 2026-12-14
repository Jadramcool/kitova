# Kitova 插件开发手册

> 面向本仓库工作树的宿主，清单 Plugin API 为 `v1`。清单版本相同不代表旧宿主具备所有新增能力。
> 字段级补充说明见 [plugin-sdk/README.md](../plugin-sdk/README.md)，
> 清单 Schema 见 [plugin-sdk/schema/plugin.schema.json](../plugin-sdk/schema/plugin.schema.json)。

本文面向普通第三方插件。系统插件由宿主随应用分发，普通插件不要声明
`system` 或 `host`；这两个字段是宿主保留能力。

**开发路径**：从第 3 节的最小插件开始，在第 4 节声明插件与功能所需权限，用第 8 节的开发目录验证，再按第 9 节生成可安装的 ZIP。验证时分别从「插件」页与「工具库」启动一次：两者的权限范围不一定相同。

| 要交付的交互                         | 应使用的入口                                                                                   |
| ------------------------------------ | ---------------------------------------------------------------------------------------------- |
| 常驻可发现的工具入口                 | `features`：见第 6 节                                                                          |
| 用户粘贴后，把一次性内容交给一个功能 | `quick-input:read` + `features[].quickInput`；[SDK §3.8](../plugin-sdk/README.md)              |
| 宿主后台为快捷面板提供实时查询结果   | `launcher:provide` + `launcherProvider.entry`；[实时结果 provider](PLUGIN_LAUNCHER_RESULTS.md) |

后两条方向不同：`quick-input:read` 是把用户一次粘贴交给目标功能；`launcher:provide` 是快捷面板输入时向**后台 provider 页面**查询结果，用户不需要先打开完整插件窗口。两者互不授予；全局快捷面板也不是主窗口的 `Ctrl+K` 工具命令面板。

## 1. 插件是什么

Kitova 插件是一个独立目录，通常由以下部分组成：

```text
my-plugin/
├─ plugin.json          必需：身份、权限、功能和窗口配置
├─ index.html           默认入口页面
├─ assets/              CSS / JS / 图片等静态资源
└─ native/              可选：插件自己的 sidecar 可执行文件
```

安装后的目录必须满足：

```text
%APPDATA%\app.kitova.desktop\plugins\<plugin-id>\
```

目录名必须等于 `plugin.json` 的 `id`。开发目录可以例外，见第 8 节。

插件页面运行在独立 WebView 窗口里：

- 宿主通过 `plugin://` 提供插件静态资源；
- 每个插件有独立 WebView2 数据目录（`%LOCALAPPDATA%\app.kitova.desktop\plugin-webview-data\<插件ID>`）；
- 宿主注入 `window.__TAURI__`；
- 插件只能调用能力桥开放的命令；
- 插件窗口关闭后 WebView 销毁，sidecar 也会被回收。

## 2. 先选择插件形态

| 你的需求                                               | 推荐形态                                    |
| ------------------------------------------------------ | ------------------------------------------- |
| 只需要在后台做一件事，结果通过通知或用户下一次操作体现 | `action`                                    |
| 需要完整界面、表单、预览、编辑或历史                   | `module`                                    |
| 需要常驻卡片                                           | 当前版本不可用；看板已移除，请改为 `module` |
| 需要访问文件系统、任意网络、原生 API 或高性能计算      | `module` + `native` sidecar                 |

一个插件可以声明多个功能：

- `action`：由宿主打开或聚焦插件窗口，再通知页面执行具体动作；
- `module`：按功能自己的 `entry` 打开完整页面；
- `widget`：清单仍接受，但当前没有承载容器。

普通插件即使不声明 `features`，宿主也会补一个以插件显示名命名的目录项。
声明 `features` 是为了把更细粒度的能力暴露到工具箱和命令面板。

## 3. 最小可运行插件

`plugin.json`：

```json
{
  "$schema": "../plugin-sdk/schema/plugin.schema.json",
  "id": "hello",
  "name": "Hello 插件",
  "version": "0.1.0",
  "apiVersion": 1,
  "description": "演示 Kitova 插件 API",
  "entry": "index.html",
  "permissions": ["storage"]
}
```

`index.html`：

```html
<!doctype html>
<html lang="zh-CN">
  <head>
    <meta charset="UTF-8" />
    <title>Hello 插件</title>
  </head>
  <body>
    <h1>Hello Kitova</h1>
    <button id="save">保存一次</button>
    <pre id="output"></pre>

    <script>
      const { invoke } = window.__TAURI__.core;

      document.getElementById("save").onclick = async () => {
        const data = await invoke("storage_load");
        const next = { count: (data.count || 0) + 1 };
        await invoke("storage_save", { data: next });
        document.getElementById("output").textContent = JSON.stringify(next, null, 2);
      };
    </script>
  </body>
</html>
```

最小示例参考：

- `plugin-sdk/examples/hello-plugin/`：存储、剪贴板、通知；
- `plugin-sdk/examples/dev-plugin/`：action、module、开发目录和 Feature 事件。

## 4. plugin.json 字段

### 4.1 身份字段

| 字段               | 必填 | 说明                                                                                                                |
| ------------------ | ---- | ------------------------------------------------------------------------------------------------------------------- |
| `id`               | 是   | `^[a-z0-9_-]{1,64}$`，同时用于目录名、窗口 label、存储和 sidecar 身份                                               |
| `name`             | 是   | 最大 32 字符                                                                                                        |
| `version`          | 是   | `x.y.z` 语义化版本                                                                                                  |
| `apiVersion`       | 否   | 当前为 `1`；缺省按 `1` 处理                                                                                         |
| `minHostVersion`   | 否   | 最低宿主版本，低于该版本时插件加载失败                                                                              |
| `description`      | 否   | 最大 200 字符                                                                                                       |
| `entry`            | 否   | 默认 `index.html`，必须是插件目录内的相对路径                                                                       |
| `launcherProvider` | 否   | 后台快捷面板 provider 页面，`{ "entry": "provider.html" }`；需声明 `launcher:provide`，宿主可自动启动不可见 WebView |

### 4.2 权限字段

```json
{
  "permissions": ["storage", "clipboard:read", "notification", "quick-input:read"]
}
```

缺省等价于 `["storage"]`。用户授权是插件级全量授权，不支持部分权限授权。

旧名 `clipboard` 会自动展开为：

```json
["clipboard:read", "clipboard:write"]
```

新插件应使用细粒度权限名。

### 4.3 窗口字段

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

| 字段          | 默认             | 约束 / 说明                                    |
| ------------- | ---------------- | ---------------------------------------------- |
| `width`       | `520`            | `320–3840`                                     |
| `height`      | `460`            | `240–2160`                                     |
| `minWidth`    | `360`            | `200–3840`，不会大于 `width`                   |
| `minHeight`   | `320`            | `160–2160`，不会大于 `height`                  |
| `decorations` | `true`           | 兼容字段；显式声明 `chrome` 后以 `chrome` 为准 |
| `chrome`      | 按 `decorations` | `native` / `host` / `custom`                   |
| `resizable`   | `true`           | 是否允许缩放                                   |

三种窗口外壳：

| `chrome` | 行为                                                                    |
| -------- | ----------------------------------------------------------------------- |
| `native` | 使用 Windows 原生标题栏；插件页面只渲染内容                             |
| `host`   | 使用 Kitova 宿主标题栏、页签、窗口控制和 Footer；插件 iframe 只渲染内容 |
| `custom` | 无系统标题栏，插件自己绘制标题栏和全部窗控                              |

缺省兼容规则：

- 未声明 `chrome` 且 `decorations: true` → `native`；
- 未声明 `chrome` 且 `decorations: false` → `custom`；
- 显式声明 `chrome` 后，`native` 自动保留系统标题栏，`host` / `custom` 自动无边框。

新插件优先使用 `native`；需要页签、品牌状态和统一 Footer 的完整工具使用 `host`。
只有必须完全控制窗口外壳的插件才使用 `custom`。

`custom` 模式页面必须实现：

- 36px 自绘标题栏；
- 可拖动区域；
- 置顶 / 取消置顶；
- 最小化、最大化 / 还原、关闭；
- 真实同步最大化状态；
- 键盘焦点和可访问名称。

窗口内建议只有一个视觉主操作。完整 UI 规范见
[docs/UI.md](UI.md) 和 [.agents/skills/kitova-module-ui/SKILL.md](../.agents/skills/kitova-module-ui/SKILL.md)。

### 4.4 Host Chrome：只写内容，不写窗口外壳

`chrome: "host"` 时，宿主负责：

- 插件名称、版本和状态徽标；
- 2–5 个一级页签；
- 置顶、最小化、最大化 / 还原、关闭；
- 底部状态与快捷键提示；
- iframe 尺寸、主题令牌和窗口生命周期。

插件只需要在内容页启动时提交状态，不要重复绘制标题栏或 Footer：

```js
window.KitovaChrome?.setState({
  title: "JSON 工具",
  badge: "仅本地处理",
  tabs: [
    { id: "edit", label: "编辑" },
    { id: "diff", label: "比对" },
  ],
  activeTab: "edit",
  footerItems: [
    { keys: ["Ctrl", "Enter"], label: "格式化" },
    { keys: ["Ctrl", "1/2"], label: "切换" },
  ],
  footerStatus: "已就绪",
  footerTone: "ok", // ok / err / muted
});

window.KitovaChrome?.onTab((tabId) => {
  // 切换插件内部视图；完成后再 setState 更新 activeTab
});
```

需要保存草稿时使用：

```js
window.KitovaChrome?.requestClose();
```

需要阻止窗口关闭（例如后台操作尚未完成）时注册关闭前检查：

```js
const dispose = window.KitovaChrome?.onBeforeClose(() => {
  if (busy) return false;
  return true;
});
```

Host Chrome 的关闭按钮和系统关闭请求会统一经过该握手，插件允许后宿主才销毁窗口。Host iframe 内不要直接用 `getCurrentWindow().onCloseRequested()` 控制窗口生命周期。

### 4.4.1 统一窗口控制：`KitovaWindow`

宿主会向所有插件 HTML 自动注入 `window.KitovaWindow`，用于统一 Host iframe 和 Custom 顶层窗口的窗口操作：

```js
await window.KitovaWindow?.close();
await window.KitovaWindow?.minimize();
await window.KitovaWindow?.toggleMaximize();
await window.KitovaWindow?.setAlwaysOnTop(true);

const maximized = await window.KitovaWindow?.isMaximized();
const pinned = await window.KitovaWindow?.isAlwaysOnTop();
```

- Host 模式：窗口操作转发给宿主 Shell，关闭仍经过 `before-close` 握手。
- Custom 模式：直接调用当前 Tauri Window API，`close()` 最终执行 `destroy()`。
- Native 模式：由系统标题栏完成，插件通常不需要调用。

`close()`、`requestClose()`、`destroy()` 是统一关闭入口的等价别名。新插件不应使用浏览器 `window.close()`，Custom Chrome 也不必直接依赖 `getCurrentWindow()`。

`KitovaChrome` 由宿主自动注入到每个插件的 HTML 页面，不要复制脚本到插件目录。
如果插件的 action / feature 事件仍使用 `KitovaAction` / `KitovaFeature`，
桥脚本路径必须带插件 ID，例如：

```html
<script src="/my-plugin/__kitova/actions.js"></script>
```

Host 内容页推荐结构：

```text
插件 iframe 根节点 100%
├─ 业务工具栏（可选）
├─ 主内容 flex:1; min-height:0; 自行滚动
└─ 页面内提示条（可选；全局快捷键不要重复画）
```

### 4.5 统一右键菜单：`KitovaContextMenu`

插件页面的浏览器默认右键菜单由宿主接管。宿主自动注入
`window.KitovaContextMenu`，不需要额外权限，也不需要自己维护菜单样式。

```js
const dispose = window.KitovaContextMenu?.use((context) => {
  const row = context.target?.closest?.("[data-row-id]");
  if (!row) return null;

  return [
    {
      label: "复制 ID",
      action: () => copyText(row.dataset.rowId),
    },
    { separator: true },
    {
      label: "删除",
      danger: true,
      disabled: row.dataset.readonly === "true",
      action: () => removeRow(row.dataset.rowId),
    },
  ];
});

window.addEventListener("unload", () => dispose?.(), { once: true });
```

provider 会收到 `{ x, y, target, editable, selectionText, range, inputStart, inputEnd }`。
菜单项支持 `label`、`icon`、`shortcut`、`disabled`、`danger`、`checked`、`action`，
分隔线写成 `{ separator: true }` 或 `"-"`。

程序化显示：

```js
window.KitovaContextMenu?.show(
  [
    { label: "复制结果", action: copyResult },
    { label: "导出", disabled: !hasResult, action: exportResult },
  ],
  { x: 240, y: 180 },
);
```

`use()` 返回注销函数。provider 返回 `null` / `undefined` 会继续尝试更早注册的 provider；
没有 provider 命中时，宿主提供本地剪切、复制、粘贴、全选和安全重载入口。

## 5. 权限与能力桥

### 5.1 插件能调用什么

插件窗口可调用的自定义 IPC 如下；宿主维护者以 [`capabilities/plugin.json`](../src-tauri/capabilities/plugin.json) 为准。

| 命令                         | 所需权限           | 说明                                     |
| ---------------------------- | ------------------ | ---------------------------------------- |
| `storage_load`               | `storage`          | 读取当前插件的 JSON 存储                 |
| `storage_save`               | `storage`          | 覆盖保存当前插件的 JSON 存储             |
| `clipboard_read`             | `clipboard:read`   | 读取剪贴板文本                           |
| `clipboard_write`            | `clipboard:write`  | 写入剪贴板文本                           |
| `quick_input_take`           | `quick-input:read` | 一次性取走快捷面板交给当前功能的粘贴内容 |
| `launcher_register_provider` | `launcher:provide` | 注册当前页面为快捷面板实时结果 provider  |
| `notify`                     | `notification`     | 发送系统通知                             |
| `native_call`                | `native`           | 调用插件自己的 sidecar                   |

插件窗口不能直接调用：

- `grant_plugin`
- `set_plugin_enabled`
- `revoke_plugin`
- `remove_plugin`
- `market_install`
- `set_config`
- `run_feature`

这些管理命令在编译期 ACL 就被挡住。

另外，`hotkey` 权限对应的是插件清单一侧的 `hotkey` 字段，用于让宿主注册“打开这个插件”的全局热键；它不是能力桥命令。功能快捷键由用户在工具箱里单独设置。

### 5.2 两层校验

能力桥执行时依次检查：

1. 当前窗口是否是 `plugin-{id}`；
2. 插件是否存在且已授权；
3. 插件级 `permissions` 是否包含所需权限；
4. 如果窗口由某个 Feature 启动，该 Feature 的 `permissions` 是否也包含所需权限。

因此功能页如果会调用 `storage_load`，应把权限名（此例为 `storage`，不是命令名）同时写在：

```text
plugin.permissions
feature.permissions
```

从插件页直接打开完整插件时没有 Feature 范围，只按插件级权限运行。

`quick_input_take` 还会校验当前 Feature 的 `quickInput` 类型，并确认令牌由
“快捷面板 → 当前插件 → 当前功能”绑定；不能读取其他窗口或其他功能的输入。

### 5.3 存储

```js
const data = await invoke("storage_load");
await invoke("storage_save", { data });
```

存储规则：

- 数据按插件隔离；
- 路径为 `plugin-storage/<plugin-id>/store.json`；
- Windows 上由宿主使用当前用户 DPAPI 加密，旧版明文文件读取后自动迁移；
- 单插件上限约 1 MiB；
- `storage_save` 是整体覆盖写；
- 建议页面内做防抖，不要每次按键都写盘；
- 重要数据应保留可恢复的默认值，读取失败时不要让窗口空白。

### 5.4 剪贴板与通知

```js
await invoke("clipboard_write", { text: "要复制的内容" });
const text = await invoke("clipboard_read");

await invoke("notify", {
  title: "任务完成",
  body: "处理结果已写入",
});
```

剪贴板能力只处理文本。插件不能直接调用官方剪贴板或通知 API。

### 5.5 权限变更

修改 `permissions` 后，旧授权记录不再覆盖新权限：

- 插件退回待授权；
- 已打开的窗口会关闭；
- 用户需要重新授权。

因此不要为了“以后可能用到”声明权限。只声明实际需要的能力。

### 5.6 安全边界

插件运行时需要理解以下边界：

- 插件窗口只开放明确列入 ACL 的能力桥命令，不能枚举或激活其他插件发布的结果；
- 插件身份由窗口 label 推导，不能由前端传入；
- 每个插件使用独立 WebView2 数据目录，`localStorage` / IndexedDB 不跨插件共享；
- `plugin://` 静态资源请求会校验路径中的插件 ID 和当前窗口 label；
- 插件页面的 CSP 不允许随意外联；需要网络时应通过受控 sidecar；
- 插件没有签名和上架审核，市场只提供 HTTPS 与 SHA-256 完整性校验；
- `native` sidecar 以当前 Windows 用户权限运行，属于高风险能力。

不要把 API 密钥、密码或用户隐私长期放在普通 `localStorage` 中。需要持久化的插件数据优先使用 `storage_*`，需要原生安全存储时应通过自己的 sidecar 设计明确方案。

## 6. Feature 开发

### 6.1 声明功能

```json
{
  "features": [
    {
      "id": "clear",
      "kind": "action",
      "name": "清空数据",
      "icon": "\ue74d",
      "description": "一键清空当前插件数据",
      "permissions": ["storage"]
    },
    {
      "id": "editor",
      "kind": "module",
      "name": "文本编辑器",
      "icon": "\ue70b",
      "description": "完整编辑界面",
      "entry": "modules/editor.html",
      "permissions": ["storage", "clipboard:write"]
    }
  ]
}
```

字段规则：

| 字段          | 说明                                                                         |
| ------------- | ---------------------------------------------------------------------------- |
| `id`          | 插件内唯一，合法小写 ID                                                      |
| `kind`        | `action` / `widget` / `module`                                               |
| `name`        | 功能显示名                                                                   |
| `icon`        | 推荐使用 Fluent Icons / MDL2 共用码位，不要用 emoji                          |
| `description` | 功能说明                                                                     |
| `entry`       | `module` 必填；`headless` action 必填；普通 `action` 不应有                  |
| `headless`    | 仅普通插件 `action` 可用：在隐藏窗口执行 `entry`，不打开可见窗口             |
| `permissions` | 功能启动后的能力范围，必须是插件权限子集                                     |
| `quickInput`  | 可接收 `text` / `json` / `files` / `images`；非空时须声明 `quick-input:read` |
| `size`        | 已无效果，不要依赖                                                           |
| `host`        | 宿主保留，普通插件不要声明                                                   |

### 6.2 action 通道

宿主执行普通插件的 `action` 时，会：

1. 打开或聚焦插件窗口；
2. 将 action ID 写入 URL 或派发事件；
3. 由插件页面执行实际逻辑。

页面引入宿主提供的桥脚本：

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  window.KitovaAction.onRun(async (featureId) => {
    if (featureId === "clear") {
      await window.__TAURI__.core.invoke("storage_save", { data: {} });
    }
  });
</script>
```

桥会统一处理两种入口：

- 新窗口：`?kt_action=<id>`；
- 已打开窗口：`kitova:action` 事件，不重新加载页面。

如果 action 页面会调用能力桥，必须在对应 Feature 上声明权限。

### 6.2.1 无头动作（headless action）

如果动作不需要用户看到窗口，给 `action` 声明 `headless: true` 和专用 `entry`：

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

宿主会创建一个**隐藏 WebView** 加载 `actions/clean.html`，派发动作并等待结果；
执行期间不显示窗口、不抢焦点。动作结束后隐藏窗口自动销毁。

`actions/clean.html` 仍然引桥脚本，并返回 `{ ok, message }`：

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  window.KitovaAction.onRun(async (featureId, context) => {
    if (featureId !== "clean") return { ok: false, message: "未知动作" };
    await window.__TAURI__.core.invoke("storage_save", { data: {} });
    return { ok: true, message: "缓存已清理" };
  });
</script>
```

规则：

- `headless` 只能出现在普通插件的 `action` 上；`module` / `widget` / `host` 功能不能声明。
- 返回值可以是 `{ ok, message }`、字符串，或省略；抛错会被当成失败。
- 15 秒内没有回传结果视为超时，宿主会回收隐藏窗口并提示失败。
- 不想用 `onRun` 返回值时，可以在 `kitova:action` 事件里用
  `event.detail.requestId`，然后调用 `KitovaAction.respond(requestId, result)`。
- 隐藏窗口仍按该 Feature 的 `permissions` 执行能力校验；页面没有可见 UI，
  不要依赖 `document.visibilityState` 或用户交互。
- 关闭隐藏窗口时，只有在没有可见插件窗口的情况下才回收该插件的 sidecar。

### 6.2.2 动态入口（dynamicFeatures）

插件可以在运行时向工具箱 / 命令面板 / 快捷面板注册条目（例如场景切换的各个模式）：

```json
{
  "permissions": ["storage", "dynamic-features:register"],
  "dynamicFeatures": { "entry": "background.html" }
}
```

宿主在插件授权并启用后自动创建隐藏 WebView 加载 `background.html`。页面引入桥脚本并上报：

```html
<script src="/my-plugin/__kitova/dynamic-features.js"></script>
<script>
  window.KitovaDynamicFeatures.register([
    { id: "work", name: "工作模式", description: "启动工作应用", featureId: "run-scene" },
  ]);
</script>
```

规则：

- `id` 必须符合插件 ID 规则且在本插件内唯一，最多 64 条；`name` 非空。
- `featureId` 必须指向本插件静态 `features` 中的 `action` 或 `module`（不能是 `widget`），推荐指向 `headless` action。
- 执行动态条目时，宿主运行该静态 feature；无头动作会在 `KitovaAction.onRun` 的 `context.entryId` 里收到动态条目 ID。
- 后台页每次启动 / 重载都会重新注册；插件停用、撤权、卸载或后台窗口销毁时清空条目。
- 插件主界面保存配置后也可以调用 `KitovaDynamicFeatures.register(entries)` 整体替换（空数组清空）。

### 6.3 module 通道

每个 `module` 可以使用自己的 `entry`：

```json
{
  "id": "settings-view",
  "kind": "module",
  "name": "设置",
  "entry": "modules/settings.html"
}
```

窗口已打开时：

- 同一 `entry`：宿主派发 `kitova:feature`，页面内切换视图，不重载；
- 不同 `entry`：导航到新的插件页面。

页面可以注册：

```html
<script src="/my-plugin/__kitova/actions.js"></script>
<script>
  window.KitovaFeature.onOpen((featureId) => {
    // 根据 featureId 切换页面内部 tab
  });
</script>
```

新窗口或导航时，功能 ID 也会以 `?kt_feature=<id>` 传入。

### 6.4 用户控制

功能默认全部启用，但用户可以在插件页逐项移出工具箱。被移出的功能：

- 不出现在工具箱和命令面板；
- 不能执行；
- 对应的功能快捷键会被注销。

插件不能强制把功能留在工具箱。关键能力应提供稳定入口，不能假设用户一定保留某个 action。

## 7. 原生 sidecar

需要访问文件系统、网络、系统 API 或本地算法时，使用插件自己的 sidecar。

### 7.1 清单

```json
{
  "permissions": ["native", "storage"],
  "native": {
    "command": "native/my-sidecar.exe",
    "args": []
  }
}
```

`command` 必须是插件目录内的相对路径。绝对路径、`..` 和符号链接逃逸会被拒绝。

### 7.2 调用

```js
const result = await window.__TAURI__.core.invoke("native_call", {
  method: "ping",
  params: { text: "hello" },
});
```

### 7.3 JSON-RPC 协议

宿主和 sidecar 使用 JSON-RPC 2.0，每行一个 JSON 对象，stdin / stdout 通信。

请求：

```json
{ "jsonrpc": "2.0", "id": 1, "method": "ping", "params": { "text": "hello" } }
```

成功响应：

```json
{ "jsonrpc": "2.0", "id": 1, "result": { "ok": true } }
```

错误响应：

```json
{ "jsonrpc": "2.0", "id": 1, "error": { "code": -32601, "message": "unknown method" } }
```

需要注意：

- 只把协议响应写到 stdout；
- 日志写 stderr；
- stdout 必须是单行 JSON；
- 响应必须带回请求的 `id`；
- 普通方法默认 5 秒超时；
- `pick_images` / `save_image` 默认放宽到 180 秒；
- 首次 `native_call` 启动 sidecar；
- 插件窗口销毁或宿主退出时回收进程。

### 7.4 安全边界

`native` 是高信任权限。sidecar 是普通 Windows 进程，以当前用户权限运行，不受插件 WebView 的 CSP 或 IPC ACL 约束。

使用 `native` 前应明确：

- 为什么 Web 能力不够；
- sidecar 会访问哪些文件或网络；
- 是否会处理敏感数据；
- 失败和超时如何反馈；
- 是否限制了输入大小和路径。

## 8. 开发与调试

### 8.1 使用开发目录

指向**包含插件子目录的根目录**，不要误指向单个 `plugin.json` 或仅含 `.vue` / `.ts` 的源码目录。构建型插件须先生成包含入口 HTML 及其资源的可运行目录：

```powershell
$env:KITOVA_PLUGIN_DIR = "D:\code\my-plugins"
pnpm run tauri dev
```

多个目录使用分号：

```powershell
$env:KITOVA_PLUGIN_DIR = "D:\code\my-plugins;D:\code\other-plugins"
```

开发目录行为：

- 与已安装目录一起扫描；
- 同名插件优先使用开发目录；
- 目录名不必等于插件 ID；
- 文件变更会自动重扫；
- 已打开的有效插件窗口会重新加载；
- 权限变化后仍需重新授权。

### 8.2 调试路径

| 现象           | 检查位置                                          |
| -------------- | ------------------------------------------------- |
| 插件没出现     | 插件页“加载失败”分类、宿主终端                    |
| 页面白屏       | 使用开发构建的 WebView2 DevTools 查看 Console     |
| 能力调用失败   | 检查插件权限和 Feature 权限                       |
| 窗口打不开     | 检查清单入口、授权状态和宿主日志                  |
| sidecar 无响应 | 检查 stderr、stdout 是否为单行 JSON、方法名和超时 |
| 热重载未生效   | 等 700ms 抖动合并结束；Rust 改动需重启宿主        |

### 8.3 开发验收清单

- [ ] `plugin.json` 能通过 JSON Schema 校验；
- [ ] 安装目录名与 `id` 一致；
- [ ] 插件首次安装后能完成授权；
- [ ] 所有能力调用都有对应插件级权限；
- [ ] 从工具箱启动的 Feature 有完整 `features[].permissions`；
- [ ] 每个 module 的 `entry` 可独立打开；
- [ ] 窗口在默认尺寸和最小尺寸下不裁切；
- [ ] 浅色、深色主题均可读；
- [ ] 空态、加载、错误、禁用和成功状态都有明确反馈；
- [ ] 关闭窗口后重新打开状态正常；
- [ ] sidecar 超时、退出和非法输入不会让宿主卡死；
- [ ] `Ctrl+S`、`Esc`、`Enter` 等快捷键不会与宿主冲突；
- [ ] 隐私、清空和覆盖操作有确认或恢复路径；
- [ ] 发布包不含 `node_modules`、`target`、测试目录和临时文件。

## 9. 打包与市场发布

> 当前仍采用本地开发市场，不运行线上市场服务。完整设计与后续规划见
> [插件市场](modules/plugin-market.md)。

### 9.1 包结构

ZIP 根目录必须直接包含 `plugin.json`：

```text
my-plugin-0.1.0.zip
├─ plugin.json
├─ index.html
├─ assets/...
└─ native/...
```

不要把整个源码目录再套一层：

```text
my-plugin-0.1.0.zip
└─ my-plugin/
   └─ plugin.json      // 错误：安装器找不到根清单
```

### 9.2 市场索引

```json
{
  "apiVersion": 1,
  "plugins": [
    {
      "id": "my-plugin",
      "name": "我的插件",
      "version": "0.1.0",
      "description": "插件说明",
      "author": "Your Name",
      "download": "packages/my-plugin-0.1.0.zip",
      "sha256": "<zip 的 sha256>"
    }
  ]
}
```

`download` 可以是：

- 相对于市场索引的路径；
- 本地绝对路径；
- HTTPS URL。

发布前必须确认：

- ZIP 中的 `plugin.json.id` 与索引 `id` 一致；
- ZIP 文件名包含版本号；
- 索引版本与包内清单版本一致；
- SHA-256 与实际 ZIP 一致；
- `apiVersion` 不超过宿主支持版本；
- `minHostVersion` 不高于目标宿主版本。

### 9.3 版本策略

- 修改插件代码但不改变外部契约：升级 patch；
- 新增功能或权限：至少升级 minor，并提示用户重新授权；
- 破坏清单、命令或数据格式：升级 major；
- 已发布 ZIP 不得同版本重打；
- 版本变化后同步更新市场索引和 SHA-256。

## 10. 生命周期与数据

普通插件生命周期：

```text
安装
  → 授权
  → 打开 / 执行
  → 停用 / 启用
  → 撤销授权或更新
  → 卸载
```

行为约定：

- 安装后插件处于未授权状态；
- 撤销授权会关闭插件窗口并注销热键；
- 停用会关闭插件窗口、注销热键、阻止能力调用并从工具库隐藏其功能，
  但保留授权与功能开关，可直接重新启用；
- 更新覆盖安装前会关闭旧窗口，避免文件锁；
- 卸载会删除插件目录和授权记录；
- 卸载时可选择保留私有 KV 和该插件的工具箱配置；取消保留会清理这两类数据，不等于擦除 WebView2 profile 或插件 sidecar 自行写出的文件；
- 插件目录被删除时，已打开窗口会关闭；
- 新版本清单增加权限时，需要重新授权。

浏览器存储说明：

- 每个插件有独立 WebView2 数据目录；
- `localStorage` / IndexedDB 不跨插件共享；
- 敏感数据仍建议使用 `storage_*` 能力桥；
- 从旧版本升级后，旧共享数据目录下的数据不会自动迁移。

## 11. 常见错误

| 错误                             | 原因                                    | 处理                         |
| -------------------------------- | --------------------------------------- | ---------------------------- |
| `未找到插件`                     | 目录名与 `id` 不一致或清单解析失败      | 查看“加载失败”分类           |
| `未授权或权限已变更`             | 安装后未授权，或升级新增了权限          | 重新授权                     |
| `未声明 xxx 权限`                | 插件级 `permissions` 缺少能力           | 补声明并重新授权             |
| 功能启动后能力被拒               | Feature 的 `permissions` 不完整         | 补齐 Feature 权限            |
| `Command ... not allowed by ACL` | 调用了插件窗口未开放的管理命令          | 改用已开放的插件能力桥       |
| `/{id}/__kitova/actions.js` 404  | 路径缺少插件 ID 或把桥脚本复制进目录    | 使用带插件 ID 的宿主路径     |
| sidecar 启动失败                 | `native.command` 不存在、越界或不可执行 | 检查相对路径和构建产物       |
| sidecar 超时                     | 方法超过 5 秒，或没有输出单行 JSON      | 优化方法、检查 stdout 协议   |
| 市场安装后仍是旧页面             | 文件监控未及时刷新或包版本未升级        | 重新安装、重启宿主、核对版本 |
| 更新后数据丢失                   | 使用 `storage_save` 覆盖了旧数据        | 合并新旧数据并保留默认值     |

## 12. 参考

- [plugin-sdk/README.md](../plugin-sdk/README.md)：完整字段和 API 参考；
- [plugin-sdk/schema/plugin.schema.json](../plugin-sdk/schema/plugin.schema.json)：清单 Schema；
- [plugin-sdk/examples/hello-plugin/](../plugin-sdk/examples/hello-plugin/)：最小 Web 插件；
- [plugin-sdk/examples/dev-plugin/](../plugin-sdk/examples/dev-plugin/)：action、module 和 Feature 事件；
- [plugin-sdk/market/packages/qrcode-src/](../plugin-sdk/market/packages/qrcode-src/)：Vue + sidecar 完整示例；
- [docs/modules/plugin-system.md](modules/plugin-system.md)：宿主侧插件系统设计；
- [docs/ARCHITECTURE.md](ARCHITECTURE.md)：权限、窗口和依赖边界。
