# Flutter 调试工作台

独立插件：`plugin-sdk/market/packages/flutter-packager-src/`

> 产品定位：以调试、打包和 Git 为核心的 Flutter 桌面工作台。
> 当前版本：`2.3.1`

## 信息架构

2.1 将一级工作流收敛为三个：

1. **调试**
2. **打包**
3. **Git**

```text
Host Chrome：产品身份、版本、运行状态、窗控
└─ 插件顶部工作流栏：调试 / 打包 / Git
   ├─ 调试
   │  ├─ 启动配置
   │  ├─ 运行会话
   │  └─ 测试
   ├─ 打包
   │  ├─ 平台与发布配置
   │  ├─ 任务输出
   │  └─ 产物
   └─ Git
      ├─ Git
      └─ 自定义命令

左侧栏
├─ 项目树
├─ 当前项目会话
└─ 当前项目后台任务
```

- 插件内容顶部使用独立工作流栏承载三个主模式，支持 `Ctrl+1 / Ctrl+2 / Ctrl+3` 切换。
- 宿主标题栏不再渲染小型页签，工作流切换不再与产品名和版本争抢层级。
- 测试降为调试工作区的次级视图。
- 自定义命令降为 Git 旁的仓库工具。
- 原先独立的「项目配置」「构建任务」不再作为一级入口。

## 窗口

- Host Chrome 外壳
- 默认 1360 × 860
- 最小 1080 × 720
- 左侧只保留项目、会话与任务上下文
- 内容区只保留当前工作流和唯一主操作

## 调试

- 导入单个 Flutter 应用，或包含多个应用和共享库的 monorepo。
- 左侧项目树支持工作区、应用和库。
- 启动配置包含设备、Launch / Attach、Debug / Profile / Release、运行环境、
  入口文件和 Flutter SDK。
- Flutter toolArgs 与应用参数折叠在「高级启动参数」中。
- 启动命令预览使用独立功能面板，不复用静态工程摘要栏。
- 内置 ADB 无线调试抽屉：检测 Platform-Tools、展示 USB / Wi-Fi 设备、首次配对与后续重连。
- Android 11+ 支持官方扫码配对：生成 `WIFI:T:ADB;S:<服务名>;P:<一次性密码>;;` 二维码，匹配手机广播的 `_adb-tls-pairing._tcp` 后自动配对。
- 扫码配对密码只保存在 sidecar 内存中，二维码约 2 分钟有效；关闭抽屉或切换会话会立即撤销。
- 配对前预检手机配对端口；Windows 下配对码通过系统行尾写入 ADB stdin，与 Android Studio 行为一致。
- 同时保留配对码配对；配对后轮询 ADB mDNS 自动发现 `_adb-tls-connect._tcp` 连接端口并自动连接。
- 可手动填写 IP:端口 连接，支持断开、重启 ADB 服务，以及 USB 设备切换到传统 TCP 5555 兼容模式。
- ADB 连接成功后自动刷新 Flutter 设备列表并选中对应无线真机。
- SDK 按项目配置、FVM、`android/local.properties`、`FLUTTER_ROOT`、PATH 顺序解析。
- 运行环境复用打包配置，自动注入入口文件、Flavor、API Base URL 和 Dart Define。
- 支持 JSONC `launch.json` 导入、配置应用、字段诊断和源文件定位。
- 通过 Flutter Debug Adapter 管理真实调试会话。
- 支持热重载、热重启、暂停、继续、单步、调用栈、作用域、变量和表达式求值。
- 支持断点持久化、自动热重载、DevTools 和网络请求检查。
- 测试支持发现、全部运行、单文件运行、停止和 machine 输出统计。

## 打包

- Android 支持 APK 与 App Bundle。
- iOS 支持 App 与 IPA；实际构建要求 macOS、Xcode 和 CocoaPods。
- Windows 支持 Release，并可生成 NSIS 安装包。
- 构建配置、任务输出和产物位于同一个打包工作区。
- 版本严格只读自工程根目录的 `pubspec.yaml`。
- 环境按工程保存 Flavor、入口文件、API Base URL 和 Dart Define。
- 产物命名为 `应用显示名-环境-buildName.buildNumber.ext`。
- Windows 优先复用项目 `installer/windows/build_nsis.ps1`，否则使用内置模板。
- 自动查找 PATH、系统 NSIS 和 Tauri 下载的 `makensis.exe`。
- Windows 提供“仅复用现有 Release 重打安装包”次要操作。
- 高级 Flutter 构建参数默认折叠。
- 产物支持刷新、复制、定位、单文件归档、一键归档与确认删除。

## Git

- 展示仓库根目录、分支、上游、领先/落后和最近提交。
- Fetch、Pull `--ff-only`、Commit、Push 和分支切换均位于 Git 页内。
- Push 不再作为全局默认主操作，降低误触风险。
- 默认暂存全部变更。
- 自定义 PowerShell 命令与 Git 位于同一仓库工具区。
- 自定义命令任务显示实时 stdout / stderr、退出码和产物路径。

## 权限与安全

- `native`：Flutter SDK、DAP、任务、Git、文件扫描、安装器和受限 ADB 无线调试操作。
- `storage`：项目、SDK、会话、断点、环境和命令配置。
- `clipboard:write`：复制日志、命令和路径。
- 自定义 PowerShell 命令属于高信任能力。
- ADB 仅提供固定操作白名单，不接受任意命令；配对码与扫码配对密码只用于单次操作，不写入存储或日志。
- ADB 地址会校验主机与端口，避免把参数注入为 adb 选项。
- 启动命令预览可能包含本地环境变量，分享前需要脱敏。
- 插件不会自动提交、推送或安装生成产物。

## 验证

```powershell
pnpm run check:flutter-plugin
pnpm run check:frontend
pnpm run test
```

覆盖：

- Vue 类型检查、ESLint 与 Prettier。
- 三工作流导航契约。
- 调试、打包、Git、自定义命令和任务状态组件测试。
- sidecar DAP、SDK、构建、NSIS 与 Android 工具链兼容测试。
- `1360 × 860` 浅色和 `1080 × 720` 深色 Visual QA。
- 市场 ZIP、插件清单、sidecar 哈希和市场索引一致性检查。
