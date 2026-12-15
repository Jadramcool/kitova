# 开发状态与待办

> 只记录**当前开发状态、下一步和验收缺口**；功能细节放在 [`modules/`](modules/)，
> 架构约定放在 [`ARCHITECTURE.md`](ARCHITECTURE.md)，界面规范放在 [`UI.md`](UI.md)。

## 当前状态（发布基线与工作树开发进展分列）

### 版本与主干

- 当前开发基线为 **`0.2.0-beta.4`**，`package.json`、`src-tauri/Cargo.toml` 和
  `src-tauri/tauri.conf.json` 三处版本一致。
- `master` 已启用 `Windows / full check` 必需检查；最近一次全量门禁和 Windows CI
  均通过。
- 当前主线已完成 Windows CI、Beta 更新链路、应用内更新和对应宿主状态机测试；
  `v0.2.0-beta.1`、`v0.2.0-beta.2`、`v0.2.0-beta.3`、`v0.2.0-beta.4` 与固定
  `updater-beta` 通道已正式发布。beta.4 已从 beta.2 完成真实应用内下载、安装、
  自动重启和数据保留验收；下一步是签名失败路径验收与后续 Beta。

### 宿主与插件系统

- 主窗口已形成五个一级页面：工作台 / 插件 / 工具库 / 插件市场 / 设置。
  自绘标题栏、可折叠侧栏、页面切换和导航动画已落地；窄窗口默认使用图标栏。
- 系统插件「系统工具」声明并实现了 8 个宿主功能：置顶 / 隐藏 / 唤回窗口、
  剪贴板历史、脚本运行、速记、计时器和系统信息。功能实现表统一在
  `src-tauri/src/toolbox/host_tools.rs`。
- 插件页支持授权、撤销授权、插件级禁用 / 启用、卸载；卸载可选择保留或删除插件
  私有存储与工具箱配置。系统插件不可撤销、禁用或卸载。
- 插件窗口支持 `native` / `host` / `custom` 三种外壳；Host Chrome 提供标题栏、
  页签、窗控与 Footer。插件使用独立 WebView2 数据目录（位于 `%LOCALAPPDATA%`），
  并按窗口身份隔离静态资源。
- 全局输入面板可搜索 Windows 开始菜单、`AppsFolder` 和手动添加的应用，也搜索
  Kitova 工具；支持拼音、最近使用、固定、网格键盘导航与本地索引缓存。主窗口
  `Ctrl+K` 是只看 Kitova 工具的命令面板。工作树新增[快捷面板实时结果 provider](PLUGIN_LAUNCHER_RESULTS.md)，未因此改变已发布 Beta 的能力。
- 统一右键菜单已覆盖主窗口、输入面板和插件宿主，支持结构化菜单、快捷键提示与
  键盘导航。
- 插件权限、窗口 ACL、Feature 级权限范围、系统主题跟随和独立插件数据目录均已落地。

### 本地插件市场

- 插件市场仍按本地开发市场运行：只维护 `plugin-sdk/market/index.json`、当前引用的
  ZIP 和本地默认市场副本；线上服务、账号、评论、排行榜和第三方提交均未实现。
- 工作树的本地市场清单以 [`plugin-sdk/market/index.json`](../plugin-sdk/market/index.json) 为准；其中本地搜索是快捷面板实时结果 provider 的首个接入方。
- 系统与 AI 监控 1.4.0 已作为新市场插件加入；Flutter 调试工作台已升级到 2.3.1，
  包含 ADB 无线调试与扫码配对。两者都随 `0.2.0-beta.3` 进入发布准备。
- 二维码、文本工具等源码保留在仓库中，但当前未上架；源码存在不等于市场已发布。
- 二维码已从宿主抽离为独立市场插件 + Rust sidecar。生成侧 50 张可扫码验收为
  **50/50** UTF-8 原始字节一致；真实手机 50 张照片门禁按用户决定暂缓。

### 发布与应用内更新

- 当前只支持 **Windows x64 + NSIS**。Beta 包未配置 Windows Authenticode 证书，
  安装时仍可能显示“未知发布者”。
- Tauri updater 签名已启用，与 Authenticode 相互独立；签名私钥只保存在 GitHub
  `release` Environment Secrets。
- 已配置两条 GitHub Actions：
  - `Windows CI`：在 `windows-latest` 执行完整 `pnpm run check`。
  - `Beta Release`：手动触发，构建 NSIS、生成 `.sig` 和 `latest.json`，可选发布并
    更新固定 `updater-beta` 清单入口。
- `v0.2.0-beta.1`、`v0.2.0-beta.2`、`v0.2.0-beta.3` 与 `v0.2.0-beta.4` 已通过
  `publish=true` 正式发布为 GitHub Pre-release，包含 NSIS 安装包、`.exe.sig` 和
  `latest.json`；固定 `updater-beta` Release 已同步维护可变 `latest.json`。
- 升级链路已完成一次真实端到端验收：已安装 beta.2 → 检查到 beta.4 → 下载 →
  安装 → 自动重启；升级后市场源、8 个插件、市场缓存、剪贴板历史与授权记录均保留。
- 发布工作流会把 `latest.json` 的 GitHub API 资产地址改写为
  `github.com/.../releases/download/...`，避免系统代理环境返回 403。
- 更新端点已返回 `200` 且 JSON 通过校验；本地安装 Beta 后，客户端检查更新已能
  正确返回“当前已经是最新版本”。
- 设置页「更新」分区已支持手动检查、下载进度、取消下载、安装与宿主重启；下载和
  安装运行在 Rust 宿主后台任务中，设置页通过 `updater_status` 轮询进度。
- 宿主状态机已覆盖未检查时禁止下载 / 安装、检查成功 / 空结果 / 错误、取消限制和
  跨语言序列化。当前缺少的是从 `0.2.0-beta.3` 到 `0.2.0-beta.4` 的站内下载 /
  安装端到端验收。

### 质量与兼容性

- 2026-12-15 最近一次完整门禁通过：前端 114 个测试文件 / 878 项测试、主宿主 Rust
  346 项测试通过，2 项按设计忽略；Clippy、格式检查和全部插件构建 / 测试通过。
- Windows 11 26200 已完成主要功能和窗口冒烟；Windows 10 尚未实机验证。
- 150% 显示缩放已通过；100% / 125% 尚未回归。
- 浅色启动与深色 token 已验证；系统深浅主题实机切换和高对比度模式仍待验证。
- 卸载器默认勾选 **Keep application settings and data**，取消勾选才会删除应用数据。

## 待办

### P0：首个公开 Beta 与升级验收

- [x] 执行 `pnpm run check`，确认发布提交与 `master` CI 全绿。
- [x] 运行 `Beta Release` 并使用 `publish=true` 发布 `v0.2.0-beta.1`。
- [x] 检查版本化 Release 包含 NSIS 安装包、`.exe.sig` 和 `latest.json`。
- [x] 检查固定 `updater-beta` Release 存在，且
      `https://github.com/Jadramcool/kitova/releases/download/updater-beta/latest.json`
      返回 `200` 并指向当前 Beta。
- [x] 安装 `0.2.0-beta.1` 作为升级基线，确认客户端检查更新返回“当前已经是最新版本”。
- [x] 发布 `v0.2.0-beta.2`（2026-12-07），版本化 Pre-release 与 `updater-beta`
      清单均已更新。
- [x] 发布 `v0.2.0-beta.3`（2026-12-14），草稿构建、NSIS、`.exe.sig`、
      `latest.json` 与 `updater-beta` 清单均已验证并切换。
- [x] 发布 `v0.2.0-beta.4`（2026-12-14），草稿构建、NSIS、`.exe.sig`、
      `latest.json` 与 `updater-beta` 清单均已验证并切换。
- [x] 从已安装的 `0.2.0-beta.2` 完成真实应用内下载、安装和自动重启，升级到
      `0.2.0-beta.4`。
- [x] 验证升级后插件、配置、市场缓存和用户数据不丢失。
- [ ] 验证签名失败时会拒绝安装，并给出可恢复的错误提示。

### P1：兼容性与发布质量

- [ ] Windows 10 实机验证（当前只在 Windows 11 26200 验证）。
- [ ] 100% / 125% 显示缩放验证（当前 150% 通过）。
- [ ] 高对比度模式验证；当前设计令牌没有 `forced-colors` 专项分支。
- [ ] 深色系统主题实机切换验证（代码已监听 `onThemeChanged`）。
- [ ] 正式 Stable 前评估 Windows Authenticode 证书；当前 Beta 继续使用未签名安装包。
- [ ] 若重新上架二维码，执行真实手机 50 张照片门禁；恢复时按 `>=92%`
      （至少 46/50）执行，样本要求见 [`modules/qrcode.md`](modules/qrcode.md)。

### 宿主底座

- [x] 无头插件动作（Headless Action）与结果回传：`headless: true` + 隐藏 WebView，
      `plugin_action_result` 回传 `{ ok, message }`，15 秒超时。
- [x] 动态 Feature / 快捷入口协议（`dynamicFeatures` + `KitovaDynamicFeatures`）。
- [x] 首个动态入口落地插件 `scene-switcher` 1.0.0。
- [x] 插件运行状态与资源占用（`plugin_runtime_status` + 独立「资源监控」页，2 秒自动刷新）。
- [x] 快捷面板首帧缓存（应用与工具索引本地缓存）。
- [x] 插件 / 功能 SVG 深浅图标重构与自定义图标上传。
- [x] 亚克力 / 液态玻璃皮肤与 JSON 自定义主题热插拔。
- [ ] Sidecar 可配置超时 + 共享 Rust 工具 crate。
- [ ] Scoped File Token。

### P2：插件市场下一阶段

- [x] 拆分宿主与插件 / 市场的检查入口（`check:host` / `check:plugins` /
      `build:market`），并在插件范围内校验 `apiVersion` / `minHostVersion`
      兼容性。
- [x] 增加插件侧独立 `Market Build` 工作流，构建并上传 `plugin-sdk/market`
      artifact。
- [x] 增加 `artifact.json` 锁：记录宿主版本、index 哈希与插件源码摘要；宿主
      构建前校验，源码改了未重建会失败。
- [x] ZIP 固定时间戳与条目顺序，配合源码摘要做生成物新鲜度校验。
- [x] 实现 SemVer 更新判断、下载进度 / 取消、市场缓存与安装时版本一致性校验。
- [ ] 市场可靠性剩余项：断点续传、自动退避重试与缓存 TTL / 手动清理。
- [x] 实现事务化安装与失败回滚（staging + 旧目录备份 + rename 失败恢复）。
- [ ] 损坏包隔离与替换失败后的启动验收测试仍需补充。
- [x] 安装器显式比对索引版本与 ZIP 根清单版本。
- [ ] 建立插件签名与发布者信任链，避免仅依赖市场索引哈希。
- [ ] 线上市场、第三方插件提交和排行榜暂不建设；当前继续使用仓库内
      `index.json` 白名单与本地默认市场副本。
- [ ] P2 相机扫码：方案选型、权限、取帧、sidecar 解码和失败提示。
- [ ] 宿主手动主题 / 字号 / 密度与插件窗口的同步策略。当前架构不跨源继承，
      插件只跟随系统主题；若要同步，需要宿主显式传参或增加能力桥。

### P3：持续维护

- [ ] 插件内容变化后升级插件版本、重新生成 ZIP / SHA-256，并运行
      `pnpm run check:versions`。
- [ ] 新增功能时在 `docs/modules/` 增加独立页面，并更新
      [`modules/README.md`](modules/README.md) 与本文件状态。
- [ ] 过程性材料（调研、评审、验收快照）不放 `docs/`；需要留档时放
      `_archive/`（已加入 `.gitignore`）。

## 常用命令

```bash
pnpm run tauri dev             # 启动开发宿主
pnpm run tauri build           # 构建 NSIS 安装包和便携版
pnpm run check                 # 完整门禁：依赖、版本、前端、插件和 Rust
pnpm run check:versions        # 应用版本、插件清单、市场索引和 ZIP 哈希
pnpm run check:rust            # rustfmt + clippy + 宿主测试
python scripts/make_demo_market.py  # 同步开发市场到本地默认市场
pnpm run build:json-plugin     # 重新生成 JSON 工具市场包
pnpm run build:file-toolkit-plugin  # 重新生成文件工具箱市场包
pnpm run build:qrcode-plugin   # 按需生成二维码市场包
```

## 文档约定

- 功能模块文档：`docs/modules/<module>.md`，一个模块一页，自包含。
- 跨模块架构：`docs/ARCHITECTURE.md`；界面规范：`docs/UI.md`；上手：
  `docs/GETTING_STARTED.md`；发布与更新：`docs/RELEASE.md`。
- 状态、当前里程碑和验收缺口：本文件。
- 调研、评审、历史设计：不进 `docs/`，归档在 `_archive/`。
