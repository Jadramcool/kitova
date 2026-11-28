# 开发状态与待办

> 只记录**当前开发状态、下一步和验收缺口**；功能细节放在 [`modules/`](modules/)，
> 架构约定放在 [`ARCHITECTURE.md`](ARCHITECTURE.md)，界面规范放在 [`UI.md`](UI.md)。

## 当前状态（2026-11）

- 当前开发基线为 `0.1.0`，以 `package.json` 为版本单一来源。
- 主窗口已形成五个一级页面：工作台 / 插件 / 工具库 / 插件市场 / 设置。
  自绘标题栏、可折叠侧栏、页面切换和导航动画已落地；窄窗口默认使用图标栏。
- 系统插件「系统工具」声明并实现了 8 个宿主功能：置顶 / 隐藏 / 唤回窗口、
  剪贴板历史、脚本运行、速记、计时器和系统信息。功能实现表统一在
  `src-tauri/src/toolbox/host_tools.rs`。
- 插件页支持授权、撤销授权、插件级禁用 / 启用、卸载；卸载可选择保留或删除插件
  私有存储与工具箱配置。系统插件不可撤销、禁用或卸载。
- 插件窗口支持 `native` / `host` / `custom` 三种外壳；Host Chrome 提供标题栏、
  页签、窗控与 Footer。插件使用独立 WebView2 数据目录（位于 `%LOCALAPPDATA%`），并按窗口身份隔离静态资源。
- 全局输入面板可搜索 Windows 开始菜单、`AppsFolder` 和手动添加的应用，也搜索 Kitova 工具，支持拼音、最近使用、固定、
  网格键盘导航与本地索引缓存；主窗口 `Ctrl+K` 是只看 Kitova 工具的命令面板。
- 统一右键菜单已覆盖主窗口、输入面板和插件宿主，支持结构化菜单、快捷键提示与键盘导航。
- 插件市场仍按本地开发市场运行：只维护 `plugin-sdk/market/index.json`、
  当前引用的 ZIP 和本地默认市场副本；线上服务、账号、签名、评论和排行榜均未实现。
  当前设计与维护流程见 [`modules/plugin-market.md`](modules/plugin-market.md)。
- 二维码已从宿主抽离为独立市场插件 + Rust sidecar：
  - 插件源码：`plugin-sdk/market/packages/qrcode-src/`
  - 共享算法：`plugin-sdk/market/packages/qrcode-src/native/qr-core/`
  - 本地构建包：`plugin-sdk/market/packages/qrcode-1.0.0.zip`（按需生成，当前默认市场未上架）
  - 模块文档：[`modules/qrcode.md`](modules/qrcode.md)
- 宿主只保留 `native_call` 能力桥；`qr_*` 命令、`qrcode` capability 和内置二维码模块已删除。
- 插件窗口配置、窗口 ACL、系统主题跟随已完成。
- P0 补充验证已通过：窗口拖动/最小化/最大化/关闭、原生多选、复制图片、
  PNG 512/1024/2048/4096、SVG、历史兼容/损坏/回退、市场安装/授权/卸载/重装。
- 生成侧 50 张可扫码验收：zxing-cpp **50/50** UTF-8 原始字节一致。
- 快速上手、架构、UI、插件开发、插件市场和各功能模块文档已按当前实现重新校对。

## 待办

### 发布前

- [ ] 若重新上架二维码，执行真实手机 50 张照片门禁：**按用户决定暂缓**；
      恢复时按
      `≥92%`（至少 46/50）执行，样本要求见 [`modules/qrcode.md`](modules/qrcode.md) 的验证状态。
- [ ] 当前本地市场正式打包时执行：

  ```powershell
  pnpm run check
  pnpm run build:file-toolkit-plugin  # 改动哪个插件就运行对应脚本
  python scripts/make_demo_market.py
  pnpm run tauri build
  ```

  插件内容变化后必须升级版本并重新生成 ZIP / SHA-256；`check_versions.py`
  会检查索引、源码清单和当前引用包是否一致。

### 环境/兼容性

- [ ] Windows 10 实机验证（当前只在 Windows 11 26200 验证）。
- [ ] 100% / 125% 显示缩放验证（当前 150% 通过；切换系统缩放后再测）。
- [ ] 高对比度模式验证；当前设计令牌没有 `forced-colors` 专项分支。
- [ ] 深色系统主题实机切换验证（代码已监听 `onThemeChanged`，浅色启动与深色
      token 已验证）。

### 功能

- [ ] 插件市场下一阶段（尚未开始）：SemVer 更新判断、下载进度/取消、市场缓存、
      事务化安装与失败回滚，详见 [`modules/plugin-market.md`](modules/plugin-market.md)。
- [ ] 线上市场和第三方插件提交暂不建设；当前继续使用仓库内 `index.json` 白名单
      与本地默认市场副本。
- [ ] P2 相机扫码（P0 未包含）：方案选型、权限、取帧、sidecar 解码、失败提示。
- [ ] 宿主手动主题 / 字号 / 密度与插件窗口的同步策略：当前架构明确不跨源继承，
      插件只跟随系统主题；若要同步，需要宿主显式传参或增加能力桥。

### 文档

- [ ] 新增功能时在 `docs/modules/` 增加独立页面，并更新
      [`modules/README.md`](modules/README.md)。
- [ ] 过程性材料（调研、评审、验收快照）不再放进 `docs/`；需要留档时放
      `_archive/`（已加入 `.gitignore`）。

## 常用命令

```bash
pnpm run tauri dev             # 启动开发宿主
pnpm run check                 # 依赖/版本/前端/Rust/二维码插件全门禁
pnpm run check:versions        # 应用、插件、市场和 ZIP 哈希
pnpm run check:qrcode-plugin   # 插件 typecheck + Vite build + sidecar cargo check
pnpm run build:json-plugin     # 生成当前上架的 JSON 工具包
python scripts/make_demo_market.py  # 复用预构建 ZIP，校验后同步本地默认市场
pnpm run build:qrcode-plugin   # 生成二维码市场包
```

## 文档约定

- 功能模块文档：`docs/modules/<module>.md`，一个模块一页，自包含。
- 跨模块架构：`docs/ARCHITECTURE.md`；界面规范：`docs/UI.md`；上手：`docs/GETTING_STARTED.md`。
- 状态/待办：本文件。
- 调研、评审、历史设计：不进 `docs/`，归档在 `_archive/`。
