# 工具箱与系统工具

> 负责输入面板、工具箱的功能模型、宿主内置功能的执行分派，以及系统插件的展示。

## 输入面板

开机自启（`--minimized`）先驻留托盘，首次唤起主面板才创建主 WebView；普通启动直接显示工作台。关闭主窗口会立即释放 WebView；只有快速启动面板隐藏复用。

- 快捷面板窗口 `#/quick` 不随宿主启动创建；首次全局热键唤起时按需创建，之后隐藏复用并始终居中。
- 与主窗口 `Ctrl+K` 是两个独立入口：全局输入面板搜索 Windows 已注册应用和
  Kitova 工具；`Ctrl+K` 只搜索 Kitova 工具，不读取应用索引。
- 全局输入面板的空查询和搜索结果都采用紧凑图标卡片，最多展示两行；应用网格优先固定 / 最近项，
  支持中文、英文、拼音全拼 / 首字母。快捷方式图标由 Windows Shell 提取并缓存，
  提取失败时回退到内置图形。
- 搜索框右侧的主页按钮始终可用：点击后显示并聚焦主窗口，同时通过
  `main-page-requested` 让主窗口切回工作台首页；即使主窗口原本停在插件市场或设置页，
  也会回到项目主页面。
- `↑` / `↓` 选择，`Enter` 启动，`Ctrl+P` 固定应用，`Ctrl+R` 重新扫描，`Esc` 或失焦收起。
- 在输入面板按 `Ctrl+V` 会捕获文本、JSON、文件和图片；面板按功能的
  `quickInput` 声明过滤为可用工具，并把内容绑定到最终启动的插件功能。
- JSON 自动包含 `text` 与 `json`，图片自动包含 `files` 与 `images`；插件通过
  `window.KitovaQuickInput.onAvailable` 收到通知后调用
  `quick_input_take` 一次性取走内容。
- 应用索引合并两类 Windows Shell 来源：开始菜单 `.lnk` 与 `AppsFolder`。前者保留
  安装器写入的启动参数，后者覆盖 MSIX/UWP 与部分无快捷方式注册项；同名时优先使用
  开始菜单快捷方式，MSIX/UWP 通过 `shell:AppsFolder\<AppUserModelID>` 启动。
- 应用索引有效期为十分钟。快捷面板用版本号查询变化，命中时复用当前列表；图标按内容寻址，在显示对应卡片时读取。固定、最近使用和手动应用的变动会更新列表。
- 手动添加与移除集中在主界面「设置 → 启动器应用」，可选择或填写 `.exe` / `.lnk`
  的完整路径，也可将一个或多个文件直接拖入管理区域；手动项会随索引刷新保留，
  快捷面板只负责搜索和启动，不显示管理入口。
- 未授权、已停用或不可执行项仍显示并说明原因；不会再先停在插件层级。
- 热键可在设置页修改；被占用时降级，不影响其它热键。
- 全局启动器：`src/components/launcher/LauncherPanel.vue`、
  `src/components/launcher/LauncherAddAppDialog.vue`、`src/composables/useLauncher.ts`、
  `src/lib/launcher.ts`，由 `QuickLauncher.vue` 承载。
- 内部命令面板：`src/CommandPalette.vue` 只使用 `toolbox_catalog` 与 `run_feature`。
- 后端索引与启动：`src-tauri/src/launcher.rs`。

## 功能模型

- 插件清单的 `features` 是功能的来源；`action` / `widget` / `module` 三种类型。
- 功能可用 `quickInput` 声明 `text` / `json` / `files` / `images`，非空时必须同时
  声明 `quick-input:read`；只有兼容的插件功能才会出现在快捷面板粘贴模式。
- 系统插件在 `src-tauri/system-plugin/plugin.json` 声明 **8 个宿主功能**，随应用分发、
  免授权、不可卸载，执行由宿主负责（`host: true`）。
- 工具箱调用 `run_feature`：
  - `action` 直接执行宿主分支；
  - `module` / 带独立窗口的功能打开插件窗口；
  - `widget` 需要宿主提供承载容器；宿主已实现的组件（当前仅 `clipboard-history`）例外，
    卡片上给「打开」按钮，直接打开它自己的窗口。
- `toolbox_catalog` 每项带 `runnable`：`action` / `module` 恒为 true，`widget` 仅宿主已实现时为 true
  （与 `run_feature` 共用 `host_tools::HOST_TOOLS` 这份注册表）；工具箱卡片、输入面板与命令面板都按它决定是否
  显示 / 允许执行，避免给出点了只会报「没有看板」的死按钮。
- 功能启用状态和快捷键由 `toolbox/prefs.rs` 持久化；执行分派在 `toolbox/run.rs`。
- 通过功能启动插件时，能力桥会同时校验该 Feature 的 `permissions`；从插件页直接打开完整插件则使用插件级权限。

## 插件结果不是工具箱功能

全局快捷面板会把非空输入实时查询给运行中的插件 provider，并按来源展示结果；它们没有 `featureId`，不能放进工具箱或当作固定应用。主窗口 `Ctrl+K` 仍用于查找 Kitova 工具。插件如何注册 provider 见[实时结果接入指南](../PLUGIN_LAUNCHER_RESULTS.md)。

## 宿主功能（8 个）

| key                 | 类型   | 说明                              |
| ------------------- | ------ | --------------------------------- |
| `pin-window`        | action | 置顶最近用过的外部窗口 / 取消置顶 |
| `hide-window`       | action | 隐藏最近用过的外部窗口            |
| `restore-window`    | action | 唤回最近隐藏的窗口                |
| `clipboard-history` | widget | 剪贴板历史，自带独立窗口          |
| `script-runner`     | module | Python / Node / PowerShell 脚本   |
| `quick-note`        | module | 全局热键速记，文字 / 贴图 / 语音  |
| `timer`             | module | 番茄钟 / 倒计时 / 秒表 + 通知     |
| `sysinfo`           | module | CPU / GPU / 网络 / 显示实时概况   |

### 当前实现状态

- `clipboard-history` 已可直接执行，详情见 [clipboard-history.md](clipboard-history.md)。
- `quick-note` 已可直接执行，打开置顶便签窗口；默认 `Ctrl+Alt+N` 切换，详情见
  [quick-note.md](quick-note.md)。
- `timer` 已可直接执行，打开独立计时器窗口；默认 `Ctrl+Alt+T`，详情见
  [timer.md](timer.md)。
- `script-runner` 已可直接执行，打开代码编辑器与输出窗口；默认 `Ctrl+Alt+R`，详情见
  [script-runner.md](script-runner.md)。
- `sysinfo` 已可直接执行，打开宿主提供的独立窗口，详情见 [system-info.md](system-info.md)。
- `pin-window` / `hide-window` / `restore-window` 由宿主动作分支执行。
- 8 个系统功能均已有可以直接执行的宿主路径；`widget` 目前只剩自带窗口的剪贴板历史。
- `toolbox/host_tools.rs::HOST_TOOLS` 与系统插件清单由单元测试对齐；
  该注册表同时决定工具是否已实现、可执行以及默认排序。

## 代码位置

- 系统插件声明：`src-tauri/system-plugin/plugin.json`、`index.html`
- 功能清单与分派：`src-tauri/src/toolbox/builtin.rs`、`host_tools.rs`、`run.rs`
- 功能开关 / 热键：`src-tauri/src/toolbox/prefs.rs`、`hidden.rs`
- 系统插件加载：`src-tauri/src/system_plugin.rs`
- 前端：`src/ToolboxView.vue`、`src/components/launcher/`、`src/QuickLauncher.vue`、
  `src/CommandPalette.vue`
- 启动器索引 / 应用启动：`src-tauri/src/launcher.rs`

## 已知限制

- 没有看板容器，普通插件声明的 widget 不能常驻展示；系统工具已全部改为可直接执行的
  action / module（`clipboard-history` 例外，自带窗口）。
- 系统工具是宿主内置能力，不走插件市场，也不能像普通插件一样卸载。
- 自定义功能应优先做成插件；只有需要宿主内部状态/窗口动作的才进系统插件。
