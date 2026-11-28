# Flutter 调试工作台

独立插件：`plugin-sdk/market/packages/flutter-packager-src/`
当前版本：`1.1.1`

## 定位

面向 Flutter 工程的独立运行与调试工作台。启动时自动扫描上次选中的默认项目；新项目需主动导入，其他已导入项目按需读取。支持单个 Flutter 应用和多应用仓库根目录。工具箱只暴露一个模块入口，打包是该工作台中的一个功能。

## 窗口

- Host Chrome 外壳
- 默认 1360 × 860
- 最小 1080 × 720
- 左侧统一导航承载项目树、子工程、会话、后台任务和工具入口
- 右侧以紧凑上下文工具栏承载项目状态与当前唯一主操作
- 点击项目进入启动配置；点击会话进入日志与调试；测试、打包、Git 和命令位于侧栏工具区

## 项目与 SDK

在「打包」或「项目配置」的 **Flutter SDK** 下拉框选择版本。列表会识别本机 FVM 缓存中的可用 SDK，也可以用「添加 SDK」选择已初始化的 Flutter SDK 根目录。各项目分别保存选择，后续构建、测试和新会话使用该版本。切回「自动解析」即可跟随项目 FVM、`FLUTTER_ROOT` 或 `PATH`。指定的 SDK 缺失时会提示修正路径。


- 主动导入项目文件夹；多应用仓库根目录显示为“工作区”，并发现其下 Flutter 子工程
- 子工程区分应用与库，显示版本、Windows 支持、Release 产物、Git 分支与脏状态
- Flutter SDK 按项目配置、`.fvm/flutter_sdk`、`FLUTTER_ROOT`、PATH 顺序解析
- 会话和构建日志显示实际 SDK 路径、来源和版本
- Git 状态、Fetch、Pull `--ff-only`、Push、全部暂存提交和分支切换

## 运行与调试

- 自动发现 Windows、Chrome、Edge、Android、iOS 等 Flutter 设备
- 设备名称、ID 与平台合并显示在运行设备下拉项中，选择后不再额外占用一行
- 支持 Debug、Profile 和 Release 模式，以及自定义入口和 Flutter 参数
- 启动前可选择运行环境，复用打包页的生产 / 预发布 / 测试环境配置；
  Flavor、入口文件、API Base URL 和 Dart Define 会同步注入 DAP 启动参数
- 运行环境会覆盖同名的入口、`--flavor` 与 Dart Define 手动项，命令预览显示最终参数；Attach 不注入环境
- 支持导入项目或上层工作区的 JSONC `launch.json`，选择并应用多套 launch / attach 配置
- `launch.json` 配置通过启动配置标题栏入口在右侧抽屉中管理，不再常驻占用主工作区底部
- 支持 toolArgs、程序 args、envFile、环境变量、VM Service URI、设备、模式和停止启动选项
- 启动参数变化时实时展示 Windows PowerShell 等效命令，支持复制；实际执行仍由 Flutter DAP 管理
- 启动配置卡片撑满主工作区高度，参数编辑区吸收额外空间，启动命令保持紧凑高度并内部滚动
- 启动表单使用统一标签和控件对齐；工具参数与程序参数提供更大的多行编辑区
- 命令预览只包含可执行 PowerShell 命令，不混入注释、SDK 说明或 DAP 提示
- 未支持字段保留原始 JSON 并逐项提示，不会静默丢弃
- 使用 Flutter Debug Adapter 管理真实调试会话，不额外启动第二份 `flutter run`
- 支持热重载、热重启、暂停、继续、单步跳过、进入和返回
- 支持调用栈、作用域、变量、表达式求值和只读源码
- 点击源码行号设置或取消断点，断点按项目持久保存
- 显示会话状态、SDK、VM Service、运行时长和退出码
- 日志支持按游标增量读取、搜索、暂停跟随和清空
- 使用当前 SDK 启动 DevTools 服务，在会话详情中内嵌显示并连接 VM Service
- 支持重新加载和在外部浏览器中打开 DevTools 作为降级路径
- 网络面板通过 VM Service HTTP profiling 采集 Debug 会话中的 `dart:io` HttpClient 请求
- 支持请求筛选、状态码、耗时、Headers、Query / 表单参数、JSON 树格式化、
  节点右键复制子树 / 值 / 路径、格式化 / 原始正文切换、URL / cURL 复制和
  256 KiB 正文上限

## 自动热重载

- 仅对 Debug 会话启用
- 监听项目 Dart 文件和 `.dart_tool/package_config.json` 中的本地路径依赖
- 过滤 `build`、`.dart_tool`、`.git`、平台目录、`node_modules` 等路径
- 连续保存先合并，等待 600ms 后执行一次热重载
- 编译失败保留会话和错误日志，下一次源码变化后重新尝试

## 构建任务

- 结构化构建目标：Android APK / AAB、Web、Windows、Linux、macOS、iOS / IPA、AAR 和 Flutter Assets
- 每个任务记录命令、SDK、版本、状态、日志、退出码、耗时和产物
- 同一项目最多一个活动构建，不同项目可以并行
- 任务可切换、停止、移除并打开产物目录
- Windows Job Object 持有任务进程树，取消任务时回收 Flutter、Dart、Gradle、MSBuild 后代进程
- 日志同时限制行数和字节数
- 支持 Android、Web、Windows、Linux、macOS 和 iOS 常见产物路径解析

## 测试

- 发现 `test/**/*_test.dart`
- 支持运行全部测试或单个测试文件
- 使用项目实际 SDK 执行 `flutter test --machine`
- 从 machine 事件统计通过、失败和跳过
- 保留完整测试输出、退出码和停止入口

## 打包

- 左侧工具入口采用纵向布局，一个“打包”工具覆盖 Android、iOS 和 Windows
- Android 支持 APK 与 App Bundle
- iOS 支持 App 与 IPA；实际构建要求 macOS、Xcode 与 CocoaPods
- Windows 支持 Release，并可构建成功后自动生成 NSIS 安装包
- 打包版本严格只读自工程根目录的 `pubspec.yaml`，不接受工作台覆盖
- `pubspec.yaml` 使用 `buildName+buildNumber`，产物按
  `应用显示名-环境-buildName.buildNumber.ext` 命名
- 每个环境独立配置 Flavor、入口文件、API Base URL 和 Dart Define；
  默认传入 `--dart-define=ENV=<环境>`
- Windows 优先复用 `installer/windows/build_nsis.ps1`，否则使用内置 NSIS 模板
- 自动查找 PATH、系统 NSIS 与 Tauri 下载的 `%LOCALAPPDATA%\tauri\NSIS\Bin\makensis.exe`，并注入 `MAKENSIS` 给项目脚本
- Windows 安装包必须成功构建 Release；勾选 NSIS 时自动移除 Debug/Profile 模式参数
- 安装包输出目录可配置为工程 `installer/` 下的相对路径，默认 `installer/out`
- NSIS 任务提供实时日志、停止、耗时、退出码和持久错误状态
- sidecar 只接受本次实际产生或更新的 EXE；脚本返回成功但没有新产物时明确失败
- 打包产物支持单文件归档、全部一键归档和行内确认删除；归档移动到工程根目录的 `artifacts-archive/`

## POS / KDS 兼容

已针对 `lark-flutter-clerk-platform` 的 `app_pos` / `app_kds` 约定验证：

- Release 目录：`build/windows/x64/runner/Release`
- 安装脚本按位置接收：`ReleaseDir`、`Version`、`EnvName`、`OutputDir`
- NSIS 输出到 `installer/out`

## 权限与安全

- `native`：扫描文件，启动 Flutter SDK、DAP、任务和 Git，编译安装包
- `storage`：保存项目、SDK、会话配置、断点、自定义命令和安装参数
- `clipboard:write`：复制日志或路径
- 启动命令预览可复制本地环境变量值，分享命令前应主动脱敏
- 自定义 PowerShell 命令属于高信任能力
- 插件不会自动提交、推送或安装生成的安装包

## 构建

```powershell
python scripts/build_flutter_packager_plugin.py
```
