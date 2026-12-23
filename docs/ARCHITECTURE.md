# Kitova 架构设计

> 本文是框架的权威设计文档。改动分层、抽象或跨语言契约前，请先更新本文。

## 1. 产品定位

**两者兼有**：既做 uTools 式"全局唤起 + 关键字 + 内联结果"，也做"一插件一窗口"的复杂工具。

优先级是**自用为主**——先把宿主能提供的能力做厚，再考虑生态。

## 2. 目标功能（框架必须支撑的）

| 功能        | 形态                               | 依赖的框架能力                                    |
| ----------- | ---------------------------------- | ------------------------------------------------- |
| 剪贴板监控  | 后台常驻，无窗口                   | 后台服务 + 事件推送 + `clipboard:watch`           |
| 窗口置顶    | 宿主内置模块（并暴露能力给插件）   | 原生窗口能力 + 热键动作注册表 + 状态持久化        |
| Python 脚本 | 宿主内置"脚本运行器"（并暴露能力） | 通用进程管理 + stdout/stderr 流式回传 + `process` |
| Node 脚本   | 同上                               | 同上                                              |
| 结果型插件  | 启动器内联返回结果                 | 无头插件运行时 + 关键字注册 + 结果协议            |

## 3. 分层架构

```
┌────────────────────────────────────────────────────────┐
│ commands/     命令层（薄）：Tauri #[command]，只做参数校验与转发 │
├────────────────────────────────────────────────────────┤
│ capability/   能力层：统一 trait + 权限门禁（唯一鉴权入口）      │
│   storage / clipboard / notification                    │
├────────────────────────────────────────────────────────┤
│ service/      服务层：后台常驻，不依赖窗口                     │
│   hotkey（clipboard_watch / scheduler 预留）             │
├────────────────────────────────────────────────────────┤
│ bus.rs        事件总线：类型化事件 + 统一广播                   │
├────────────────────────────────────────────────────────┤
│ core/         领域层：纯逻辑，无 Tauri 依赖，可单测              │
│   plugin / permission / feature                          │
├────────────────────────────────────────────────────────┤
│ registry/ store/ protocol/ market/ tray/    基础设施      │
└────────────────────────────────────────────────────────┘
```

### 3.1 依赖规则（改写自 2026-09 审查）

早期本文写的是「上层可依赖下层，下层**不得**反向依赖」。这条**严格分层**在实践中
无法成立：本项目刻意不抽 `commands/` 层（§6 有说明），命令就写在它服务的模块里，
于是 `market.rs` 里出现 `hotkey::register_all`、`native.rs` 里出现 `PluginContext`
这类「基础设施指向服务层」的边。用「严格分层」去衡量它们只会得到一堆假阳性。

**现在就按这两条判定** —— 它们是业界通行做法（Acyclic Dependencies Principle，
Martin 的 _Agile Software Development_；以及 hexagonal / clean architecture 的叶子原则）：

| 规则                                 | 含义                                                            | 检查方式                       |
| ------------------------------------ | --------------------------------------------------------------- | ------------------------------ |
| **① 依赖图必须无环**                 | 任一模块沿依赖边都走不回自己（命令层边可以指向任何方向）        | `python scripts/check_deps.py` |
| **② `core/` 与 `store/` 必须是叶子** | 不引用 `tauri`（`core/`）也不引用任何上层业务模块，可纯逻辑单测 | 同上                           |

> Rust 允许 crate 内部循环引用，**编译器不会报错** —— 所以必须显式检查。
> 2026-09 审查发现当时存在一个 **7 模块强连通分量**
> （`plugin_manager` / `registry` / `dashboard` / `system_plugin` / `native` /
> `market` / `service::hotkey` 互相可达；其中 `dashboard` 已于 2026-10 随看板移除）。
> 已通过下面三项重构消除，现在依赖图无环：
>
> 1. 抽 `store/`（`config.rs` + `toolbox.rs`）—— 用户状态不再寄生在
>    `market.rs` / 看板偏好文件里，解掉 `market ↔ hotkey` 与 `registry ↔ prefs`
> 2. 扫描与授权记录下沉到 `registry/scan.rs` + `registry/auth.rs` ——
>    解掉 `registry ↔ plugin_manager`
> 3. 抽 `plugin_window.rs` + 把 `is_authorized` 下沉 `core/` ——
>    解掉 `plugin_manager ↔ hotkey`、`capability / 看板模块 → plugin_manager`
>
> `scripts/check_deps.py` 会检查无环与叶子规则（违反则退出码 1），
> 加 `-v` 还会打印完整依赖图，便于人工确认。

### 3.2 当前依赖图（自下而上）

```
叶子
  core / bus / dev_metrics / feature_scope / process / shutdown / store

只依赖叶子或底层模块
  registry      ──→ core, store, system_plugin
  system_plugin ──→ core
  platform      ──→ shutdown
  launcher      ──→ store
  quick_note    ──→ store
  timer         ──→ bus, shutdown, store
  script_runner ──→ process
  system_info   ──→ （无项目内依赖）
  native        ──→ capability, core, process, registry, store
  capability    ──→ core, feature_scope, registry, store
  launcher_provider ──→ capability, core, feature_scope, native, registry, store,
                    webview_navigation, webview_profile
  plugin_window ──→ core, dynamic_features, feature_scope, launcher_provider, native,
                    registry, store, webview_navigation, webview_profile

业务与组装
  service       ──→ bus, core, platform, plugin_window, registry, store,
                    system_plugin, toolbox
  toolbox       ──→ bus, core, platform, plugin_window, quick_note, registry,
                    script_runner, store, system_info, system_plugin, timer
  plugin_manager ─→ bus, capability, core, native, plugin_window, registry, service,
                    shutdown, store
  market        ──→ bus, core, plugin_window, registry, service, store, system_plugin
  tray          ──→ service
  bridge        ──→ capability
  lib.rs        ──→ 全部（组装，不承载逻辑）
```

> `market → service` 与 `plugin_manager → service` 是**允许的**：安装 / 授权后必须
> 重注册热键，这是真实的业务依赖，且 `service` 不会反向依赖它们（见 §3.1 规则①）。
> 例外是 `service → toolbox`：功能快捷键的回调要执行功能，走的是与工具箱「执行」
> 按钮同一条 `toolbox::run::run`。方向仍是一条单向边（toolbox 不依赖 service），不是环。

## 4. 关键抽象

### 4.1 权限模型

#### 两层结构（框架边界）

**必须先理解哪一层挡什么**，否则很容易写出「以为被挡住了、其实没有」的命令：

| 层     | 机制                               | 覆盖范围                                                                                                                                                                       | 生效时机         |
| ------ | ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------- |
| 第一层 | Tauri ACL（`capabilities/*.json`） | **全部 IPC 入口**：Tauri 核心命令 + 官方插件命令 + **本项目登记的自定义命令**                                                                                                  | 编译期静态       |
| 第二层 | `PluginContext::require`（本项目） | 能力桥命令（`storage_*` / `clipboard_*` / `quick_input_take` / `launcher_register_provider` / `launcher_query_response` / `notify` / `native_call`）的**插件侧** Manifest 校验 | 运行时按清单校验 |

为什么会是两层 —— 三个已被官方文档确认的事实：

1. capability 是 `src-tauri/capabilities/` 下的 **build-time JSON/TOML**，
   安全边界按**窗口 label**（非 title）绑定 → **编译期静态**
2. 通过 `Builder::invoke_handler`（即 `generate_handler!`）注册的自定义命令
   **默认对所有窗口与 webview 开放**，不受 capability 管辖
3. 因此本项目在 `build.rs` 里用 `AppManifest::commands(commands.txt)` 把它们
   **纳入 ACL** —— 之后每个命令得到 `allow-<命令>` / `deny-<命令>` 权限，
   且**没有 default 权限集**（零隐式放行）：窗口必须在自己的 capability 里
   显式列出才调得到，否则运行时被拒

> 第 3 点是 2026-09 审查后补上的。在此之前 23 个自定义命令对所有窗口开放，
> 15 个命令（`grant_plugin` / `market_install` / `set_config` / `run_feature` …）
> 既无 `require()` 又无 label 门禁 —— `plugin-*` 窗口可以
> `invoke("grant_plugin", {id: "<自己>"})` **自我授权**，绕过整套权限系统。

**授权划分**（`capabilities/`）：

| capability      | 覆盖窗口                                                                                  | 自定义命令授权                                                                                                                                                                                                                                                    |
| --------------- | ----------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `default.json`  | `main` / `quick` / `clipboard` / `quick-note` / `timer` / `script-runner` / `system-info` | 按宿主窗口 ACL 授予；敏感入口还应校验具体 label                                                                                                                                                                                                                   |
| `plugin.json`   | `plugin-*`                                                                                | **仅能力桥白名单**：`storage_load` `storage_save` `clipboard_read` `clipboard_write` `quick_input_take` `launcher_register_provider` `launcher_unregister_provider` `launcher_page_ready` `launcher_query_response` `launcher_query_error` `notify` `native_call` |
| `launcher.json` | `quick`                                                                                   | 额外授予 `launcher_query`、`launcher_activate_result`、`launcher_clear`；普通插件无权发起查询或激活其他 provider 的结果。                                                                                                                                         |

`quick` 故意同时匹配基础宿主 ACL 和面板专用 ACL。后者只增加实时查询、清空和结果激活三个消费者命令，插件侧不获得它们；面板只渲染 provider 返回的文本，不加载插件页面。provider 结果不是工具库项目，不落入系统应用索引、固定项或最近记录。参见[实时结果协议](PLUGIN_LAUNCHER_RESULTS.md)。

> 二维码插件不占用专用 capability：它的文件对话框、历史、编码/解码都在自己的
> Rust sidecar 内完成，只通过 `native_call` 一条能力桥进入；宿主窗口也不会加载它的页面。

> **历史注记（2026-10 看板移除前的教训）**：看板曾经是一个独立 `dashboard` 窗口，
> 卡片内嵌插件 `plugin://` 页面的 iframe；而 iframe 与宿主窗口共享同一条 IPC 通道，
> iframe 里的插件代码会以 `dashboard` 身份通过第一层 ACL。于是给看板多授一条命令，
> 就等于把这条命令递给所有插件代码（`grant_plugin` 可自我授权），当时只能把看板的
> 授权收敛到「看板前端真的会调」的命令。看板整体移除后这条收窄规则随之消失，
> 但它换来的结论留下：**任何承载插件页面的宿主窗口，其 capability 都必须按最小集授予**
> —— 宿主渲染插件内容这件事本身就会把权限外溢给插件。

> 插件窗口**调不到** `grant_plugin` / `revoke_plugin` / `market_install` /
> `set_config` 等宿主命令 ——
> 这是编译期 ACL 就挡住的，不依赖任何运行时判断。

**三个操作约束**（全部由 `src/acl.rs` 的测试守着）：

1. 命令清单的**单一来源**是 `src-tauri/commands.txt`
2. 加 / 删命令要同步三处：`commands.txt`、`lib.rs` 的 `generate_handler!`、
   `capabilities/` 里的授权列表
3. 权限是**自动生成**的：`src-tauri/permissions/autogenerated/*.toml`
   （已 gitignore，由 `build.rs` 生成，并清除已过期的命令权限）

> ⚠️ **两种失败模式要分清**：
>
> - **权限名写错**（拼写 / 漏了 `-`）→ **编译期失败**。`tauri-build` 会校验
>   capability 里的每个标识符，报错信息直接列出全部合法权限名
>   （`Permission allow-xxx not found, expected one of allow-clipboard-read, ...`）
> - **权限名正确但漏授权** → **运行时失败**，前端报
>   `Command 'xxx' not allowed by ACL`，**不是编译错误**
>
> 所以真正难查的是后者：命令加进了 `commands.txt`，却忘了在某个 capability 里授权。
> `src/acl.rs` 的一致性测试就是为了拦住它，并且**故意放宽插件能力会直接让测试失败**。

> ⚠️ capability 是**并集合并**的（官方文档：覆盖同一窗口的多个 capability
> "effectively merge the security boundaries and permissions"）。
> 一条 `windows: ["*"]` 就能把插件窗口的权限重新撑满 ——
> `no_capability_uses_wildcard_windows` 专门禁止它。

> **第二层为什么仍然必要**：插件是**运行时**从市场安装的，
> 「这个插件声明了 `clipboard:read` 吗」只有运行时才能回答 ——
> 编译期的 ACL 无法表达。所以插件可进入能力桥，
> 但每个命令内部还会按 manifest 声明二次校验（授权判定见下）。
> 两层各挡一件事，不可互相替代。

#### 权限清单与判定

权限字符串同时出现在插件清单与授权记录中，因此必须可序列化；内部用**枚举**收口，杜绝魔法字符串。

- **细粒度**：`clipboard:read` / `clipboard:write`
- **兼容旧清单**：`clipboard` 自动展开为 read + write
- 授权判定：`granted ⊇ permissions`，两侧都会做兼容展开（老授权记录不会失效）

| 权限               | 控制范围                                  | 校验点                                                   |
| ------------------ | ----------------------------------------- | -------------------------------------------------------- |
| `storage`          | 插件私有 KV 存储                          | `storage_*` 命令                                         |
| `clipboard:read`   | 读取剪贴板                                | `clipboard_read`                                         |
| `clipboard:write`  | 写入剪贴板                                | `clipboard_write`                                        |
| `launcher:provide` | 注册已打开插件为快捷面板实时结果 provider | `launcher_register_provider` / `launcher_query_response` |
| `quick-input:read` | 读取快捷面板交给当前功能的一次性输入      | `quick_input_take`                                       |
| `notification`     | 发送系统通知                              | `notify`                                                 |
| `hotkey`           | 注册全局热键                              | 热键注册服务                                             |
| `native`           | 启动插件自带 sidecar 子进程               | `native_call`                                            |

`Permission::ALL` **只收录宿主真正会 `require` 校验的权限**。未实现的
`window` / `clipboard:watch` / `process` 保留枚举变体（老授权记录与老清单里有这些
字符串，删掉会让整条记录反序列化失败），但不在 `ALL` 中、不进 SDK schema、
不可用于新清单 —— 避免出现「用户以为授权了、实际没人校验」的幽灵权限。

> `window` 是 2026-09 审查从 `ALL` 里移出的：它此前被列在可用清单里，
> 但全代码库**没有任何 `require(Permission::Window)`** ——
> 与本原则直接冲突。现在它按 `clipboard:watch` 的同一套办法处理。

### 4.2 能力（`capability/`）

统一门禁：**先鉴权，再执行**。所有插件可调用的能力入口都必须经过 `PluginContext`：

```rust
let ctx = PluginContext::from_window(&app, &window)?; // 从窗口 label 推导身份
ctx.require(Permission::ClipboardRead)?;              // 存在 → 已授权 → 有权限
capability::clipboard::read(&ctx)                     // 才执行实际操作
```

`bridge.rs` 只是薄转发层，不含业务逻辑。鉴权只有一处实现，新增能力时不会漏掉校验。
能力只关心"能不能做"，不关心"谁在问"——插件身份统一由窗口 label 推导。

从工具箱启动某个 Feature 时，`feature_scope` 会记录该窗口当前激活的功能；
`PluginContext::require` 在插件级权限之外还会校验 `Feature.permissions`。从插件页
直接打开完整插件时没有 Feature 范围，仍按插件级权限运行。

### 4.3 服务（`service/`）

后台常驻任务，生命周期与窗口无关，由宿主在 `setup` 中启动、退出时停止。

- 启动失败**不得**影响宿主启动（记录日志，降级运行）
- 服务产生的数据通过**事件总线**推送给插件与 UI

### 4.4 事件总线（`bus.rs`）

- 事件名与 payload 类型集中定义，禁止裸字符串 `emit("xxx")`
- 前端在 `src/types/events.ts` 有对应声明
- 当前事件：`plugins-changed`、`toolbox-changed`、`timer://finished`、`autostart-changed`、
  `main-page-requested`；
  `task-output` 已声明接口，但脚本运行器当前通过命令结果返回输出，尚未接事件流。

### 4.5 进程与任务（`process/`）

`native.rs` 原先把"进程启动 + JSON-RPC 协议 + 生命周期"揉在一起。已拆为三层（`process/`）：

| 概念          | 职责                                                          |
| ------------- | ------------------------------------------------------------- |
| `Process`     | 低层：spawn / stdio / 逐行读取 / 退出检测 / 杀掉              |
| `TaskManager` | 上层：命名任务 start / stop / restart、退出时全量回收         |
| `Sidecar`     | `Process` 的特例：JSON-RPC 2.0 行协议（`process/sidecar.rs`） |

`native.rs` 现在只剩：安全校验 + 按插件生命周期回收 + `native_call` 命令。
脚本运行器与插件 sidecar 共用 `Process`。

## 5. 插件注册表（`registry/`）

**问题（已修复）**：此前每条桥接命令都 `scan_plugins()` 读一遍磁盘（`read_dir` + 逐个读 `plugin.json`），
`storage_save`、`clipboard_write` 都在其列。

**实现**：进程内 `RwLock<HashMap<插件ID, PluginMeta>>` 注册表。

- 启动时扫描一次
- 文件监控（热重载）触发时重建
- 授权变更时只更新 `granted`，不重扫
- 所有读取路径改为走注册表（命令层 / 能力桥 / 热键 / sidecar）

## 6. 目录规划

`✅` = 已实现，`⬜` = 规划中。

```
src-tauri/src/
├─ main.rs              入口（调用 lib::run）
├─ lib.rs               组装：注册 state / 命令 / 协议 / 服务
├─ core/            ✅  领域层（**叶子**：无 tauri 依赖，可单测）
│   ├─ plugin.rs        清单 / 元信息 / 身份与授权判定
│   ├─ feature.rs       Action / Widget / Module 三层功能模型
│   └─ permission.rs    权限枚举与兼容展开
├─ store/           ✅  用户状态存储（**叶子**：只有数据 + 文件读写）
│   ├─ config.rs        config.json（市场源、面板热键、功能快捷键）
│   ├─ plugin_state.rs  plugin-state.json（插件级禁用状态）
│   └─ toolbox.rs       toolbox.json（哪些功能被移出工具箱）
├─ registry/        ✅  插件注册表（缓存 + 扫描 + 授权记录）
│   ├─ mod.rs           缓存本体 + plugin_dir / with_meta 访问器
│   ├─ scan.rs          插件根目录 / 清单解析 / 系统插件身份校验
│   └─ auth.rs          plugin-auth.json 读写
├─ platform/        ✅  平台能力（Windows 实现 + 非 Windows 空桩）
│   ├─ win32.rs         外部窗口跟踪 / 置顶 / 隐藏 / 唤回 / DWM 描边
│   └─ glow.rs          置顶窗口的外发光覆盖层（分层窗 + UpdateLayeredWindow；
│                       普通窗口画在窗外，最大化窗口画在窗内）
├─ toolbox/         ✅  工具箱（功能目录 + 开关 + 执行；看板移除后由它承接）
│   ├─ mod.rs           模块装配（FeatureRef 等共享类型）
│   ├─ builtin.rs       宿主工具 ID 常量
│   ├─ host_tools.rs    宿主工具 ID → 执行的单一注册表
│   ├─ clipboard_window.rs 剪贴板历史窗口生命周期
│   ├─ catalog.rs       工具箱目录（汇总插件功能 + 启用状态）
│   ├─ prefs.rs         工具箱开关命令（数据在 store/toolbox.rs）
│   ├─ hidden.rs        「已隐藏的窗口」记录（hidden-windows.json，唤回的唯一入口）
│   └─ run.rs           功能执行（Feature 路由 / 宿主注册表 / 插件窗口）
├─ capability/      ✅  能力层（唯一鉴权入口）
│   ├─ mod.rs           PluginContext：身份推导 + Feature 范围 + 统一门禁 require()
│   ├─ storage.rs       插件私有 KV 存储
│   ├─ clipboard.rs     剪贴板读写
│   └─ notification.rs  系统通知
├─ bridge.rs        ✅  插件能力命令（薄层，仅转发到 capability）
├─ quick_input.rs   ✅  快捷面板粘贴内容的一次性内存交接区与宿主命令
├─ plugin_manager.rs ✅ plugin:// 协议、目录热重载、授权、启用/停用与卸载
├─ plugin_window.rs ✅  插件窗口 / Feature 路由 / 窗口生命周期 / 主线程守卫
├─ feature_scope.rs ✅  每个插件窗口当前激活的 Feature（最小权限范围）
├─ system_plugin.rs ✅  系统插件（宿主自带能力的归属插件，见 system-plugin/plugin.json）
├─ market.rs        ✅  本地插件市场（清单权限名 / API 版本 / SHA-256 校验）
├─ launcher.rs      ✅  开始菜单 / AppsFolder / 手动应用索引、启动与固定状态
├─ native.rs        ✅  插件原生 sidecar 生命周期（进程层在 process/）
├─ bus.rs           ✅  事件总线（类型化事件 + 统一 emit）
├─ service/         ✅  后台服务（Service trait + 剪贴板监听 + 热键）
│   ├─ mod.rs           Service trait + start_all / stop_all
│   ├─ clipboard.rs     剪贴板监听生命周期
│   └─ hotkey.rs        全局热键服务（主窗 / 面板 / 插件 / 功能快捷键）
├─ tray.rs          ✅  托盘与开机自启
├─ webview_profile.rs ✅ 插件 WebView2 profile 路径 + Roaming → Local 安全迁移
├─ webview_cache.rs ✅  WebView2 配置占用统计 + 可再生缓存清理
├─ process/         ✅  通用进程 / 任务管理
│   ├─ mod.rs           Process（spawn / stdio / 逐行 / 退出）+ TaskManager
│   └─ sidecar.rs       JSON-RPC 2.0 over stdio（原生 sidecar）
├─ acl.rs           ✅  ACL 一致性校验（仅测试，见 §4.1）
├─ dev_metrics.rs   ✅  开发构建专属：进程树资源采样
├─ system_info.rs   ✅  本机 CPU / GPU / 电源 / 网络 / 显示 / 磁盘快照 + 独立窗口
├─ quick_note.rs    ✅  速记（文字 / 贴图 / Windows 本机语音输入 + 独立窗口）
├─ timer.rs         ✅  番茄钟 / 倒计时 / 秒表 + 宿主到期提醒
├─ script_runner.rs ✅  Python / Node.js / PowerShell 脚本执行 + 独立窗口
├─ system-plugin/   ✅  系统插件清单与说明页（编译期 include_str! 内嵌）
├─ commands.txt     ✅  自定义命令清单 —— ACL 授权的**单一来源**
├─ permissions/     ✅  权限定义目录；`autogenerated/` 由 build.rs 生成（已 gitignore）
└─ capabilities/    ✅  Tauri ACL：default.json（宿主公共）/ launcher.json（仅 quick）/ plugin.json（插件能力桥）
```

> `build.rs` 不只是跑 `tauri_build::build()`：它读取 `commands.txt`，
> 用 `AppManifest::commands` 为每个自定义命令生成 ACL 权限，并在生成后
> 清掉**已不在清单里**的过期权限文件（tauri-build 只写不删 —— 删掉命令后，
> 它的权限会继续留在 ACL 里生效）。
>
> ⚠️ 这里**不能**用 `remove_dir_all` 清空目录：`tauri dev` 监视 `src-tauri/`，
> 「删除 + 重建」让每个文件 mtime 都变 → watcher 触发重建 → 再删除重建 →
> **无限重建循环**（2026-09-10 真踩过，控制台刷满
> `File src-tauri\permissions\autogenerated changed. Rebuilding application...`）。
> 实测 tauri-build 是「内容变了才写」，所以不主动删、同内容重建就不碰文件。
> `src-tauri/.taurignore` 把 `permissions/` 与 `gen/` 排除在监视之外，作第二道保险。

> 说明：Tauri 命令目前分散在各自所属模块（`bridge.rs` 为插件能力命令、
> `market.rs` 为市场命令、`store/config.rs` 为配置命令等），
> 暂不额外抽 `commands/` 层——命令只是薄转发，拆出去收益有限。
> 代价是这些模块同时跨了两个概念层，因此 §3.1 的依赖规则按「无环」而非「严格分层」判定。

**模块依赖检查**：`python scripts/check_deps.py`（`-v` 打印完整依赖图）。
Rust 允许 crate 内循环引用且编译器不报错，所以这条约束必须靠脚本守住。

## 7. 演进阶段

| 阶段 | 内容                                                        | 状态 |
| ---- | ----------------------------------------------------------- | ---- |
| 0    | 设计定稿（本文）                                            | ✅   |
| 1    | 领域层抽离 `core/` + 权限细粒度化                           | ✅   |
| 2    | 插件注册表缓存 `registry/`                                  | ✅   |
| 3    | 能力层抽象 `capability/`                                    | ✅   |
| 4    | 事件总线 + 服务层 + 托盘/自启                               | ✅   |
| 5    | 通用进程管理 `process.rs`                                   | ✅   |
| 6    | 宿主内建 clipboard / window / script / note / timer 等工具  | ✅   |
| 7    | 依赖图治理：消除模块环 + `check_deps.py` 守卫               | ✅   |
| 8    | 自定义命令纳入 ACL：`AppManifest::commands` + `acl.rs` 守卫 | ✅   |
| 9    | 插件 Host Chrome、独立 WebView 数据目录、插件启停/卸载      | ✅   |
| 10   | 线上插件市场、安装回滚与签名信任链                          | ⬜   |

每阶段结束必须 `pnpm run check` 全绿 + 冒烟通过，保持主干可运行。

> 阶段 7 的由来：2026-09 审查发现 `plugin_manager` / `registry` / `dashboard` /
> `system_plugin` / `native` / `market` / `service::hotkey` 构成一个**7 模块强连通分量**
> （`dashboard` 已于 2026-10 随看板移除，其余模块仍在）。
> 通过抽 `store/`、把扫描与授权记录下沉 `registry/`、抽 `plugin_window.rs`
> 与下沉 `is_authorized` 消除（详见 §3.1）。

> 阶段 8 的由来：同一次审查发现 23 个自定义命令不受 capability 管辖，
> 其中 15 个既无 `require()` 又无 label 门禁 —— `plugin-*` 窗口可以
> `invoke("grant_plugin", {id: "<自己>"})` **自我授权**，绕过整套权限系统。
> 现在由 `build.rs` 把它们纳入 ACL（详见 §4.1），并由 `src/acl.rs` 的一致性测试
> 保证「插件窗口的命令白名单」不会被无意放宽。
