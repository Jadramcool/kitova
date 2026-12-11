# Flutter 调试工作台

独立插件：`plugin-sdk/market/packages/flutter-packager-src/`
当前版本：`2.3.1`

## 定位

2.1 将工作台收敛为三个主工作流：

1. **调试**
2. **打包**
3. **Git**

左侧只负责项目树、当前项目的调试会话和后台任务。测试与自定义命令保留为次级工具，不再占用一级导航。

## 窗口

- Host Chrome 外壳
- 默认 1360 × 860
- 最小 1080 × 720
- `Ctrl+1 / Ctrl+2 / Ctrl+3` 切换调试、打包和 Git
- 插件内容顶部使用独立的 60px 工作流栏，三个主模式始终完整可见
- 宿主标题栏只保留产品身份、版本、运行状态和窗口控制

## 调试

- 导入单个 Flutter 应用，或包含多个应用和共享库的 monorepo
- 自动发现 Windows、Chrome、Edge、Android、iOS 等 Flutter 设备
- 内置 ADB 无线调试：设备发现、Android 11+ 扫码配对 / 配对码配对、mDNS 连接端口自动发现、连接/断开与 USB TCP/IP 兼容模式
- 扫码配对遵循 Android 官方 `WIFI:T:ADB` 协议：生成一次性二维码，手机扫码后自动识别 `_adb-tls-pairing._tcp` 并完成配对
- 配对密码只保存在 sidecar 内存中，二维码约 2 分钟有效，关闭抽屉即撤销会话
- 配对前预检手机配对端口；Windows 下配对码通过系统行尾写入 ADB stdin，与 Android Studio 行为一致
- ADB 连接成功后自动刷新 Flutter 设备并选中对应真机
- 支持 Debug、Profile、Release、Launch 和 Attach
- 支持 FVM、项目 `android/local.properties`、`FLUTTER_ROOT` 与 PATH SDK 解析
- 复用打包环境配置，自动注入入口文件、Flavor、API Base URL 和 Dart Define
- 导入并应用 VS Code JSONC `launch.json`
- 使用 Flutter Debug Adapter 管理真实调试会话
- 支持热重载、热重启、暂停、继续、单步、调用栈、作用域、变量和表达式求值
- 支持断点持久化、日志搜索、自动热重载和 DevTools
- 网络面板支持筛选、详情、JSON 树、请求/响应正文、cURL 与子树复制
- 启动配置中的 Flutter toolArgs 和应用参数默认折叠到“高级启动参数”
- 测试作为调试页的次级视图，可运行全部测试或单个测试文件

## 打包

- Android APK / App Bundle
- iOS App / IPA；实际构建要求 macOS、Xcode 与 CocoaPods
- Windows Release，可选 NSIS 安装包
- 每个环境独立保存 Flavor、入口文件、API Base URL 和 Dart Define
- 版本严格读取工程根目录的 `pubspec.yaml`
- 构建任务、日志、停止、退出码和产物集中在同一个打包页面
- Windows 可复用项目 `installer/windows/build_nsis.ps1`，否则使用内置 NSIS 模板
- 自动查找 PATH、系统 NSIS 和 Tauri 下载的 `makensis.exe`
- 支持项目脚本 `Version + BuildNumber` 参数契约及 `build/bin` 产物回收
- Windows 提供“仅复用现有 Release 重打安装包”次要操作
- 产物支持定位、复制、归档和确认删除
- Android 自动兼容旧 Gradle / AGP / Kotlin 检测阈值
- Windows 跨盘 Pub 缓存场景自动关闭 Kotlin 增量编译

## Git

- 显示仓库根目录、分支、上游、领先/落后和最近提交
- Fetch、Pull `--ff-only`、Commit 与 Push 均位于 Git 页内
- 默认暂存全部变更
- 支持分支切换和工作区变更列表
- Push 不再作为 Git 页的全局默认主操作，避免误触

## 自定义命令

- 与 Git 一起位于仓库工具区，不占一级入口
- 每个工程独立保存 PowerShell 命令预设
- 运行命令后直接显示 stdout、stderr、退出码和产物路径
- 属于高信任能力，请只运行可信命令

## 权限与安全

- `native`：扫描文件，启动 Flutter SDK、DAP、任务、Git、NSIS 和受限 ADB 调试操作
- `native` 的 ADB 仅开放状态、扫码会话、配对、连接、断开、服务重启和 USB TCP/IP，不提供任意 adb 命令执行
- `storage`：保存项目、SDK、会话、断点、环境配置和命令预设
- `clipboard:write`：复制日志、命令和路径
- 启动命令预览可能包含本地环境变量值，分享前应主动脱敏
- 插件不会自动提交、推送或安装生成产物

## 构建

```powershell
python scripts/build_flutter_packager_plugin.py
```
