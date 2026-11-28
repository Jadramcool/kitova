# Flutter 调试工作台

独立插件：`plugin-sdk/market/packages/flutter-packager-src/`

> 产品定位：完整 Flutter 运行与调试工作台，Android / iOS / Windows 打包是统一交付能力。
> 当前版本：`1.1.1`

## 定位

面向 Flutter 多平台工程的本地运行、调试、构建和测试工作台。支持单个应用和多应用仓库，使用项目实际 Flutter SDK，通过 Flutter Debug Adapter 管理真实调试会话。

## 窗口

- Host Chrome 外壳
- 默认 1360 × 860
- 最小 1080 × 720
- 左侧统一导航：项目树、子工程、当前项目会话、后台任务与工具入口
- 右侧紧凑上下文工具栏：项目标识、SDK、设备、状态与当前唯一主操作
- 内容区：项目配置、运行与调试、构建任务、测试、打包、Git、命令

## 信息架构

布局向 `Flutter Dev` 的工作台结构对齐：

```text
Host Chrome
└─ Flutter 工作台
   ├─ 统一侧栏
   │  ├─ 项目与子工程
   │  ├─ 当前项目会话
   │  ├─ 后台任务
   │  └─ 运行、测试、打包、Git、命令
   └─ 右侧当前上下文
      ├─ 工具栏：状态、SDK、设备、主操作
      └─ 内容：项目配置 / 会话 / 任务 / 工具
```

- 点击项目显示启动配置，不将六个工具做成同等权重的一级页签。
- 点击会话直接进入日志和调试器，不在会话内重复设备与会话列表。
- 构建任务在侧栏持续保留；切换项目或页面不会丢失后台任务入口。
- 后台会话事件不改变用户当前选择。
- 项目头、工具页签和内容页头不再形成三层导航。

## 项目与 SDK

在「打包」或「项目配置」的 **Flutter SDK** 下拉框选择版本。列表会识别本机 FVM 缓存中的可用 SDK，也可以用「添加 SDK」选择已初始化的 Flutter SDK 根目录。各项目分别保存选择，后续构建、测试和新会话使用该版本。切回「自动解析」即可跟随项目 FVM、`FLUTTER_ROOT` 或 `PATH`。指定的 SDK 缺失时会提示修正路径。

- 可多次导入项目根目录。
- 根目录本身是 Flutter 应用时直接进入工作台。
- 多应用仓库显示为工作区，并发现其下应用和库。
- SDK 按项目配置、FVM、`FLUTTER_ROOT`、PATH 顺序解析。
- 运行和构建显示实际 SDK 路径、来源与版本。

## 运行与调试

- 使用项目 SDK 发现 Flutter 设备。
- 运行设备下拉项直接显示设备名称、ID 与平台，避免选择器下方重复占行。
- 支持 Debug、Profile、Release、自定义入口和 Flutter 参数。
- 启动配置变化时实时更新 Windows PowerShell 等效命令，支持复制；真实执行仍由 Flutter DAP 管理。
- 启动配置卡片纵向撑满主工作区；参数编辑区吸收额外空间，启动命令保持紧凑高度并内部滚动。
- 启动方式、运行模式与普通字段使用同一标签和控件布局，左右两列保持顶线对齐。
- Flutter 工具参数和应用参数使用加高编辑区，适合查看和编辑多行参数。
- 命令预览包含工作目录、环境变量、SDK / customTool、停止启动与程序参数分隔。
- 预览和复制内容只包含可执行命令，不加入注释、SDK 说明或 DAP 兼容提示。
- Attach 使用 Flutter 支持的 `--debug-url`。
- 可导入当前项目或上层工作区的 `.vscode/launch.json`，支持 JSONC 注释和尾逗号。
- `launch.json` 从“启动配置”标题栏进入右侧抽屉，默认页不再常驻一个底部配置面板。
- 抽屉保留配置选择、应用预览、字段诊断、导入与打开文件；应用后自动返回启动工作区。
- 导入后保留全部配置，支持 launch / attach、`program`、`cwd`、`args`、`toolArgs`、
  `env`、`envFile`、`vmServiceUri`、`flutterMode`、`deviceId`、`noDebug`、
  `stopOnEntry`、`runViaFlutter` 和 SDK 路径。
- 支持 `${workspaceFolder}`、`${workspaceFolderBasename}` 与 `${pathSeparator}`；
  其他 VS Code 变量原样保留并显示兼容提示。
- 未支持字段继续保存在原始配置中，并在配置面板逐项说明不会应用的原因。
- compound 与 inputs 会被完整读取并展示数量。
- 通过 `flutter debug-adapter` 管理 launch 会话。
- 支持热重载、热重启、暂停、继续和单步调试。
- 支持调用栈、作用域、变量、表达式求值。
- 支持当前帧附近只读源码和行断点。
- 断点按项目保存，并在后续 Debug 会话重新应用。
- 支持多个应用会话和会话切换。

## 自动热重载

- Debug 会话可选择自动热重载。
- 监听项目 Dart 文件和本地路径依赖。
- 合并连续保存事件。
- 编译失败保留会话并记录错误。

## 日志与 DevTools

- stdout、stderr 和 DAP output 统一进入会话日志。
- 后端日志同时限制行数和字节数。
- 日志按游标增量读取，前端支持搜索和清空。
- 使用当前 SDK 运行 `dart devtools --machine`，解析实际服务端口后连接当前 VM Service。
- DevTools 在会话详情中内嵌显示，支持重新加载和外部浏览器降级。
- DevTools 进程由 sidecar 持有，会话停止、窗口销毁和宿主退出时统一回收。
- 插件 CSP 仅对 `flutter-packager` 放行 `127.0.0.1` / `localhost` iframe。
- 网络面板通过 VM Service HTTP profiling 采集 `dart:io` HttpClient 请求，无需业务接入拦截器。
- 支持增量刷新、URL / 方法 / 状态筛选、请求与响应 Headers、Query / 表单参数、
  JSON 树格式化、节点右键复制子树 / 值 / 路径、原始正文、耗时和状态码。
- 请求详情支持复制 URL 与 cURL；正文在 sidecar 侧限制为 256 KiB，避免大响应拖垮面板。
- 仅 Debug 会话可用；Flutter Web、Profile / Release、原生网络栈和未使用 `dart:io` 的请求不在采集范围。

## 构建任务

- 结构化构建目标与参数数组。
- 每个任务记录项目、target、SDK、版本、状态、日志、耗时、退出码和产物。
- 同项目构建互斥，不同项目可以并行。
- 切换页面或项目不会停止任务。
- Windows Job Object 管理完整进程树。
- 任务支持停止、移除和打开产物。
- 覆盖 Android、Web、Windows、Linux、macOS 和 iOS 的常见产物路径。

## 测试

- 发现 `test/**/*_test.dart`。
- 支持全部测试和单文件测试。
- 使用项目 SDK 执行 `flutter test --machine`。
- 统计通过、失败和跳过事件。
- 当前尚未提供测试名称树和测试调试。

## 打包

- 左侧工具区使用纵向单列，统一入口为“打包”。
- Android 支持 APK 与 App Bundle。
- iOS 支持 App 与 IPA；实际构建要求 macOS、Xcode 与 CocoaPods。
- Windows 支持 Release 产物，并可在构建成功后自动生成 NSIS 安装包。
- Windows 优先复用项目 `installer/windows/build_nsis.ps1`；插件自动查找 PATH、系统 NSIS 与 Tauri 下载的 NSIS，并通过 `MAKENSIS` 传给项目脚本。无项目脚本时使用内置 NSIS 模板。
- 内置 NSIS 模板包含安装目录、卸载信息、开始菜单、桌面快捷方式和卸载程序。
- 构建参数、平台、产物目标、版本与输出目录按工程保存。
- 打包版本严格只读自工程根目录的 `pubspec.yaml`，界面不提供覆盖入口；构建启动前会重新扫描。
- Android/iOS 自动传递 `--build-name` / `--build-number`，并移除自定义参数中的版本覆盖。
- 每个环境独立保存 `flavor`、入口文件、API Base URL 和额外 Dart Define。
- 默认自动传入 `--dart-define=ENV=<环境>`；可选传入 `--flavor`、
  `--target` 与 `API_BASE_URL`。
- 产物统一命名为 `应用显示名-环境-buildName.buildNumber.ext`，例如
  `魔方管家-preview-0.9.9.26111010.apk`。
- 工程概览统计 APK、AAB、IPA 与 NSIS EXE；构建成功后自动刷新，避免把 Windows 安装包误当成全部产物。
- 打包页直接列出所有已完成产物，支持复制路径、刷新扫描与资源管理器定位。
- Windows 勾选 NSIS 时强制 Release，避免 Debug/Profile 构建后续接旧 Release。
- 安装包输出目录可配置为 `installer/` 下的相对路径，默认 `installer/out`。
- Flutter 构建和 NSIS 都提供独立日志、停止、耗时、退出码与持久错误状态。
- NSIS 成功必须同时满足脚本退出成功且本次产生新 EXE，不使用旧安装包兜底。
- 产物列表支持单文件归档、全部一键归档与永久删除；归档移动到工程根目录的 `artifacts-archive/`，不受 `flutter clean` 影响。
- 未安装 `makensis.exe` 时会在打包任务中给出明确错误，不会回退到 Inno Setup。

## 权限与安全

- `native`：Flutter SDK、DAP、任务、Git、文件扫描和安装器。
- `storage`：项目、SDK、会话、断点、命令和安装参数。
- `clipboard:write`：复制日志和路径。
- 自定义 PowerShell 命令是高信任能力。
- 启动命令预览可能包含 `launch.json` 中的本地环境变量值，分享前需要脱敏。
- 不自动提交、推送或安装生成产物。

## 验证

```powershell
pnpm run check:flutter-plugin
```

当前覆盖：

- Vue 类型检查。
- 前端项目导航和状态单测。
- Rust DAP、日志、SDK、任务和源码单测。
- Flutter Debug Adapter 实机启动、热重载、停止和构建任务手工验证。
- DevTools machine 输出解析、VM Service URI 转换、内嵌服务启动和外部降级手工验证。
- HTTP profile 服务扩展、增量请求合并、请求正文读取和网络面板实机验证。
- launch.json JSONC、字段映射、envFile、workspace 向上查找和真实多应用仓库导入验证。
- 启动命令预览的 Launch / Attach、模式、设备、参数、环境变量和 launch.json 应用联动验证。
- launch.json 右侧抽屉的打开、应用关闭、按钮 / 遮罩关闭和焦点返回验证。
