# Kitova 快速上手

面向第一次跑起本项目的开发者。目标是：**10 分钟内看到界面**。

---

## 1. 这是什么

Kitova 是一个 **Tauri 2 插件化工具框架**：

- **Rust 宿主** 负责插件管理、权限校验、系统能力（剪贴板 / 通知 / 热键 / 原生进程）
- **Vue 3 壳** 提供主面板、插件市场、设置页、快速启动器
- **Web 插件** 是纯 HTML/JS，跑在独立 WebView 窗口里（崩溃隔离）

定位是「uTools 式」的常驻效率工具：托盘常驻 + 全局热键唤起 + 插件扩展。

---

## 2. 前置条件

| 依赖           | 版本要求               | 说明                   |
| -------------- | ---------------------- | ---------------------- |
| Node.js        | 20.19+ / 22.13+ / 24+  | 前端构建与工具链       |
| pnpm           | 11.17+                 | 包管理器               |
| Rust           | 1.88+                  | 宿主编译               |
| VS Build Tools | 含「C++ 生成工具」组件 | Windows 编译 MSVC 目标 |
| WebView2       | Win10/11 自带          | 运行时                 |

验证环境：

```powershell
node --version
pnpm --version
cargo --version
```

包管理器统一用 **pnpm**。esbuild 的 postinstall 已在 `pnpm-workspace.yaml` 的 `allowBuilds` 里显式放行，
其余依赖的构建脚本一律拒绝（未放行的会让 install 直接失败，需要时手动加白名单）。

---

## 3. 目录结构

```
Kitova/
├─ src/                     Vue 3 前端
│   ├─ api/                 宿主命令封装（唯一出现 invoke 的地方）
│   ├─ types/               与 Rust 结构体对应的类型 + 事件声明
│   ├─ composables/         可复用组合式函数
│   ├─ App.vue              主壳：五页导航 + 独立窗口 hash 分流
│   ├─ WorkbenchView.vue    工作台首页
│   ├─ PluginsView.vue      插件管理
│   ├─ ToolboxView.vue      工具库
│   ├─ MarketView.vue       本地插件市场
│   ├─ SettingsView.vue     设置
│   ├─ PluginHostView.vue   Host Chrome 插件外壳
│   └─ QuickLauncher.vue    全局输入面板（#/quick）
├─ src-tauri/               Rust 宿主
│   ├─ src/
│   │   ├─ lib.rs           组装：state / 命令 / 协议 / 服务
│   │   ├─ core/            领域层（权限 / 插件模型，无 tauri 依赖）
│   │   ├─ capability/      能力层（唯一鉴权入口）
│   │   ├─ service/         后台服务（生命周期 + 剪贴板监听 + 热键）
│   │   ├─ process/         进程 / 任务管理（Process + TaskManager + sidecar）
│   │   ├─ registry/        插件注册表缓存
│   │   ├─ bridge.rs        插件能力命令（薄转发）
│   │   ├─ plugin_manager.rs 插件生命周期 / 授权 / 热重载 / plugin:// 协议
│   │   ├─ plugin_window.rs 插件窗口 / Feature 路由
│   │   ├─ feature_scope.rs 功能级权限作用域
│   │   ├─ market.rs        插件市场
│   │   ├─ native.rs        原生 sidecar 生命周期
│   │   ├─ launcher.rs      开始菜单 / AppsFolder / 手动应用索引与启动
│   │   ├─ bus.rs           事件总线
│   │   └─ tray.rs          托盘 + 开机自启
│   ├─ capabilities/        Tauri ACL 配置
│   └─ tauri.conf.json      应用配置
├─ plugin-sdk/              插件开发 SDK（schema + 示例 + 示例市场）
├─ scripts/                 辅助脚本（图标 / 打包示例市场 / MSVC 环境）
├─ docs/                    架构与上手文档
└─ dist/                    前端构建产物（每次 build 会清空，勿放东西）
```

---

## 4. 运行与构建

### 4.1 开发模式（推荐）

```powershell
cd D:\00Development\01MyProject\02projects\tools\Kitova
pnpm install          # 首次需要；已有 node_modules 可跳过
pnpm run tauri dev
```

- 前端 Vite 起在 `http://localhost:1420`
- Rust 侧首次编译约 **5~15 分钟**，之后增量秒级
- 改 Vue 代码 → 窗口内热更新；改 Rust 代码 → 自动重编译并重启

### 4.2 直接运行 exe

> ⚠️ `src-tauri\target\debug\kitova.exe` 默认是 **dev 构建**，前端从 `http://localhost:1420` 加载，
> **必须先跑着 Vite**，否则窗口是空白页（Tauri 用 `dev = !custom-protocol` 判定资源来源）。

想得到「不依赖 Vite、双击即用」的 debug 版：

```powershell
cargo build --features custom-protocol
# 产物：src-tauri\target\debug\kitova.exe
```

正式发布版（前端已内嵌）用 `pnpm run tauri build`（见 4.3），它自动带该 feature。

### 4.3 看资源占用（开发构建专属）

窗口底部有一条 **DEV 状态栏**（只在 `pnpm run tauri dev` / debug 构建里出现）：
左边是绿点 + `DEV` 标签，右边是 CPU / 内存 / 进程数 / 线程 / 句柄 / 运行时长。

点一下展开明细：CPU 与内存各一条 60s 趋势图，外加**逐进程**的内存与 CPU 表格
（宿主进程排第一，其余按内存降序 —— 那些 `msedgewebview2.exe` 是插件的 WebView 实例，
一个插件窗口一个，占内存是正常的）。

口径：只统计 **Kitova 自身进程树**（宿主 + WebView2 子进程）；Vite 与 cargo 由终端启动，
不是它的子进程，不在统计内。发布构建里这条状态栏与采集代码都不存在。

### 4.4 打包发布

```powershell
pnpm run tauri build
```

产物（标准 Tauri 目录，**不在 dist/**）：

| 产物         | 路径                                                                  |
| ------------ | --------------------------------------------------------------------- |
| 便携版单文件 | `src-tauri\target\release\kitova.exe`                                 |
| NSIS 安装包  | `src-tauri\target\release\bundle\nsis\Kitova_<version>_x64-setup.exe` |

> 卸载器默认勾选 **Keep application settings and data**；保持勾选会保留配置、插件与历史，取消勾选才会删除数据。

---

## 5. 第一次使用

启动后会看到：

1. **托盘图标**（右下角）
   - 左键单击 → 唤出主面板
   - 右键 → 打开主面板 / 输入面板 / 开机自启 / 退出
   - 主窗口点「×」是**隐藏到托盘**，不是退出
2. **主面板** → 左侧导航五个页面：工作台 / 插件 / 工具库 / 插件市场 / 设置
   - 默认首页是「工作台」：最近使用、全部工具和已隐藏窗口唤回
   - 插件 / 工具库 / 市场使用「左侧筛选 + 右侧内容」；工作台与设置按各自任务布局
   - 轨道底部：主题切换（浅色 → 深色 → 跟随系统）与版本号
   - 窗口**没有系统标题栏**（自绘）：顶部 36px 那条可以拖动、双击最大化；
     右上角是最小化 / 最大化 / ✕，其中 **✕ 是隐藏到托盘**（程序继续运行，从托盘再唤出）
   - 「设置 → 外观主题」里还有「界面字号」：小 / 中 / 大（只放大文字与图标，布局不变）
   - 「插件」页里会看到一个带 **「系统」** 标签的「系统工具」——宿主自带的能力就归属它
     （免授权、不可撤销，只能「打开」看说明）
3. **全局热键**（可在设置页改）
   - `Ctrl+Alt+Shift+Space` 显隐主窗口
   - 默认 `Alt+Space` 唤起快速启动器
   - `Ctrl+Alt+N` 显隐速记，`Ctrl+Alt+T` 打开计时器，`Ctrl+Alt+R` 打开脚本运行
   - 同页「功能快捷键」可给任意功能（动作或独立窗口）单独配一个键：
     点输入框按组合键即生效，与上面两条撞了会被拒绝并说明被谁占着

### 工具箱怎么用

「工具箱」里显示的是**你放进工具箱的功能** —— 来源只有插件：宿主自带的能力归「系统工具」
（系统插件，排在最前），其余按插件名分组。按类型分三类：

| 类型 | 能做什么                                   |
| ---- | ------------------------------------------ |
| 动作 | 点「执行」立即生效（如置顶 / 隐藏窗口）    |
| 模块 | 点「打开」在独立窗口中打开完整界面         |
| 组件 | ⏸ 暂不可用（原本「加入看板」，看板已移除） |

三类都能用搜索框找（支持空格分词，如「剪贴 历史」）；左侧「来源」里可以只看系统工具。

**想少看几个功能**：到「插件」页，点某个插件那一行的「功能」（如 `系统工具 8/8`），
在弹出的列表里逐项开关。关掉的功能不再出现在工具箱，页脚会提示还剩几个没启用；
想恢复就去插件页把那一项重新打开。

> 工具箱里只会出现**已授权并启用**的插件所提供的功能。装了但没授权的插件，
> 功能一个都不会列出来（页脚会提示「N 个功能来自未授权的插件」）——
> 去「插件」页点「授权并启用」后它们就会出现。

> 内置的「置顶窗口 / 隐藏窗口」作用于**你最近用过的那个外部窗口**，
> 不是 Kitova 自己 —— 所以先点一下目标窗口（比如记事本），再回来点执行。

### 安装一个插件

1. 主面板「插件」页点「📂 打开目录」，会打开 `%APPDATA%\app.kitova.desktop\plugins\`
2. 把 `plugin-sdk\examples\hello-plugin\` 整个文件夹复制进去
3. 回到面板点页头的「🔄」刷新
4. 该行点「授权并启用」

> 目录名必须等于 `plugin.json` 里的 `id`，否则会被跳过（宿主日志会提示）。

装好后，以插件显示名命名的打开动作会自动出现在工具箱（没声明 `features` 的插件由宿主补；
声明了 `features` 的插件则按声明来），想要更细的开关就到「插件」页点它的「功能」。

当前本地开发市场上架 JSON 工具、图片工具箱、文件工具箱、API 工作台与 Flutter 调试工作台；二维码、文本工具等源码可以用于开发或手动安装，
但不会因为目录存在而自动出现在市场中。维护规则见
[插件市场](modules/plugin-market.md)。

### 插件数据位置

```
%APPDATA%\app.kitova.desktop\
├─ market\            本地开发市场清单与当前引用包
├─ plugins\           插件目录（每个子目录含 plugin.json）
├─ system-plugins\    系统插件目录（宿主自带，启动时自动写入/恢复，别手动改）
│  └─ system\         即「系统工具」：置顶 / 隐藏窗口、剪贴板历史…
├─ plugin-auth.json   授权记录（系统插件不在此列 —— 它免授权）
├─ plugin-state.json  插件级禁用状态
├─ toolbox.json       工具箱开关：被移出工具箱的功能（缺省全开）
├─ config.json        热键等配置
├─ plugin-storage\    插件私有 KV 存储（按插件 ID 隔离）
├─ clipboard-history.json
├─ quick-notes.json
├─ timer-schedule.json
├─ launcher-apps.json
└─ launcher.json
```

市场目前只维护本地开发源；仓库维护入口是
`plugin-sdk/market/index.json`，完整流程见
[插件市场](modules/plugin-market.md)。

### 开发插件：别在 appdata 里写

宿主默认只扫描上面那个 `plugins\`，所以「开发插件」如果直接在里面做，源码就住在
`%APPDATA%` 里、与仓库脱钩。用环境变量把开发目录也纳进来：

```powershell
$env:KITOVA_PLUGIN_DIR = "D:\code\my-plugins"
pnpm run tauri dev
```

- 与已安装目录**一起扫描**（不是替换），同样需要授权才能用
- 同名插件**开发目录优先**，可用本地版本覆盖已装版本
- 目录名**不必**等于插件 ID（仓库目录名通常是给人看的）
- 也在文件监控范围内：**保存即生效**，宿主自动重扫 + 重注册热键 + 刷新界面
- 界面上带「开发中」标签，「插件」页左侧有对应分类

仓库自带的 `plugin-sdk/examples/dev-plugin/` 就是给这个用途的示例：

```powershell
$env:KITOVA_PLUGIN_DIR = "$PWD\plugin-sdk\examples"
```

> 插件开发的完整说明见 **`plugin-sdk/README.md`**（清单字段、宿主 API、权限模型、
> `features` 声明、调试手段）。

---

## 6. 常用命令速查

| 命令                      | 用途                                                            |
| ------------------------- | --------------------------------------------------------------- |
| `pnpm run tauri dev`      | 开发模式                                                        |
| `pnpm run check`          | **提交前必跑**：typecheck + eslint + prettier + fmt/clippy/test |
| `pnpm run check:frontend` | 仅前端：`vue-tsc` + `eslint` + `prettier --check`               |
| `pnpm run check:rust`     | 仅 Rust：`cargo fmt --check` + `clippy -D warnings` + `test`    |
| `pnpm run check:versions` | 应用 / 插件 / 市场索引版本与 ZIP 哈希                           |
| `pnpm run typecheck`      | 前端类型检查                                                    |
| `pnpm run lint`           | ESLint（`pnpm run lint:fix` 自动修复）                          |
| `pnpm run format`         | Prettier 写入                                                   |
| `cargo test`              | Rust 单元测试                                                   |
| `cargo fmt`               | Rust 格式化                                                     |

> `pnpm run check:rust` 以 `clippy -D warnings` 为硬门禁，**任何告警都会失败**。

---

## 7. 常见问题

### 热键 `Alt+Space` 注册失败

被其他程序占用（例如 uTools）。**不影响其他热键**，宿主日志会提示；到「设置」页换个组合即可。

### 插件不显示

- 目录名必须等于 `plugin.json` 的 `id`
- 目录下必须有 `plugin.json`
- 清单解析失败会在宿主 stderr 打印 `[Kitova] 插件清单解析失败 …`

### 改了插件但没生效

宿主有目录监控（热重载）：增删改会自动重扫 + 重注册热键 + 通知前端刷新。若没反应，点面板的「刷新插件列表」。

### `dist/` 里的东西没了

`dist/` 是 Vite 前端构建输出，`pnpm run build` 会**清空**它。发布产物在 `src-tauri\target\release\`。

### 编译报 MSVC / link.exe 找不到

沙盒或精简环境下系统环境变量可能被剥离，先执行：

```bash
source scripts/msvc_env.sh
```

### 首次 `cargo build` 很慢

正常，Rust 要编译 tauri 全家桶。之后增量编译是秒级。`src-tauri/target/` 是编译缓存（已被 gitignore），删掉会重新变慢。

---

## 8. 相关文档

| 文档                                     | 内容                                            |
| ---------------------------------------- | ----------------------------------------------- |
| [README.md](../README.md)                | 功能总览、内置能力、权限模型、插件开发规范      |
| [CONTRIBUTING.md](../CONTRIBUTING.md)    | 代码规范、提交规范、新增命令/插件步骤、安全红线 |
| [ARCHITECTURE.md](./ARCHITECTURE.md)     | 分层架构、关键抽象、演进阶段                    |
| [modules/README.md](./modules/README.md) | 全部功能模块文档索引                            |
| [CHANGELOG.md](../CHANGELOG.md)          | 变更记录                                        |
