# 插件系统

> 负责插件的发现、授权、窗口、能力桥、原生 sidecar 和示例市场。跨模块分层见
> [`../ARCHITECTURE.md`](../ARCHITECTURE.md) §3–§5。

## 范围

- 插件是纯 HTML/JS 页面，由宿主通过 `plugin://` 加载；宿主注入 `window.__TAURI__`。
- 插件类型：`action`（只执行动作）、`module`（独立窗口）、`widget`（清单兼容，
  当前没有通用看板容器；只有自带窗口的系统工具可执行）。`action` 可声明
  `headless: true`，由宿主创建隐藏 WebView 执行并等待结果，不打开可见窗口。
- 插件目录：`%APPDATA%\app.kitova.desktop\plugins\<id>\`；系统插件在
  `%APPDATA%\app.kitova.desktop\system-plugins\system\`。
- 内置示例与市场包：`plugin-sdk/market/packages/`。

## 清单与窗口

`plugin.json` 的关键字段：

| 字段                            | 作用                                                                    |
| ------------------------------- | ----------------------------------------------------------------------- |
| `id` / `name` / `version`       | 身份与展示；id 会用于目录、窗口 label、存储隔离                         |
| `apiVersion` / `minHostVersion` | 插件 API 版本与最低宿主版本；不兼容时加载失败                           |
| `permissions`                   | 声明所需能力；安装后必须授权才能打开                                    |
| `features`                      | `action` / `widget` / `module` 功能声明                                 |
| `native`                        | 原生 sidecar 可执行文件路径与参数                                       |
| `window`                        | `module` 独立窗口的宽高、最小尺寸、`chrome`、`decorations`、`resizable` |

- 插件窗口 label 固定为 `plugin-{id}`；无头动作使用 `plugin-{id}@action-{request}`，两者都由 label 前缀推导插件身份。每个插件使用独立 WebView2 数据目录，避免 `localStorage` / IndexedDB 跨插件共享，并校验静态资源请求必须来自对应窗口。目录位于 `%LOCALAPPDATA%\app.kitova.desktop\plugin-webview-data\<插件ID>`；旧 Roaming 路径会在启动阶段递归合并迁移，失败时回退旧目录避免丢数据。
- 宿主用 `ResolvedPluginWindow` 解析并夹取窗口尺寸，并解析 `native` / `host` / `custom` 三种外壳。
- `host` 模式由 `PluginHostView.vue` 提供标题栏、页签、置顶/最小化/最大化/关闭和 Footer；
  插件 iframe 只渲染内容，通过 `window.KitovaChrome` 与宿主同步状态。
- 旧清单不写 `chrome` 时继续按 `decorations` 推断：`true → native`、`false → custom`。
- 窗口 ACL 只放行：`core:default`、白名单中的能力桥命令，以及
  `core:window:allow-start-dragging / minimize / toggle-maximize / close / destroy / is-maximized`。
- 关闭窗口即销毁 WebView；插件窗口使用独立数据目录，可以安全使用自己的 `localStorage`，敏感数据仍推荐走 `storage_*` 能力桥。

## 运行时状态与动态入口

- 宿主命令 `plugin_runtime_status` 返回每个插件的可见窗口、后台窗口（provider / 动态入口 / 无头动作）、sidecar PID、进程数、内存与 CPU 占用。
- 主程序左侧导航提供独立「资源监控」页（`src/RuntimeMonitorView.vue`）：汇总运行中 / 后台运行插件与内存 / CPU / 进程，支持「全部 / 运行中 / 后台运行 / 未运行」筛选，每 2 秒自动刷新（页面不可见或离开页面时暂停/停止）。
- 资源监控页的「关闭」调用宿主命令 `plugin_runtime_close`：关闭该插件的全部可见 / provider / 动态后台页 / 无头动作窗口并回收 sidecar，不改变授权与启用状态；provider 会在下一次快捷面板查询时按需重建。
- 插件声明 `dynamicFeatures.entry` 后，宿主自动启动隐藏后台页；页面通过 `KitovaDynamicFeatures.register` 注册的动态条目会进入 `toolbox_catalog`，与静态 feature 一样可搜索、可执行。

## 权限与 ACL

- 自定义命令全部经 `src-tauri/commands.txt` + `build.rs` 生成
  `allow-<command>` 权限；没有 default 权限集，默认拒绝。
- 插件窗口只拿到白名单中的能力桥命令：`storage_load` / `storage_save` /
  `clipboard_read` / `clipboard_write` / `quick_input_take` / `plugin_action_result` /
  `launcher_register_provider` / `launcher_unregister_provider` / `launcher_page_ready` /
  `launcher_query_response` / `launcher_query_error` / `notify` / `native_call`。
  `plugin_action_result` 只接受无头动作窗口的请求 ID，且必须与注册时的插件一致。
  provider 注册与响应并不授予读取面板或激活其他插件结果的能力。
- 能力桥在宿主侧按插件 label 推导身份，再按 manifest 权限强校验；通过某个
  Feature 启动时还会额外执行该 Feature 的 permissions 范围。未授权插件不能打开、
  唤起或注册热键。
- `grant_plugin` / `revoke_plugin` / `market_install` / `set_config` / `run_feature`
  等管理命令**不在插件窗口 ACL 内**。
- 授权记录持久化在 `plugin-auth.json`；清单变更后需要重新授权。

## 原生 sidecar

- 插件在 `plugin.json.native.command` 声明可执行文件；只有同时具备 `native` 权限才会启动。
- 协议：**JSON-RPC 2.0，按行分隔，stdin/stdout**。
- 生命周期：首次 `native_call` 按需启动，同一插件复用；窗口销毁 / 宿主退出时回收。
- 超时：普通方法 **5s**；`pick_images` / `save_image` 等原生文件对话框 **180s**。
- sidecar 示例：`plugin-sdk/market/packages/qrcode-src/native/qr-sidecar/`。

## 市场

- 当前仍为本地开发市场，完整行为与后续规划见
  [`plugin-market.md`](plugin-market.md)。
- 当前只维护本地开发市场；支持多个 HTTPS URL / 本地路径市场源，按配置顺序聚合与去重。
  相对 `download` 会分别按 URL 或本地目录解析。
- 安装流程：下载 → SHA-256 校验 → 防穿越解压 → 包内 `plugin.json` 一致性校验 →
  覆盖安装 → 刷新插件列表。
- 市场索引：`plugin-sdk/market/index.json`。
- 当前上架 `json-formatter@1.0.0`、`image-toolkit@1.0.0`、`file-toolkit@1.0.1`、`network-toolbox@1.4.0`、`api-workbench@1.0.0`、`local-search@0.5.0`、`flutter-packager@2.3.1`、`sys-ai-monitor@1.4.0` 与 `scene-switcher@1.0.0`；维护与后续规划见
  [`plugin-market.md`](plugin-market.md)。

## 代码位置

- 清单 / 授权：`src-tauri/src/core/plugin.rs`、`src-tauri/src/registry/auth.rs`
- 注册表：`src-tauri/src/registry/`
- 窗口：`src-tauri/src/plugin_window.rs`
- 窗口外壳：`src/PluginHostView.vue`、`src-tauri/src/plugin_window.rs`
- 功能权限作用域：`src-tauri/src/feature_scope.rs`
- 能力桥：`src-tauri/src/bridge.rs`
- 原生进程：`src-tauri/src/process/sidecar.rs`、`src-tauri/src/native.rs`
- 市场：`src-tauri/src/market.rs`
- 插件级状态：`src-tauri/src/store/plugin_state.rs`
- 插件窗口 ACL：`src-tauri/capabilities/plugin.json`
- SDK：`plugin-sdk/README.md`、`plugin-sdk/schema/plugin.schema.json`

## 已知边界

- 插件窗口是 `plugin://` 独立源，不继承宿主主窗口的手动主题、字号、密度；
  主题跟随系统/原生窗口（见各插件自己的入口）。
- 插件签名和来源信任链尚未实现；市场目前依赖 HTTPS + SHA-256。
- 插件窗口不直连剪贴板/通知/文件系统，必须走能力桥或 sidecar。
