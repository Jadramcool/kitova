# Kitova 总体项目优化与演进规划文档

> 版本基线：`0.2.0-beta.2`
>
> 范围说明：本轮优化聚焦**主程序（Rust 宿主 + Vue 3 前端）缺陷修复与性能优化**、**插件配合宿主升级**，以及**后续插件生态与「电脑多模式切换」插件规划**。另一工作区正在进行的**本地搜索插件重构**不在本工作区改动范围内。

---

## 一、主程序优化总览（已落地并验收）

本轮通过架构评审共识别出主程序在**并发写安全、非 UTF-8 子进程管道、Window/Host Chrome 生命周期竞态、COM/Win32 边界、异步 Runtime 阻塞与前端渲染性能**上的核心问题，全部由 DeepSeek 子智能体（`codex` / `ccs-opencode/deepseek-v4.1-flash`）拆包实施并完成代码审查与门禁验收。

### 1. Rust 宿主缺陷修复与性能优化

| 任务包                  | 涉及模块                                                         | 核心问题与根因                                                                                                                                                                                     | 已落地解决方案                                                                                                                                                                                                            |
| :---------------------- | :--------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **H1 核心存储与进程层** | `store/atomic.rs`                                                | 同进程多线程并发写入同一临时文件 `.{name}.tmp{pid}` 会互相覆盖或导致 `rename` 失败                                                                                                                 | 在 `temp_path` 引入单调原子序号 `AtomicU64`（`.{name}.tmp.{pid}.{seq}`）并补并发测试                                                                                                                                      |
| **H1**                  | `store/plugin_state.rs`                                          | 每次能力桥调用 `PluginContext::from_window`、热键检查、建窗都同步读盘并解析 `plugin-state.json`                                                                                                    | 在保持 `store/` 叶子模块约束下增加按解析路径键控的内存 `RwLock` 缓存，`set_disabled` 原子写盘后同步刷新缓存                                                                                                               |
| **H1**                  | `store/config.rs` / `registry/auth.rs` / `capability/storage.rs` | `read-modify-write` 缺少写锁序列化，存在丢更新与明文迁移竞态                                                                                                                                       | 分别增加读写互斥锁串行化 `config.json`、`plugin-auth.json` 与插件私有 KV 存储读写/迁移                                                                                                                                    |
| **H1**                  | `process/mod.rs`                                                 | `BufReader::lines()` 遇到 Windows 非 UTF-8 输出（如 GBK/CP936）会以 `InvalidData` 退出循环并误发 `on_eof`，导致存活的 Sidecar / 脚本提前报错，且无行长上限                                         | 改用有界 `read_until(b'\n')`（单行上限 `1 MiB` 截断并丢弃超长续行）+ `String::from_utf8_lossy` 解码；`kill_tree` 增加 `is_alive()` 前置判断                                                                               |
| **H1**                  | `process/sidecar.rs` / `native.rs` / `registry/mod.rs`           | 锁中毒直接 `.unwrap()` 引发级联 panic；stdout/stderr 双路 EOF 重复触发；Sidecar 请求超时后卡死进程仍留在池内导致后续调用连环超时                                                                   | 全部状态容器锁改用中毒安全恢复；`Sidecar` 增加 `eof_reported` 与 `healthy` 原子标记，超时/异常退出立即杀树并从 `NativeManager` 淘汰以便下次重建                                                                           |
| **H2 插件窗口与能力桥** | `plugin_window.rs`                                               | 同一插件并发打开缺少建窗锁；`chrome: "host"` 窗口复用时忽略 `Feature.entry` 变化；`FeatureScopeRegistry` 在可失败操作前提前修改权限范围                                                            | 增加按 `label` 键控的建窗互斥锁；解析/记录 Host Shell 当前 `entry`，变更时导航重建；将 `FeatureScopeRegistry` 提交延后至建窗/导航/事件派发成功之后                                                                        |
| **H2**                  | `plugin_manager.rs`                                              | `CHROME_BRIDGE_JS` 在 `id` 非空守卫后拦截消息，导致宿主下发的 `theme` 消息被静默丢弃；HTML 注入对同段响应做 3 次 `to_ascii_lowercase()`；热重载刷新全部打开的插件窗                                | 在 `id` 守卫前处理 `data.type === "theme"` 并向 iframe 内派发 `kitova:theme`；桥脚本注入只小写化一次；按 watcher 触碰的插件 ID 精确重载受影响窗口                                                                         |
| **H2**                  | `toolbox/run.rs` / `quick_input.rs`                              | `QuickInputStore::bind` 在权限/启用校验及开窗成功前执行，失败会留下悬空绑定                                                                                                                        | 先校验插件启用状态与授权，再绑定 `QuickInputStore`，开窗失败时回滚 `unbind`                                                                                                                                               |
| **H2**                  | `service/hotkey.rs`                                              | 并发 `register_all` 会交错操作 OS 全局热键；对每个功能快捷键都克隆注册表并重复读盘                                                                                                                 | 用 `REGISTER_ALL_LOCK` 串行化 `register_all`；每次注册/查冲突只取一份 `HotkeySnapshot`                                                                                                                                    |
| **H2**                  | `bridge.rs` / `clipboard_window.rs`                              | `storage_load` / `storage_save`（DPAPI + 1 MiB 文件）和 `quick_input_take`（最高 32 MiB Base64）在主线程同步执行；剪贴板窗缺主线程守卫与建窗锁                                                     | 将三条重路径命令转为 `async fn` + `spawn_blocking`（鉴权留在命令入口）；为剪贴板窗补齐主线程守卫与建窗锁                                                                                                                  |
| **H2**                  | `market.rs`                                                      | 启动时对所有内置市场 ZIP 全量双读进内存比对；`market_install` 固定临时目录易冲突且先删旧目录再移动，失败会毁坏已装插件                                                                             | `copy_market_file_if_changed` 先比长度、同长度再流式分块比对；`market_install` 改用同文件系统唯一暂存目录并做“备份-替换”原子切换，阻塞读写移入 `spawn_blocking`                                                           |
| **H3 系统工具与平台层** | `updater.rs`                                                     | `updater_install` 在 async 线程同步运行安装器；极快下载完成时 `attach_task` 可能写回已结束句柄                                                                                                     | 将 `install` 放入 `spawn_blocking`；`attach_task` 校验 `stage == Downloading` 后再登记句柄                                                                                                                                |
| **H3**                  | `quick_note.rs` / `timer.rs` / `lib.rs`                          | 最高 48 MB 速记 JSON 在主线程同步序列化写盘；`timer` 在锁内写盘且退出时未唤醒空闲 `Condvar`                                                                                                        | `quick_note` 与 `timer` 读写命令全面异步化并串行写盘；`timer` 持久化移出状态锁，`RunEvent::Exit` 调用 `TimerService::shutdown()` 唤醒线程；均补齐建窗锁                                                                   |
| **H3**                  | `script_runner.rs`                                               | `script_stop` 持锁运行 `taskkill` 阻塞 `script_session`；运行时探测无并行与超时保护                                                                                                                | 释放 `runner.state` 锁后再执行 `kill_tree()`；并发探测运行时；补齐建窗锁                                                                                                                                                  |
| **H3**                  | `system_info.rs` / `platform.rs`                                 | `HardwareWorker` 断线后永不自愈；PDH `formatted_items` 先 `truncate(item_count)` 再从已截断尾部容量读取 `szName`                                                                                   | 采样通道断开时清空并自动重建 `HardwareWorker`；改用 `Vec<u64>` 对齐缓冲区与 `slice::from_raw_parts` 安全遍历                                                                                                              |
| **H3**                  | `launcher.rs` / `platform/glow.rs` / `webview_cache.rs`          | `CoInitializeEx` 遇到 `RPC_E_CHANGED_MODE` 误判失败；扫描期全程持有 `CatalogState` 锁且逐 `.lnk` 重复初始化 COM；置顶描边 `SetWinEventHook` 即使无置顶窗也常驻全桌面挂钩；WebView 缓存目录双遍遍历 | 新增 `ComApartment` 正确处理 `RPC_E_CHANGED_MODE` 并按扫描线程初始化 COM，扫描期间释放 `CatalogState` 锁；`glow` 按 `overlays` 非空按需挂钩/摘钩；`webview_cache` 单遍统计 `tree_sizes` 并把清理扫描移入 `spawn_blocking` |

### 2. Vue 3 前端缺陷修复与性能优化

| 任务包                        | 涉及模块                                                                                                                                                                     | 核心问题与根因                                                                                                                                                                                                                                                          | 已落地解决方案                                                                                                                                                                                                                        |
| :---------------------------- | :--------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| **H4a 核心外壳与主视图**      | `PluginHostView.vue` / `main.ts`                                                                                                                                             | iframe `ready` 前到达的 `action`/`feature`/`input`/`theme` 被丢弃，`onFrameLoad` 重复刷新会重放一次性事件；`Object.assign(chrome, ...)` 残留旧页签/徽标；所有工具弹窗重复广播 `setHostTheme`                                                                            | 增加 `frameReady` 与事件队列缓冲并保证初始事件只 flush 一次；动态同步 `activeFeature` 图标；全量字段重置 `applyChromeState`；仅主窗口广播 `setHostTheme`                                                                              |
| **H4a**                       | `useContextMenu.ts`                                                                                                                                                          | 菜单打开抢走焦点后，点击撤销/重做/剪切（`contentEditable`）在 `body` 上执行 `execCommand` 静默失效                                                                                                                                                                      | 在 `undo` / `redo` / `cut` 执行前同步恢复目标元素焦点，并补全单元测试                                                                                                                                                                 |
| **H4a**                       | `LauncherPanel.vue` / `QuickLauncher.vue` / `CommandPalette.vue` / `WorkbenchView.vue`                                                                                       | 中文输入法组合态（`isComposing`）按 `Enter`/`Escape` 误触发启动；固定入口键盘选中未滚动到可视区；失焦定时器与监听未做 `disposed` 清理                                                                                                                                   | 全面增加 `event.isComposing` 守卫；`scrollIntoView` 纳入 `.launcher-pinned-item.selected`；规范卸载清理                                                                                                                               |
| **H4a**                       | `ToolCardActions.vue`                                                                                                                                                        | 菜单展开时再次点击 `⋯` 会触发失焦关闭后立刻被 `click` 重新打开                                                                                                                                                                                                          | `onFocusOut` 排除焦点切回 `kebab` 按钮本身，补测试覆盖                                                                                                                                                                                |
| **H4a**                       | `App.vue` / `vite.config.ts` / `useListReflow.ts` / `MarketView.vue` / `WorkbenchView.vue` / `ToolboxView.vue` / `PluginsView.vue` / `SettingsView.vue` / `DevStatusBar.vue` | `App.vue` 静态导入 `WorkbenchView` 拖累所有轻量工具窗首屏体积；Tab 切换销毁重装导致 `MarketView` 反复拉网并写盘；`useListReflow` 在任何 toast/打字更新都触发两次 `getBoundingClientRect` 强制重排；`MarketView` 存在 $O(N \times M)$ 模板查找与 `SettingsView` 重复请求 | 异步加载 `WorkbenchView`/`CommandPalette`/`DevStatusBar` 并使用 `<KeepAlive>` 缓存主视图；`useListReflow` 改为仅在 `keyOrder` 变化时测量；补齐请求序列号防乱序、`shallowRef`、`Promise.all` 并行、O(1) `Map` 索引与折叠态跳过图表计算 |
| **H4b 独立工具窗与更新器 UI** | `QuickNoteView.vue`                                                                                                                                                          | `quickNoteLoad()` 失败后继续落入“空列表创建新便签并 `saveNow()`”，直接覆写磁盘已有速记；`onCloseRequested` 在 `await` 后调 `preventDefault()` 拦截失败；分屏模式每次按键全量解析 Markdown 并重算全列表摘要正则                                                          | 增加 `loadFailed` 隔离与重试机制，失败绝不新建覆盖；改用 `dirtyRevision` + `drainSave()` 与同步 `event.preventDefault()` + `win.destroy()`；预览防抖 90ms + `noteSummaryCache` 摘要缓存                                               |
| **H4b**                       | `UpdateSettings.vue` / `useUpdater.ts`                                                                                                                                       | 切换设置 Tab / 主视图丢失下载状态与轮询；`downloaded` 阶段复用了单行横向 flex 样式导致排版错乱；“稍后再检查”按钮实际绑定了 `check()` 立即重查                                                                                                                           | 挂载时 `refreshStatus()` 并按状态自动续接轮询；拆分 `.update-state-downloaded` 布局；增加 `deferCheck()` 正确重置状态，补测试覆盖                                                                                                     |
| **H4b**                       | `TimerView.vue` / `ScriptRunnerView.vue` / `SystemInfoView.vue` / `ClipboardView.vue` / `GpuCard.vue` / `useRecentValues.ts`                                                 | 计时器启动失败把剩余时间清零、空闲态 200ms 定时器空转、`<select>` 按 `Esc` 直接关窗；`SystemInfoView` `requestInFlight` 吞掉 F5 手动刷新；GPU 温度/功耗读数不变时曲线停滞；`ClipboardView` 未防抖搜索与挂起监听竞态                                                     | 保留失败前剩余时长并加锁防并发切模式，仅运行态开启 200ms tick；用 `requestToken` 替代丢弃锁；`useRecentValues` 绑定 `sampledAt` 推进采样曲线；`ClipboardView` 使用 `shallowRef` + 90ms 搜索防抖 + 初始加载后绑定 `focus`              |

---

## 二、插件配合宿主升级总览（已落地并验收）

在主程序修复完 Host Chrome 主题通道（`kt_theme` + `kitova:theme`）与事件队列后，已同步完成 **P2 插件协同升级**：

1. **SDK 类型契约补全**：在 [kitova-globals.d.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/types/kitova-globals.d.ts) 中补齐 `KitovaActionApi`（`KitovaAction`）与 `KitovaFeatureApi`（`KitovaFeature`）声明。
2. **全量 `chrome: "host"` 插件接入宿主实时主题同步**：
   - 更新 [image-toolkit-src/src/main.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/image-toolkit-src/src/main.ts)、[file-toolkit-src/src/main.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/file-toolkit-src/src/main.ts)、[flutter-packager-src/src/main.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/flutter-packager-src/src/main.ts)、[qrcode-src/src/main.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/qrcode-src/src/main.ts)、[text-kit-src/src/main.ts](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/text-kit-src/src/main.ts) 与 [json-formatter-src](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/json-formatter-src/js/app.js)；
   - 统一优先读取 URL `kt_theme` 并监听 `kitova:theme` / `kitova-host` 主题消息，仅在无宿主显式主题时回退系统主题，并在 `json-formatter` 补充单测验证 `kitova:theme` 切换。
3. **`text-kit` 规范化接入 `quickInput`**：
   - 在 [text-kit-src/plugin.json](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/packages/text-kit-src/plugin.json) 为插件及文本类功能同时声明 `quick-input:read` 与 `quickInput: ["text", "json"]`；
   - 在 `TextKitView.vue` / `useTextKit.ts` / `api.ts` 接入 `KitovaQuickInput.onAvailable` 与 `quick_input_take`（支持 `text` 与 `json` 回退），并新增 4 条回归测试。
4. **市场包同步重建**：重新打包 `json-formatter-1.0.0.zip`、`image-toolkit-1.0.0.zip`、`file-toolkit-1.0.1.zip`、`flutter-packager-1.1.1.zip` 并更新 [index.json](file:///C:/Users/jdm/orca/workspaces/Kitova/flatworm/plugin-sdk/market/index.json) 哈希，保持市场 6 个已上架插件成员不变。

---

## 三、最终门禁验收结果

全部改动完成后执行全量 `pnpm run check`（全部通过）：

- `python scripts/check_deps.py`：依赖图无环，`core` 与 `store` 叶子模块保持干净。
- `python scripts/check_versions.py`：`0.2.0-beta.2` 三处版本一致，市场 7 个插件包与 SHA-256 哈希完全吻合。
- `pnpm run check:frontend`：`vue-tsc --noEmit`、`eslint .`、`prettier --check .` 全通过。
- `pnpm test`：**107** 个测试文件、**844** 条用例全部通过。
- `cargo check / clippy / test`：
  - 主宿主：`330 passed; 0 failed; 2 ignored`（`clippy -D warnings` 与 `cargo fmt --check` 零警告）。
  - 插件原生包：`file-sidecar` 6/6、`api-sidecar` 3/3、`flutter-sidecar` 41/41、`network-sidecar` 13/13 + 前端 4/4、`local-search-sidecar` 16/16 + 前端 19/19、`qr-core` 63/63 + `qr-sidecar` 2/2 全部通过。

---

## 四、下阶段建议补齐的宿主底座能力（供后续迭代）

虽然本轮已完成主程序稳定性与性能治理，但从工具平台演进角度仍有 4 项宿主底座能力建议在后续版本安排：

1. **无头插件动作（Headless Action）与执行结果回传**：当前普通插件 `FeatureKind::Action` 仍必须拉起或聚焦 WebView 窗口且无法向宿主回传执行成败。补齐后，一键切换模式、文本变换、生成 UUID 等动作可真正做到不闪窗静默执行并弹系统 Toast。
2. **动态 Feature / 多模式快捷入口协议**：支持已授权插件向启动器/工具箱注册可搜索的用户动态条目（解决静态 `plugin.json` 无法直接暴露“工作模式 / 游戏模式 / 自定义模式”的问题）。
3. **Sidecar 清单可配置超时 + 共享 Rust 工具 crate**：在 `NativeConfig` 支持安全的 `timeoutMs` 声明，取代 `native.rs` 内硬编码的 26 个长超时方法名；同时将常用对话框/路径校验模式沉淀为内部共享 crate，减少 6 个插件 sidecar 的重复维护成本。
4. **基于文件选择器的一次性路径授权令牌（Scoped File Token）**：在不破坏 `connect-src 'self' ipc:` 断外联防线的前提下，让纯 Web 插件免写 sidecar 即可安全读取用户主动选择的本地文件。

---

## 五、新插件规划：电脑多模式切换（场景一键切换工作台）

针对「**一键启动多种进程，关闭多余进程**」自用高频场景，建议将其作为下一步优先落地的新插件（建议 ID：`scene-switcher`）：

### 1. 插件定位与架构形态

- **形态**：独立 Web（Vue 3 + `chrome: "host"`）+ Rust Sidecar 插件，最小权限集 `["storage", "native", "notification"]`。
- **界面结构**：
  - `模式总览`：展示工作/游戏/会议/省电等模式卡片，支持点击“执行前预览差异（将启动 X、将关闭 Y）”或一键切换；
  - `规则配置`：从“当前正在运行的应用列表”或启动器索引中直接点选加入启动项/关闭项，支持启动延迟（如先开代理再开浏览器）、工作目录与参数；
  - `切换日志与撤回`：记录最近一次被关闭的进程路径与参数，支持“一键恢复刚才关闭的进程”。

### 2. 必须前置守卫的 4 个 Windows 底层工程坑

1. **进程脱离父进程树**：Host 拉起 sidecar 使用了 `CREATE_NO_WINDOW`，并在关闭插件窗口时 `kill_plugin()` 回收 sidecar。sidecar 启动用户软件必须走 `ShellExecuteExW` 或带 `DETACHED_PROCESS` / `CREATE_NEW_PROCESS_GROUP` / `CREATE_BREAKAWAY_FROM_JOB` 脱离进程树，避免关闭插件窗时把刚启动的 IDE/游戏连带杀掉。
2. **两阶段关闭 + 路径级匹配**：禁止直接对所有目标 `taskkill /F`。按**规范化可执行文件路径**匹配后，先向主窗口发 `WM_CLOSE` 优雅退出并等待 3～5 秒；仅对用户显式勾选“超时强制结束”的顽固进程才执行 `TerminateProcess`。遇到提权进程时复用 `network-toolbox` 已验证的 `--elevated` 按需 UAC 提权副本来执行。
3. **系统与宿主自身硬保护黑名单**：在 Rust sidecar 底层硬编码不可绕过的保护列表（`System`、`smss.exe`、`csrss.exe`、`lsass.exe`、`winlogon.exe`、`dwm.exe`、`svchost.exe`、`explorer.exe`、以及 `kitova.exe` 和 sidecar 自身 PID/父进程树）。
4. **去重启动与防误操作**：启动前检查同路径进程是否已在运行（存在则跳过或仅前置激活）；V1 先作为独立 `module` + 预设热键槽位（如 `mode-1`..`mode-4`）上线，待宿主补齐“无头 Action + 动态快捷入口”后再升级到 V2 零弹窗一秒切换。

---

## 六、附录：插件扩展头脑风暴（修正版与开发优先级排序）

> 以下基于此前 Orca 会话 `fabcf71a-534d-4fe4-a452-6331e7f4c8d3` 的头脑风暴进行**规范纠偏、去重与产品优先级重排**。  
> 关键纠偏点：
>
> 1. 修正原建议中 `plugin.json` 缺少 `id` 与 `features[].permissions` 的错误示例（`quickInput` 非空时插件与功能都必须声明 `quick-input:read`）；
> 2. 修正“在宿主开放通用受控 HTTP 请求桥”的建议，避免破坏 Kitova 的 `connect-src 'self' ipc:` 断外联安全边界；
> 3. 回归 `docs/ARCHITECTURE.md` **“自用为主、先把宿主做厚”** 的定位，把“无头 Action”置于重型生态扩展之前；
> 4. 遵守 `kitova-module-ui` 与 `docs/UI.md` 规范，新界面统一 `chrome: "host"` + 双字体兼容图标码位，不规划无承载物的 `widget` 插件。  
>    _(注：本地文件搜索重构已在其余工作区进行，此排序不再重复列入。)_

### 开发优先级总表（按「自用刚需度 × 架构杠杆率 / 落地成本」排序）

| 优先级             | 类别          | 项目 / 插件                                                           | 形态                               | 核心价值与修正说明                                                                                                               |
| :----------------- | :------------ | :-------------------------------------------------------------------- | :--------------------------------- | :------------------------------------------------------------------------------------------------------------------------------- |
| **P0**             | 宿主底座      | **无头插件动作（Headless Action）与状态回传**                         | 宿主核心能力                       | 解决普通插件 `Action` 必弹窗卡点，让「切模式 / 生成 UUID / 快捷变换」实现真·一键静默执行并弹 Toast                               |
| **P0**             | 存量盘活      | **`text-kit` 上架打磨**（本次已补 `quickInput`）                      | `module` + `action` + `quickInput` | 已完成 `quick-input:read` 与 `quickInput` 接入；后续仅需补“执行后自动复制并关闭”选项即可择机上架市场                             |
| **P0**             | 存量盘活      | **`qrcode` 上架打磨**                                                 | `module` + `quickInput` + sidecar  | 源码与 65 条原生测试已完备、已接宿主主题；补齐 `quickInput: ["text", "images"]` 后即可上架                                       |
| **P0**             | 自用新插件    | **电脑多模式切换（`scene-switcher`）**                                | `module` + sidecar + `action`      | 本工作区最贴合自用痛点的高频插件；先落 V1（进程脱离 + 两阶段关闭 + 保护黑名单 + 撤回恢复），配合无头 Action 升级 V2              |
| **P1**             | 存量增强      | **`file-toolkit` 接入 `quickInput: ["files"]`**                       | 已有插件增强                       | 配合快捷面板粘贴文件直达批量重命名/哈希/查重，成本极低、体验增益大                                                               |
| **P1**             | 开发者新插件  | **端口占用与进程速查工具**                                            | `module` + sidecar                 | 解决“这个端口被谁占了”的高频开发刚需，可与多模式切换复用进程枚举能力                                                             |
| **P1**             | 轻量新插件    | **颜色与设计助手**                                                    | 纯 Web `module` + `quickInput`     | HEX/RGB/HSL、对比度检查、Tailwind 色板、渐变生成；无需 sidecar 即可先上线，后续再按需补原生屏幕取色                              |
| **P1**             | 办公/文件插件 | **PDF 工具箱（本地基础操作）**                                        | `module` + sidecar                 | 合并、拆分、旋转、水印、图片转 PDF、提取图片；V1 坚决不做效果难保证的 PDF 转 Word/Excel，并注意库许可证与安装包体积              |
| **P2**             | 办公/开发插件 | **CSV / Excel 数据清洗与转换工具**                                    | 纯 Web `module` + `quickInput`     | 表格预览、去重、合并、转 JSON/SQL，与现有 `json-formatter` 形成互补                                                              |
| **P2**             | 宿主协议      | **动态快捷入口协议 + Scoped File Token**                              | 宿主核心能力                       | 让多模式切换/文本片段的动态条目直接进入 `#/quick` 与 `Ctrl+K` 搜索，并为纯 Web 插件提供安全的一次性选文件读句柄                  |
| **P2**             | 效率新插件    | **网页快开 / URL 清洗与自定义搜索**                                   | `action` + `module`                | 依赖「无头 Action + 内联结果协议」成熟后再做，体验才会接近 uTools                                                                |
| **P2**             | 能力升级      | **AI 文本 / 翻译助手**                                                | `module` + sidecar（外联隔离）     | 摘要、翻译、代码解释；需严格把 API 调用隔离在 sidecar 或明确域名授权，避免破坏 Web 端 CSP 断外联模型                             |
| **P3（暂缓）**     | 重投入/重叠项 | **OCR / 截图中心**                                                    | 宿主 + 插件                        | Windows 11 系统截图工具（`Win+Shift+S`）与微信/Snipaste 已高度覆盖，自研区域选区遮罩 + DPI 适配 + OCR 引擎投入产出比低，延后评估 |
| **P3（暂缓）**     | 重型生态      | **Quicker 式动作编排器 / Office COM / 浏览器自动化 / 独立 DB 客户端** | 宿主自动化引擎 / 原生重客户端      | 依赖完整的无头动作与上下文采集底座，现阶段切勿过早铺开导致主线分散                                                               |
| **不建议直接上架** | 重复项        | **`note-src` / `sysinfo-src` 原样上架**                               | —                                  | 与系统插件「速记」「系统信息」高度重叠；若保留需分别重构定位为“Markdown 知识库”或“深度系统诊断”，否则应继续保持不进市场          |
