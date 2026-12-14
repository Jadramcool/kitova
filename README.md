# Kitova — Tauri 2 插件化工具框架

[![Windows CI](https://github.com/Jadramcool/kitova/actions/workflows/ci.yml/badge.svg?branch=master)](https://github.com/Jadramcool/kitova/actions/workflows/ci.yml)

一个面向 Windows、macOS、Linux 的桌面工具工作台：**Rust 宿主 + Vue3 壳 + Web 插件**。
插件是纯 Web 技术（HTML/JS，可用 Vue/React 打包产物），通过自定义 `plugin://` 协议加载进独立 WebView 窗口运行。

## 版本

当前版本：**0.2.0-beta.4**

版本号单一来源为 `package.json` 的 `version` 字段，`src-tauri/Cargo.toml` 与 `src-tauri/tauri.conf.json` 与之保持同步；
前端界面通过 Vite `define` 在构建期注入 `__APP_VERSION__`，不存在硬编码。

> 当前公开版本为未签名 Beta。发布、更新器和签名约束见 [docs/RELEASE.md](docs/RELEASE.md)。

## 架构

```text
Kitova
├─ 主窗口（Vue 3）：工作台 / 插件 / 工具库 / 插件市场 / 设置
├─ 独立宿主窗口：输入面板 / 剪贴板 / 速记 / 计时器 / 脚本 / 系统信息
├─ 插件窗口：native / host / custom 三种外壳，每个插件独立 WebView2 数据目录（LocalAppData）
└─ Rust 宿主
   ├─ 插件注册表 / 授权 / 启停 / 卸载 / 热重载
   ├─ plugin:// 静态资源与窗口身份校验
   ├─ 能力桥 + Feature 级权限范围
   ├─ 系统插件与 8 个宿主工具
   ├─ 原生 sidecar / 脚本进程 / 全局热键 / 托盘
   └─ 本地开发市场：index.json + ZIP + SHA-256
```

## 快速开始

```bash
# 依赖：Node 20.19+ / 22.13+ / 24+，pnpm 11.17+，Rust 1.88+
# Windows 另需 VS Build Tools C++ 组件；Win10/11 自带 WebView2

pnpm install          # 前端依赖（构建脚本白名单见 pnpm-workspace.yaml，仅放行 esbuild）
pnpm run tauri dev    # 开发模式（Rust 首次编译约 5~15 分钟，之后增量秒级）
pnpm run tauri build  # 打包 NSIS 安装包 + 单独 exe
pnpm run check        # 提交前必跑：check:host + check:plugins 聚合门禁
pnpm run check:host   # 只查主程序：依赖 / 版本 / 前端 / Rust
pnpm run build:market # 重建全部在架插件包并刷新本地默认市场
```

> **第一次跑本项目 → 看 [docs/GETTING_STARTED.md](docs/GETTING_STARTED.md)**（环境、运行与构建、第一次使用、常见问题）。

> **开发规范见 [CONTRIBUTING.md](CONTRIBUTING.md)**（目录职责、命名、提交规范、质量门禁、安全红线）。

> **架构设计见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)**（分层、关键抽象、演进阶段）。

> **功能模块文档见 [docs/modules/README.md](docs/modules/README.md)**（工作台、插件系统、本地市场、工具库与系统工具）。
>
> **界面规范见 [docs/UI.md](docs/UI.md)**（工具的两个形态、状态语义表、用色纪律、令牌与密度）。

> 本机沙盒/精简环境编译提示：先 `source scripts/msvc_env.sh` 补齐 MSVC 环境变量再执行 cargo 命令。

### 构建产物位置

`dist/` 是 **Vite 前端构建输出目录**，每次 `pnpm run build` 都会被清空 —— **不要往里面放任何需要保留的文件**。

`pnpm run tauri build` 的产物在标准 Tauri 目录：

- `src-tauri/target/release/kitova.exe`：便携版单文件（前端已内嵌，双击即用）
- `src-tauri/target/release/bundle/nsis/Kitova_<version>_x64-setup.exe`：NSIS 安装程序（向导式安装 + 开始菜单/卸载支持）

> 卸载器默认勾选 **Keep application settings and data**，会保留配置、插件与历史；取消勾选才会删除应用数据。

> Beta 更新使用 Tauri updater 签名，不包含 Windows Authenticode 证书；发布流程见 [docs/RELEASE.md](docs/RELEASE.md)。

安装示例插件：点侧边栏"打开插件目录"→ 把 `plugin-sdk/examples/hello-plugin/` 整个文件夹复制进去 → 回到面板点"刷新插件列表"→ 点"打开插件"。

二维码插件源码保留在 `plugin-sdk/market/packages/`，当前未上架，需要时单独构建：

```bash
pnpm run build:qrcode-plugin  # 编译 sidecar + Vue 包，生成 plugin-sdk/market/packages/qrcode-1.0.0.zip
```

JSON 工具是纯 HTML 插件，更新源码后重新生成市场包：

```bash
pnpm run build:json-plugin  # 生成 plugin-sdk/market/packages/json-formatter-1.0.0.zip 并更新索引哈希
```

应用图标、标题栏字标和工具图标共用一套生成源：

```bash
python -m pip install -r scripts/requirements-icons.txt
pnpm run generate:icons  # 生成 SVG / PNG / ICO / ICNS；需要本机 Chrome 或 Edge 做光栅化
```

品牌图形探索与尺寸对比见 [designs/kitova-identity/index.html](designs/kitova-identity/index.html)。

安装方式与其它市场插件一致（市场本地源或手动复制 zip 内容到插件目录）。

## 插件源码与市场状态

源码存在不等于市场已上架。当前本地开发市场上架 JSON 工具、图片工具箱、文件工具箱、网络工具箱、API 工作台、本地搜索、Flutter 调试工作台、系统·AI 监控与场景切换；其余源码保留用于开发、
参考或后续重新上架。

| 源码                                               | 用途                                                                                                                                                                      | 当前市场   |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------- |
| `plugin-sdk/examples/hello-plugin/`                | 存储 / 剪贴板 / 通知 / 热键最小示例                                                                                                                                       | 未上架     |
| `plugin-sdk/market/packages/note-src/`             | 轻量速记与插件私有存储                                                                                                                                                    | 未上架     |
| `plugin-sdk/market/packages/password-gen-src/`     | 安全随机密码生成                                                                                                                                                          | 未上架     |
| `plugin-sdk/market/packages/sysinfo-src/`          | 系统信息与 JSON-RPC 原生 sidecar                                                                                                                                          | 未上架     |
| `plugin-sdk/market/packages/json-formatter-src/`   | JSON 解析、格式化、树、比对与导出                                                                                                                                         | **v1.0.0** |
| `plugin-sdk/market/packages/qrcode-src/`           | Vue + Rust sidecar 二维码工具                                                                                                                                             | 未上架     |
| `plugin-sdk/market/packages/text-kit-src/`         | 文本编码 / 解析 / 生成 / 命名工具                                                                                                                                         | 未上架     |
| `plugin-sdk/market/packages/image-toolkit-src/`    | 批量图片压缩 / 转换 / 缩放 / 裁剪 / 水印                                                                                                                                  | **v1.0.0** |
| `plugin-sdk/market/packages/file-toolkit-src/`     | 批量重命名 / 哈希 / 重复文件、原生 sidecar                                                                                                                                | **v1.0.1** |
| `plugin-sdk/market/packages/network-toolbox-src/`  | 一键断网 / 全机上行限速 / 适配器状态 / 网络诊断 / DNS 助手、UAC sidecar                                                                                                   | **v1.4.0** |
| `plugin-sdk/market/packages/sys-ai-monitor-src/`   | CPU / GPU / 内存 / 网络 / 磁盘监控，DeepSeek / OpenCode Go / Antigravity 配额，手机局域网视图、原生 sidecar                                                               | **v1.4.0** |
| `plugin-sdk/market/packages/api-workbench-src/`    | HTTP 请求 / 环境变量 / 历史 / cURL                                                                                                                                        | **v1.0.0** |
| `plugin-sdk/market/packages/flutter-packager-src/` | Flutter 运行调试 / ADB 无线调试与扫码配对 / launch.json 抽屉 / 内嵌 DevTools / JSON 网络检查 / Android·iOS·Windows 打包 / 真实环境配置 / NSIS / 规范产物命名 / 测试 / Git | **v2.3.1** |
| `plugin-sdk/market/packages/local-search-src/`     | Everything 后台实时 provider、分类搜索、文本/图片预览、打开 / 定位 / 复制路径                                                                                             | **v0.5.0** |

剪贴板历史是系统工具能力（见 [docs/modules/clipboard-history.md](docs/modules/clipboard-history.md)），
不再以独立示例插件形式提供。

## 内置能力

宿主自带的能力分为两层：

- **面向用户的功能**（置顶 / 隐藏 / 唤回窗口、剪贴板历史、脚本运行、速记、计时器、系统信息）
  由**系统插件**声明 —— `src-tauri/system-plugin/plugin.json`，随应用分发、免授权、不可卸载，
  执行仍由宿主负责（功能声明 `host: true`）。它在「插件」页里带「系统」标签，
  在工具箱里是置顶的「系统工具」分组。详见 [docs/modules/toolbox.md](docs/modules/toolbox.md)。
  8 个系统功能现在都已有可直接执行的宿主路径（动作或独立窗口）；
  `toolbox/host_tools.rs::HOST_TOOLS` 是 ID 到执行实现的单一注册表。
- **面向插件的能力**（插件调用的宿主 API）见下表。

> **二维码已抽离为独立插件**（`plugin-sdk/market/packages/qrcode-src/`）：Vue 插件包 +
> Rust sidecar，拥有自己的窗口尺寸 / 无边框标题栏 / 历史与文件对话框，不再占用宿主
> `qr_*` 命令或 `qrcode` capability。安装后从插件页授权、在工具箱打开；详见
> [plugin-sdk/README.md](plugin-sdk/README.md) 与 [docs/modules/qrcode.md](docs/modules/qrcode.md)。

| 能力                     | 来源                                                         | 用法                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------------------------ | ------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 插件 KV 存储             | 宿主命令（按插件身份自动隔离，Windows DPAPI 用户级加密落盘） | `invoke('storage_load')` / `invoke('storage_save', { data })`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| 剪贴板读写               | 能力桥命令（按 manifest 权限强校验）                         | `invoke('clipboard_read')` / `invoke('clipboard_write', { text })`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| 系统通知                 | 能力桥命令（按 manifest 权限强校验）                         | `invoke('notify', { title, body })`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| 全局热键                 | tauri-plugin-global-shortcut                                 | 内置 `Ctrl+Alt+Shift+Space` 显隐主窗；插件在 manifest 声明 `hotkey` 即自动注册                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| **输入面板（快速启动）** | 按需创建窗口 `#/quick`                                       | 启动时不创建 WebView；首次全局热键唤起时才建窗，之后隐藏复用。唤起：空查询和搜索均使用紧凑图标卡片，支持 Windows 开始菜单快捷方式、`AppsFolder` MSIX/UWP 应用、设置页手动添加的 `.exe` / `.lnk` 和 Kitova 工具；顶部主页按钮可显示主窗口并切回工作台；应用区最多两行，Kitova 工具区最多两行，应用与工具都可固定到底部独立「固定入口」；支持中文 / 英文 / 拼音全拼与首字母、最近使用、方向键按网格与跨区域选择、`Enter` 启动、`Ctrl+P` 固定、`Ctrl+R` 重新扫描；应用索引与应用图标本地缓存十分钟，应用通过 Windows Shell 启动。支持 `Ctrl+V` 粘贴文本、JSON、文件和图片，并按功能声明的 `quickInput` 类型筛选工具；主窗口 `Ctrl+K` 是独立的仅工具命令面板，不读取应用索引                                                |
| **剪贴板历史**           | 后台服务 `service/clipboard.rs` + 窗口 `#/clipboard`         | 宿主常驻监听系统剪贴板（独立线程 + `AddClipboardFormatListener`，不是轮询）：最多 500 条 / 8 MiB，单条超 100KB 截断，同内容上移并累计命中次数，固定项不参与淘汰且清空默认保留；记录来源进程并在入库时识别类型（链接 / 邮箱 / 代码 / JSON / 颜色 / 路径）；窗口 880×620（最小 720×460）三段式外壳，搜索 + 类型 / 固定筛选 + 已固定 / 今天 / 昨天 / 更早分组 + 全文预览，↑↓ 选择、Enter 复制回填（宿主自己关窗）、Alt+1…9 取第 N 条、Ctrl+P 固定、Delete / Shift+Delete 删除、Esc 关窗（关窗=隐藏）；列表只传 240 字预览、全文按需拉取，落盘 v2 兼容 v1 历史；来源进程黑名单在设置页「剪贴板」分区配置（一行一个进程名，大小写不敏感、`.exe` 可省，留空不过滤），点「保存并应用」即生效、不需要重启宿主。**不对插件开放** |
| **插件热重载**           | notify 文件监控                                              | 增删改插件目录 → 自动重注册热键 + 广播 `plugins-changed`，面板列表实时刷新，无需重启                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **插件权限系统**         | manifest 声明 + 授权记录                                     | 插件声明 `permissions` → 面板展示"授权并启用" → 记录持久化到 `plugin-auth.json`；未授权的插件无法打开/注册热键，宿主命令按权限强校验；清单变更后自动要求重新授权                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| **自定义命令纳入 ACL**   | 窗口 capability + `AppManifest::commands`                    | 登记的自定义命令都经 `build.rs` 生成 `allow-<命令>` 权限，**没有 default 权限集**（默认拒绝）。插件窗口只放行 **白名单中的能力桥命令**；`grant_plugin` / `revoke_plugin` / `market_install` / `set_config` / `set_autostart` / `open_main_page` / `run_feature` / `quick_input_stage` 等**编译期就调不到**。二维码插件通过自己的 sidecar 调用原生能力，不额外占用宿主命令，见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) §4.1                                                                                                                                                                                                                                                                                         |
| **插件市场（本地）**     | `market.rs`                                                  | 当前只维护本地开发市场；支持多个 https URL / 本地路径市场源，按顺序聚合去重（相对 download 自动解析）；下载 → SHA-256 校验 → zip 防穿越解压 → 包内清单一致性校验 → 覆盖安装 → 自动刷新；市场源记忆在 `config.json`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **界面字号**             | 设置页「外观」                                               | 小 90% / 中 100% / 大 115%：字号与图标用 rem，改根字号即整体缩放；间距不变，插件窗口不受影响                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| **面板热键配置化**       | 设置页                                                       | 主窗显隐 / 输入面板热键可视化录入（点击按组合键），保存即重注册并逐项显示注册状态；持久化在 `config.json`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| **原生 sidecar**         | `native.rs`                                                  | 插件声明 `native` 配置即可拥有任意语言编写的原生子进程；前端 `native_call` 以 JSON-RPC 2.0 (stdio 行协议) 调用；按需拉起、窗口销毁回收、宿主退出全量清理；普通方法 5s 超时，原生文件对话框 180s 超时并挂在插件窗口上                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| **托盘常驻**             | `tray.rs`                                                    | 左键单击图标唤出主面板；右键菜单：打开主面板 / 输入面板 / 开机自启 / 退出；主窗口关闭时释放 WebView，托盘和全局快捷键继续运行                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| **开机自启**             | tauri-plugin-autostart + 设置页 / 托盘菜单                   | 设置页「启动与驻留」查询并切换，托盘菜单显示勾选状态，两处实时同步；自启拉起时带 `--minimized`，直接驻留托盘不弹窗                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| **WebView2 存储管理**    | 设置页「存储与缓存」 + WebView2 Profile API                  | 按主界面 / 插件统计 WebView2 配置与可再生缓存体积；支持单个或全部清理。运行中窗口走 `ClearBrowsingData` 清 Disk Cache / CacheStorage / Service Worker，已关闭插件删除固定缓存目录；localStorage、IndexedDB、Cookie 与业务数据保持不动，被锁文件排入下次启动重试                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| **事件总线**             | `bus.rs`                                                     | 事件名 + payload 类型集中定义（前端 `src/types/events.ts` 对应），插件目录变更 / 授权变更自动推送刷新                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |

### 原生 sidecar 协议

插件 manifest 声明：

```json
{
  "permissions": ["native"],
  "native": { "command": "native/sysinfo.exe", "args": [] }
}
```

前端调用（宿主转发到子进程）：

```js
const result = await invoke("native_call", { method: "info", params: {} });
// 子进程按 JSON-RPC 2.0 行协议应答：{"jsonrpc":"2.0","id":1,"result":{...}}
```

- 安全：必须已授权 + 声明 `native` 权限；command 必须在插件目录内（禁绝对路径/`..`）
- 示例：`plugin-sdk/market/packages/sysinfo-src/`（Rust 编译的 245KB sidecar，支持 ping/info/echo）

### 插件市场（本地开发）

- 面板左侧"插件市场"→ 安装包内置的市场索引与 ZIP 会在启动时自动播种到 `%APPDATA%\app.kitova.desktop\market\`；也可以再配置多个本地/HTTPS 市场源 → 加载 → 安装
- 清单格式：`{ "plugins": [ { id, name, version, description, author, download, sha256 } ] }`，示例见 `plugin-sdk/market/index.json`
- 示例市场当前上架 JSON 工具、图片工具箱、文件工具箱、网络工具箱、API 工作台、Flutter 调试工作台、系统·AI 监控与场景切换；`python scripts/make_demo_market.py` 会优先复用各插件构建脚本生成的 ZIP、校验哈希并同步到宿主默认位置；缺失时才从源码打包
- 市场安装的插件同样需要授权后才能运行
- 维护流程、当前限制和后续规划见 [docs/modules/plugin-market.md](docs/modules/plugin-market.md)

### 权限模型

权限为**细粒度**声明；旧版粗粒度名 `clipboard` 仍兼容（自动展开为 read + write），老清单与老授权记录不会失效。

| 权限               | 控制范围                              | 强制级别                                                      |
| ------------------ | ------------------------------------- | ------------------------------------------------------------- |
| `storage`          | 宿主 KV 存储命令（storage_load/save） | **宿主侧强制**                                                |
| `hotkey`           | 全局热键自动注册                      | **宿主侧强制**                                                |
| `clipboard:read`   | 读取剪贴板（clipboard_read）          | **宿主侧强制**（插件窗口 ACL 无剪贴板权限）                   |
| `clipboard:write`  | 写入剪贴板（clipboard_write）         | **宿主侧强制**（同上）                                        |
| `notification`     | 系统通知（notify）                    | **宿主侧强制**（同上）                                        |
| `native`           | 原生 sidecar 子进程                   | **宿主侧强制**                                                |
| `launcher:provide` | 后台插件为快捷面板提供实时结果        | **宿主侧强制**（[接入指南](docs/PLUGIN_LAUNCHER_RESULTS.md)） |
| `quick-input:read` | 读取快捷面板交给当前功能的一次性输入  | **宿主侧强制**（quick_input_take）                            |

> 未实现的权限（`window`、`clipboard:watch`、`process`）**不在可用清单里**，也不在 SDK schema 中：
> 一个权限如果没有任何 `require` 校验它，就不该出现在清单上 —— 否则会变成
> 「用户以为授权了、实际什么也没发生」的幽灵权限。这三个名字仍能被识别，
> 只为兼容老清单与老授权记录（丢掉会让它们被误判为「已授权」）。
>
> `window` 的具体处境：内置的置顶 / 隐藏由宿主对**自己的**窗口执行，不经过插件权限；
> 而插件发起窗口操作的执行通道（bridge）尚未开放 —— 因此没有任何校验点。

插件调用方式（全部经能力桥，自动校验身份与权限）：

```js
const { invoke } = window.__TAURI__.core;
await invoke("storage_save", { data: {...} });
await invoke("clipboard_write", { text: "..." });
await invoke("notify", { title: "...", body: "..." });
```

授权流：未授权插件卡片显示权限清单 + "授权并启用"按钮 → `grant_plugin` 写入记录；可随时"撤销授权"（立即关闭窗口并注销热键）。

打开目录 / URL 由 `tauri-plugin-opener` 提供（宿主窗口可用，插件窗口不在 ACL 白名单内）。

## 插件开发规范

一个插件 = 一个文件夹，放在 `%APPDATA%\app.kitova.desktop\plugins\` 下：

```
plugins/
└─ hello/                ← 目录名必须等于清单 id
   ├─ plugin.json        ← 清单（规范见 plugin-sdk/schema/plugin.schema.json）
   ├─ index.html         ← 入口
   └─ assets/...         ← 其他静态资源（js/css/图片均可，相对路径引用）
```

`plugin.json`：

```json
{
  "id": "hello",
  "name": "Hello 插件",
  "version": "0.1.0",
  "description": "演示插件 API",
  "entry": "index.html",
  "hotkey": "ctrl+alt+shift+h"
}
```

插件页面里通过 `window.__TAURI__`（宿主已注入 `withGlobalTauri`）调用宿主能力，见 `plugin-sdk/examples/hello-plugin/index.html`。

> 插件声明 `features` 后，其功能会出现在工具箱里。**普通插件不要声明 `system` / `host`**：
> 这两个字段是宿主保留的（系统插件专用），在普通插件目录里声明会被判为加载失败或被剔除，
> 详见 [plugin-sdk/README.md](plugin-sdk/README.md) §5。

**从零开始开发、调试和发布插件，请先看 [插件开发手册](docs/PLUGIN_DEVELOPMENT.md)。**

### 系统插件（宿主自带能力的归属）

宿主内置功能不是一个特例分支，而是一个真正的插件：

```
src-tauri/system-plugin/          ← 唯一事实来源（编译期内嵌）
├─ plugin.json                    声明 id/name/system: true 与 8 个 host 功能
└─ index.html                     点开插件时的说明页

%APPDATA%\app.kitova.desktop\system-plugins\system\   ← 启动时物化（内容变了就重写）
```

- **免授权、不可撤销、不可卸载**：它是宿主自身的一部分（`is_authorized` 对系统插件恒真）
- **功能由宿主执行**：`host: true` 的功能不需要 `entry`，动作落 `toolbox/host_tools::run`
- **身份不可伪造**：只有「位于系统插件根 + id 为 `system` + 清单声明 `system: true`」三条同时满足才算系统插件
- **自愈**：目录被删 / 被改，下次启动按内嵌内容恢复；物化失败时工具箱还有内嵌清单兜底

### 声明 ≠ 显示：哪些功能进工具箱

插件（含系统插件）在清单里声明 `features` 只说明**能**提供什么；实际显示哪些由用户在
「插件」页点该插件的「功能」按钮决定，逐项开关，落盘在
`%APPDATA%\app.kitova.desktop\toolbox.json`：

```json
{ "version": 1, "disabled": { "system": ["timer", "todo"] } }
```

- **缺省全开**（记的是「被移出」的名单）：插件升级新增的功能会自动出现，不会被静默藏起来
- 移出工具箱的功能**不再出现在工具箱**，页脚提示还剩几个未启用
- **未授权插件的功能一律不列**（列出来也打不开），页脚提示「N 个功能来自未授权的插件」
- **已启用的功能保留**并标「已停用」/「待授权」，点执行会被宿主挡下并提示去哪儿恢复
- 未授权插件的功能不会执行，也不会静默改动用户配置

> **没声明 `features` 的插件**（如示例市场里的密码生成器 / JSON 工具）不会从工具箱消失：
> 宿主自动补一条以插件显示名命名的打开动作（`action` + `host`，执行 = 打开该插件窗口），
> 所以它既能进工具箱，也能在输入面板里直接打开。

### 安全模型（当前版本）

分**两层**，各挡一件事（详见 [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) §4.1）：

**第一层 · 编译期 ACL**（`capabilities/`）

- 登记的自定义命令经 `build.rs` + `AppManifest::commands` 纳入 ACL，各有 `allow-` / `deny-` 权限
- **没有 default 权限集**：窗口必须在自己的 capability 里显式列出才调得到，默认拒绝
- 宿主窗口（main / quick / clipboard / quick-note / timer / script-runner / system-info）按宿主 ACL 授权；插件窗口只授权 **白名单中的能力桥命令**
- 因此插件窗口**调不到** `grant_plugin`（否则可自我授权）、`market_install`、`set_config`、
  `run_feature` 等 —— 无需任何运行时判断
- 插件资源经 `plugin://` 协议读取，**路径规范化 + 目录白名单 + 当前窗口 label 校验**，防穿越与跨插件读取
- 每个插件使用独立 WebView2 数据目录，插件间 `localStorage` / IndexedDB 不共享；目录位于 `%LOCALAPPDATA%\app.kitova.desktop\plugin-webview-data\<插件ID>`，旧 Roaming 目录启动时自动安全迁移
- CSP（已收紧）：宿主窗口 `script-src 'self'`（仅构建产物）；插件页面经 `plugin://` 响应头注入独立 CSP（`script-src 'self' 'unsafe-inline'`，支持简单内联脚本模式，`connect-src` 放行 Tauri IPC）

**第二层 · 运行时 Manifest 校验**（`PluginContext::require`）

- 插件是**运行时**从市场安装的，编译期的 ACL 无法表达「这个插件声明了什么」，
  所以能力桥内部还要按插件 manifest 的 `permissions` 二次校验
- `storage_load/save` 按窗口 label（`plugin-{id}`）推导身份，**只能访问自己的存储**；
  Windows 落盘使用当前用户 DPAPI 加密，旧版明文文件读取后会自动迁移
- 通过某个 Feature 启动插件时，`PluginContext::require` 还会额外校验该 Feature 的 `permissions` 范围
- 未授权插件的窗口根本打不开（`open_plugin` 有授权门禁），且撤销授权会关窗 + 注销热键

一致性由 `src/acl.rs` 的一致性测试守着：命令清单（`commands.txt`）、`generate_handler!`、
各窗口 capability 不一致会直接让 `cargo test` 失败；放宽插件能力白名单也会失败。

### 已知限制 / 路线图

- [x] ~~插件权限声明~~（manifest 声明 → 面板授权 → 宿主命令强校验）
- [x] ~~本地插件市场~~（清单获取 + 下载安装 + SHA-256 校验）
- [x] ~~输入面板~~（Alt+Space 唤起的快速启动器）
- [x] ~~开发者模式热重载~~（目录监控自动刷新）
- [x] ~~sidecar 原生插件协议~~（JSON-RPC over stdio，语言无关）
- [x] ~~面板热键配置化~~（设置页可视化录入 + 逐项注册状态展示）
- [x] ~~动态 ACL~~（插件窗口剥离敏感能力，剪贴板/通知经能力桥强制校验）
- [x] ~~自定义命令纳入 ACL~~（`AppManifest::commands` + `commands.txt` 单一来源；
      此前 22 个自定义命令对所有窗口开放，其中 15 个无任何校验 —— 现已按窗口隔离，
      并由 `src/acl.rs` 的一致性测试守住「插件窗口白名单」）
- [x] ~~CSP 收紧~~（宿主 self-only + 插件页响应头 CSP）
- [ ] macOS / Linux 适配验证（热键修饰键命名差异）
- [ ] 线上插件市场、安装回滚、下载进度 / 取消与签名信任链（见
      [docs/modules/plugin-market.md](docs/modules/plugin-market.md)）
- [ ] 插件签名与来源信任链（市场 HTTPS + SHA-256 已就位，缺代码签名）

## 许可

本项目为**私有专有软件**，版权所有 © 2026 jdm，保留所有权利。

未经著作权人事先书面许可，不得复制、分发、修改、反向工程或用于商业用途。
完整条款见 [LICENSE](LICENSE)。

> 后续若决定开源，将把 `LICENSE` 整体替换为相应开源许可证（如 MIT / Apache-2.0），
> 并同步更新本章节。
