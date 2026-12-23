# RFC：Flutter 真机运行时抓包规范（纯 Rust · 三档自适应）

- 状态：已实现（`flutter-packager` `2.4.0` 已发布到本地市场并完成安装，待真机联调验收）
- 更新日期：2026-12-21
- 关联模块：
  - `src/PluginHostView.vue`（**仅复用现有 `host-tabs` 能力，宿主零改动**）
  - `plugin-sdk/market/packages/flutter-packager-src/src/FlutterPackagerView.vue`（接入 `window.KitovaChrome.setState({ tabs, activeTab })` / `onTab`）
  - `plugin-sdk/market/packages/flutter-packager-src/src/components/workbench/CaptureWorkspace.vue`（新增，全宽独立视图，无项目侧栏、无 `WorkflowBar`）
  - `plugin-sdk/market/packages/flutter-packager-src/src/components/workbench/CaptureSetupDrawer.vue`（新增）
  - `plugin-sdk/market/packages/flutter-packager-src/src/components/workbench/NetworkBodyViewer.vue`（仅复用展示组件）
  - `plugin-sdk/market/packages/flutter-packager-src/src/components/workbench/JsonTreeView.vue`（仅复用展示组件）
  - `plugin-sdk/market/packages/flutter-packager-src/src/composables/useDeviceCapture.ts`（新增，独立状态源）
  - `plugin-sdk/market/packages/flutter-packager-src/src/types.ts`
  - `plugin-sdk/market/packages/flutter-packager-src/native/flutter-sidecar/src/main.rs`
  - `plugin-sdk/market/packages/flutter-packager-src/native/flutter-sidecar/src/adb.rs`
  - `plugin-sdk/market/packages/flutter-packager-src/native/flutter-sidecar/src/capture/`（新增，独立原生模块）

---

## 1. 背景与目标

### 1.1 问题现状

`flutter-packager` 目前已经内置了基础网络面板（`NetworkWorkspace.vue` + `session/network.rs`），基于 Dart VM Service 的 `ext.dart.io.getHttpProfile` 工作，但存在四个明显短板：

1. **入口过深**：位于 `调试 → 运行会话 → 网络`（三级嵌套），且必须先启动一个 `Debug` 会话才能看到请求，**无法在 Profile / Release 运行态或无活跃会话时独立使用**。
2. **采集能力单一**：仅覆盖 `dart:io` 的 `HttpClient`，无法捕获 WebView、Android 原生 SDK（如 OkHttp）、或非 Debug 构建的网络流量。
3. **详情与导出偏弱**：缺少「概览」「原始数据（Hexdump）」页签、Multipart 解析、图片响应预览、响应正文搜索以及 HAR 1.2 / JSON 导出。
4. **缺少设备级抓包链路**：对比参考项目 `ApkCaptureStudio`（APK 抓包助手 v1.0.2），缺少 `adb reverse` USB 代理、CA 证书生成与推送、Android 14+ Conscrypt APEX 系统证书挂载、`iptables REDIRECT 80/443` + SNI/Host 透明重定向桥，以及异常退出后的代理残留清理。

### 1.2 设计目标

本方案**只吸收 `ApkCaptureStudio` 的核心抓包能力设计**，在 `flutter-packager` 内用 **纯 Rust（`hudsucker`）+ 现有 Vue 3 工作台** 实现，不引入 Python / mitmproxy / Tk / 模拟器安装包：

- **物理分离、独立于项目**：抓包入口直接放在 **Kitova 宿主窗口标题栏（`chrome: "host"` 的 `host-tabs` 区域）**，与「工作台」平级切换。切到「抓包」后**不渲染左侧项目侧栏与 `WorkflowBar`**，完全不依赖 Flutter 工程或调试会话；原有 `工作台 → 调试 → 运行会话 → 网络` 保持轻量 Dart VM Service 探针不变，两者**运行时状态与生命周期完全解耦**（仅复用纯 UI 展示组件如 `JsonTreeView.vue`、`NetworkBodyViewer.vue`）。
- **定位聚焦**：主要面向**自有软件**在真机上的运行时抓包，同时兼顾 **未 Root 真机** 与 **Root 测试机**。
- **零外部运行时**：采用成熟的纯 Rust MITM 代理 **`hudsucker`**，无需打包 Python / mitmproxy；未开启抓包时不监听任何端口、不占后台资源。
- **可选脱敏导出**：HAR 1.2 / JSON 导出默认保留原始请求头，提供显式的 **「脱敏导出」** 开关保护凭据安全。
- **强安全与可恢复**：停止抓包、关闭插件或异常崩溃重启后，均能自动恢复设备全局代理、`adb reverse` 和 `iptables` 规则，避免手机断网。

### 1.3 非目标

- 不针对市面上无源码 / 无授权的第三方 App，不内置 SSL Pinning 绕过（Frida / Objection）。
- 不内置雷电 / MuMu / 夜神等 Windows 模拟器的注册表扫描、启动与自动下载安装（600 MB）。
- 不把第三方通用 `.apk` 安装管理器塞进 `flutter-packager`（如有需要，另开独立插件）。
- 不在未开启抓包时修改设备的任何网络设置，也不修改项目 `pubspec.yaml` 或生产构建配置。

---

## 2. 入口位置与导航层级

### 2.1 现有层级的问题

当前工作台导航结构为：

```text
顶栏 WorkflowBar:   调试 | 打包 | Git
  └─ 调试子页签:     启动配置 | 运行会话 | 测试
       └─ 会话子页签: 日志 | 调试器 | DevTools | 网络   <-- 埋在 3 层内，且强绑定 Debug 会话
```

这导致：

- 用户连上真机想抓一个 **Release 包** 或 **已安装测试包** 的接口时，找不到独立入口；
- 用户即使在 Debug 会话里，切去「日志」看控制台时也看不到抓包状态。

### 2.2 目标导航结构（已确认：宿主窗口标题栏 `host-tabs` 顶层切换）

**无需修改 Kitova 宿主**。[PluginHostView.vue](file:///d:/00Development/01MyProject/02projects/tools/Kitova/src/PluginHostView.vue#L758-L771) 的窗口标题栏（`Flutter 调试工作台 v2.3.1` 这一行）**原生支持** `tabs` 槽位（`class="host-tabs"`），目前 `flutter-packager` 传的是空数组 `tabs: []`（见 [FlutterPackagerView.vue](file:///d:/00Development/01MyProject/02projects/tools/Kitova/plugin-sdk/market/packages/flutter-packager-src/src/FlutterPackagerView.vue#L237-L253)）。

直接启用这个标题栏槽位，将整个插件顶层物理拆成两个平级应用模式：

```text
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ 宿主标题栏:  [图标] Flutter 调试工作台 v2.3.1   [ 工作台 ]  [ 抓包 ]     ● 状态  📌 ─ □ × │
└───────────────────────────────────────────────────────────────────────────────────────┘
        │                                             │
        ├─ 工作台 (hostTab === "workbench")            └─ 抓包 (hostTab === "capture")
        │    完整保留现有全部内容，零改动：                  完全独立的全宽真机抓包工具：
        │    ├─ 左侧项目/会话/任务侧栏                      ├─ 无项目侧栏、无 WorkflowBar
        │    ├─ WorkflowBar: 调试 | 打包 | Git             ├─ 不需要导入或选择任何 Flutter 工程
        │    └─ 调试 → 运行会话 → 网络（VM Service）         └─ USB代理 / Root透明（hudsucker）
```

关键分离约束：

1. **宿主零改动、复用原生桥**：
   - 在 `FlutterPackagerView.vue` 的 `syncChrome()` 中传入：
     ```ts
     window.KitovaChrome?.setState({
       title: "Flutter 调试工作台",
       badge: chromeBadge.value, // 如 "本地开发工具" / "抓包中 · 24 条" / "代理残留 · 待恢复"
       tabs: [
         { id: "workbench", label: "工作台" },
         { id: "capture", label: "抓包" },
       ],
       activeTab: hostTab.value,
       footerItems: hostTab.value === "capture" ? captureFooterItems : workbenchFooterItems,
       footerStatus: footerStatus.value,
       footerTone: footerTone.value,
     });
     ```
   - 监听 `window.KitovaChrome?.onTab(({ id }) => ...)` 切换 `hostTab`（`workbench` | `capture`）。
2. **彻底物理分离**：
   - `hostTab === "workbench"`：原有 `WorkbenchSidebar` + `WorkflowBar`（`调试 | 打包 | Git`）+ 各工程工作区**一像素不变**，不挤压 `WorkflowBar` 宽度预算。
   - `hostTab === "capture"`：整张窗口画布全宽交给 `CaptureWorkspace.vue`（使用 `v-show` 保活，切回 `工作台` 调试/打包时不中断后台抓包）。
   - 两者**不共享**状态仓库、轮询定时器、启停生命周期或过滤状态；仅复用无状态展示组件（`JsonTreeView.vue`、`NetworkBodyViewer.vue`、格式化函数）。
3. **跨视图安全阀**：
   - 若检测到任意设备存在未清理的 `http_proxy`、`adb reverse` 或 `iptables` 链：
     - 宿主标题栏右侧 `badge` 切换为 **`代理已挂载 · 需恢复`**（任意视图均可见）；
     - 切到 `抓包` 视图后，控制栏/状态胶囊带提供醒目的 **`一键恢复设备网络`** 按钮；若停留在 `工作台`，`WorkflowBar` 状态栏亦可显示小型警示胶囊 **`代理残留 · 恢复`** 避免漏清。
4. **独立页脚快捷键**：
   - 在 `工作台` 视图下保持原有快捷键说明（`Ctrl+1/2/3` / `F5` / `Ctrl+R` / `Ctrl+Shift+B`）；
   - 在 `抓包` 视图下自动切换为抓包专属页脚（`F5 开始/停止抓包`、`Ctrl+K 搜索`、`Ctrl+E 导出`、`Ctrl+L 清空`）。

### 2.3 路由与状态持久化

- `types.ts` 新增（**不改动现有 `PackagerTab` 与 `DebugView`**）：
  ```ts
  export type HostView = "workbench" | "capture";
  // PackagerTab 保持不变: "debug" | "package" | "git"
  // DebugView   保持不变: "config" | "session" | "tests"
  ```
- 懒挂载 + `v-show` 保活：首次点击标题栏 **`抓包`** 才挂载 `CaptureWorkspace.vue`，并触发 `capture_status` 检查是否存在异常残留（`capture-dirty.json`）。
- 仅记住用户偏好的 `captureMode`（`auto` / `usb-proxy` / `root-transparent`）、`capturePort` 和 `exportRedact`（默认 `false`），**不**在重启时自动开启代理（防止静默修改手机网络）；**不**自动记住停留在 `capture` 视图还是记住上次 `hostTab` 可在实现时按需配置（默认启动进入 `workbench`）。

---

## 3. 界面布局设计

遵循 `kitova-module-ui` 规范：全部色彩、边框、圆角、阴影使用 `--kt-*` 主题令牌；**JSON 树、Hexdump、图片预览、原始报文等内容区保持实色背景**，不叠加亚克力/液态玻璃透明滤镜。

### 3.1 标题栏 `抓包` 独立全宽视图布局（≥ 1180px 双栏主从）

```text
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ 宿主标题栏: [图标] Flutter 调试工作台 v2.3.1  [工作台] [抓包]   ● 抓包中·24条 📌 ─ □ × │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ ① 抓包控制栏（单行，min-height: 46px）                                                 │
│ [模式: 自动▾ | USB代理 | Root透明]  [设备: PJZ110 (USB · 未Root)▾]  [刷新设备]        │
│ <elastic spacer>   [清空]  [导出▾ (含脱敏开关)]  [抓包环境…]   [● 开始抓包 / ■ 停止]  │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ ② 状态胶囊带（紧凑单行，min-height: 30px，横向可滚不折行）                               │
│ (● 引擎 :8899)  (● 设备 PJZ110 · Android 15 · 未Root)  (● 证书 用户待装)               │
│ (● 代理 127.0.0.1:8899)  (○ 透明重定向 未启用)                  [一键恢复设备网络]     │
├───────────────────────────────┬───────────────────────────────────────────────────────┤
│ ③ 左侧请求列表（约 38%–40%，   │ ④ 右侧请求详情（约 60%–62%，min-width: 520px）         │
│    min-width: 340px）         │                                                       │
│ [搜索 URL / 参数 / 响应正文]  │ POST /api/v1/login  ·  api.example.com                │
│ [方法▾] [状态▾] [来源▾]  24条 │ [复制 URL]  [复制 cURL]  [复制响应]                    │
│ ───────────────────────────── │ ───────────────────────────────────────────────────── │
│ POST  /api/v1/login      200  │ 200 OK · 128 ms · 18:42:05 · 请求 184B · 响应 1.2KB   │
│  api.example.com · 1.2KB 128ms│ ───────────────────────────────────────────────────── │
│  [PROXY]                      │ [概览] [请求参数] [响应结果] [请求头/响应头] [原始数据] │
│ ───────────────────────────── │ ───────────────────────────────────────────────────── │
│ GET   /api/v1/profile    200  │ ▸ Query 参数 (2)                                      │
│  api.example.com · 842B  64ms │   platform = android                                  │
│  [REDIR]                      │   version  = 1.2.3                                    │
│ ───────────────────────────── │ ▸ Request Body (JSON / Form / Multipart)              │
│ GET   /static/avatar.png 200  │   {                                                   │
│  cdn.example.com · 42KB  91ms │     "account": "demo",                                │
│  [PROXY]                      │     "token": "***"                                    │
│                               │   }                                                   │
│ ───────────────────────────── │                                                       │
│ 底部提示条：敏感数据仅驻留内存 │                                                       │
├───────────────────────────────┴───────────────────────────────────────────────────────┤
│ 宿主页脚: 抓包就绪 · PJZ110          F5 开始/停止  Ctrl+K 搜索  Ctrl+E 导出  Ctrl+L 清空 │
└───────────────────────────────────────────────────────────────────────────────────────┘
```

#### 各区域职责说明

1. **抓包控制栏**
   - **模式分段器**：`自动`（默认）、`USB代理`、`Root透明`。切换时立即说明对当前设备的可用性，不会暗中执行高风险命令。
   - **设备选择器**：直接通过 `adb` 查询当前在线设备（**不依赖 Flutter SDK 或项目路径**），并展示每台设备的 `Root` 能力标记（按需探测 + 缓存）。
   - **导出 ▾**：下拉菜单包含：
     - 复选框 **`脱敏导出`**（默认不勾选；勾选后自动遮蔽敏感 Header 与常见密钥字段）；
     - `导出 HAR 1.2`（Chrome DevTools / Charles / Postman 通用）；
     - `导出 JSON`；
     - 范围切换：`全部记录` / `当前筛选结果`。
2. **状态胶囊带**
   - 5 项状态：`引擎` / `设备与 Root` / `证书` / `代理` / `透明重定向`。
   - 每个胶囊可点击直达 `CaptureSetupDrawer.vue` 的对应区块（例如点 `证书 用户待装` 直接打开证书推送区块）。
   - **颜色语义**：绿色（就绪/生效）、蓝色（运行中）、琥珀色（降级/提示，如未 Root 仅系统代理）、红色（失败/残留未清理）、灰色（未启用）。
3. **左侧请求列表**
   - **来源徽标**：`PROXY`（来自 USB 代理）、`REDIR`（来自 Root 透明桥）。
   - **筛选器**：搜索框匹配 `URL + Query + Request Body + Response Body`；支持方法、状态、来源筛选。
   - 性能保障：列表限制最大保留条数（默认 5000 条，超出 FIFO 淘汰），避免长时间抓包拖慢渲染。
4. **右侧请求详情（5 个页签）**
   - `概览`：URL、方法、状态、耗时、客户端/服务器 IP、流量大小、协议版本、采集来源，以及参数/响应结构摘要。
   - `请求参数`：Query 参数表 + `x-www-form-urlencoded` 表单表 + JSON 树（复用 `JsonTreeView.vue`）+ `multipart/form-data` 字段与文件摘要。
   - `响应结果`：JSON 树 / 文本（复用 `NetworkBodyViewer.vue`）、图片响应直接预览（PNG/JPEG/GIF/WebP）、二进制给出 Hexdump 摘要与截断提示。
   - `请求头 / 响应头`：完整请求头、响应头、Cookie / Set-Cookie。
   - `原始数据`：请求行 + 头部 + 请求体/响应体 Hexdump 与 ASCII 对照（排错用）。
   - 详情右上操作：`复制 URL`、`复制 cURL`（可直接粘贴进 Kitova `api-workbench`）、`复制响应`（格式化 JSON 或文本）。

### 3.2 窄窗自适应（`1080px–1180px`，契合 `plugin.json` `minWidth: 1080`）

- 左侧请求列表收紧至固定范围 `320px–340px`，右侧详情栏保证 `>= 600px` 有效阅读宽。
- 抓包控制栏中次要按钮（`清空`、`导出`）收起为图标或简短文案，禁止出现双行错位或溢出裁切。
- 状态胶囊带允许横向滚动（隐藏滚动条），核心信息（`引擎`、`设备`、`证书`、`恢复`）优先排在左侧首屏可见位置。
- 当宽屏 ≥ 1500px 时，可保持双栏并限制列表最大 `460px`，把多余宽度留给 JSON/响应体阅读。
- **因为没有左侧项目侧栏**，抓包视图在 `1080px` 最小宽度下也能比工作台多出约 **260px** 横向阅读空间，查看长 URL 和 JSON 响应体更舒服。

### 3.3 环境设置抽屉：`CaptureSetupDrawer.vue`

沿用 [AdbRemoteDrawer.vue](file:///d:/00Development/01MyProject/02projects/tools/Kitova/plugin-sdk/market/packages/flutter-packager-src/src/components/workbench/AdbRemoteDrawer.vue) 的 `<dialog>` 抽屉样式与交互，包含 4 个分区：

```text
┌──────────────────────────────────────────────────────────┐
│ 抓包环境与接入配置                                  [×]  │
├──────────────────────────────────────────────────────────┤
│ 1. 本机抓包引擎（hudsucker）                              │
│    代理端口: [ 8899 ]   透明桥端口: 8900（自动 +1）       │
│    记录上限: [ 5000 条 ]   单方向 Body 上限: [ 2 MB ]     │
│                                                          │
│ 2. CA 证书（HTTPS 解密）                                  │
│    指纹(hash): a1b2c3d4   有效期至: 2036-12-21           │
│    [推送到手机 /sdcard/Download/]  [安装为系统证书(Root)] │
│    [导出 .cer]  [重新生成 CA]                            │
│    * 未 Root 设备需在「设置 → 安全 → 安装 CA 证书」手动选 │
│                                                          │
│ 3. 设备权限与异常残留清理                                 │
│    当前设备: PJZ110 · Android 15 · Root: 否              │
│    代理状态: 未设置   iptables 链: 无   reverse: 无       │
│    [重新探测]  [一键恢复设备网络]  [查看证书诊断日志]     │
│                                                          │
│ 4. 自家 Flutter Debug 接入助手（可选 · 仅用于未 Root 机） │
│    目标工程: [ 未选择 / 手动选择已导入工程▾ ]             │
│    ☑ android/app/src/debug/.../network_security_config   │
│    ☐ lib/main.dart Debug HttpOverrides 代理注入           │
│    [复制 XML 模板]   [复制 Dart 模板]                     │
└──────────────────────────────────────────────────────────┘
```

### 3.4 与 `启动配置` / `运行会话` 的零耦合边界

为保持物理分离，**不在** `ProjectWorkspace.vue` 和 `SessionWorkspace.vue` 中强耦合抓包启停状态：

- `启动配置` 维持纯粹的 Flutter 运行配置（仅在「启动参数」中由开发者按需填入 `--dart-define=KITOVA_HTTP_PROXY=127.0.0.1:8899`）；
- `运行会话 → 网络` 维持纯粹的 Dart VM Service `ext.dart.io.getHttpProfile` 探针，零额外副作用；
- 唯一跨区域提示是全局安全阀：**当设备残留代理 / `iptables` 规则时，宿主标题栏右侧 `badge` 显示 `代理已挂载 · 需恢复`**（并在 `工作台` 的 `WorkflowBar` 状态栏同步显示可选恢复提示）。

---

## 4. 两档真机采集模式与自动降级规则

> 注：Dart VM Service 探针保留在 `调试 → 运行会话 → 网络` 中，不混入独立 `抓包` 工作台。

| 模式 ID            | 界面名称      | 适用设备                         | 适用构建                        | 依赖改动                                                   | 覆盖范围                                                                                        |
| ------------------ | ------------- | -------------------------------- | ------------------------------- | ---------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `usb-proxy`        | **USB 代理**  | 未 Root / Root 真机              | 自家 Debug / 测试包             | Debug 配置信任用户 CA；抓 `dart:io` 需可选 `HttpOverrides` | 走系统代理的 HTTP/HTTPS（OkHttp / WebView / 原生 SDK）+ 注入后的 `dart:io`                      |
| `root-transparent` | **Root 透明** | **已 Root 测试机** / Root 模拟器 | `Debug` / `Profile` / `Release` | 无需改动                                                   | TCP 80/443 全流量（含不走代理的 `dart:io` 与原生 SDK；不含自定义端口、UDP/QUIC 及 SSL Pinning） |

### 4.1 `auto`（自动模式）决策顺序

1. 对目标 Android 设备执行 Root 探测（`id` → `adb root` → `su -c id`）；
2. **有 Root** → 默认启用 **`root-transparent`**（若挂载 `iptables` 失败则自动降级到 `usb-proxy` 并给出明确中文提示）；
3. **无 Root** → 自动选择 **`usb-proxy`**（推送/提示用户 CA 证书状态，在状态栏清晰提示「当前未 Root · 仅系统代理，Flutter `dart:io` 需配置 Debug 代理注入或使用调试会话内的网络探针」）；
4. **仅支持 Android 设备**：桌面端/Web 设备不列入设备级抓包候选列表。

---

## 5. 技术架构与纯 Rust 模块划分

在 `plugin-sdk/market/packages/flutter-packager-src/native/flutter-sidecar/src/` 新增 `capture/` 模块，与现有 `adb.rs`、`session.rs` 复用基础工具：

```text
native/flutter-sidecar/src/capture/
├── mod.rs         # CaptureManager 全局状态、会话编排与 cleanup() 退出钩子
├── store.rs       # 线程安全 FlowStore（FIFO 5000 条、单方向 2MB 截断、增量游标）
├── ca.rs          # 本机 CA 生成/加载、DER(.cer) 导出、subject_hash_old 计算
├── device_net.rs  # adb reverse、http_proxy、Root 探测、系统 CA（含 APEX + nsenter）、iptables 链、残留记录
├── proxy.rs       # 基于 hudsucker 的 HTTP/HTTPS MITM 代理核心
├── bridge.rs      # 透明重定向桥（TLS ClientHello SNI 解析 + HTTP Host 改写）
└── export.rs      # HAR 1.2 / JSON / cURL 序列化与可选脱敏导出
```

### 5.1 Rust 依赖选型（已确认：`hudsucker`）

- **MITM 代理核心**：选用成熟的 **`hudsucker`**（基于 `hyper` + `rustls`），直接处理 HTTP/1.1、HTTP/2、WebSocket 升级与 TLS 证书动态签发边界。
- **异步运行时**：`tokio`（仅启用 `rt-multi-thread` / `net` / `io-util` / `sync` / `time` 最小特性）。
- **证书生成与哈希**：`rcgen` + `x509-parser` + `md-5`（纯 Rust 实现 `subject_hash_old`，不依赖 OpenSSL 动态库，保持跨平台静态编译简单）。
- **体量控制**：继续沿用 `Cargo.toml` 的 `strip = true`、`lto = true`、`codegen-units = 1`；引入后实测并记录 `flutter-sidecar.exe` 体积变化（远小于 Python + mitmproxy 的 43–71 MB）。
- **启动隔离**：仅在首次调用 `capture_start` 时惰性初始化 `tokio` runtime 与监听端口；日常仅使用调试/打包的用户**零启动开销**。

---

## 6. JSON-RPC 契约草案

保持与现有 [main.rs](file:///d:/00Development/01MyProject/02projects/tools/Kitova/plugin-sdk/market/packages/flutter-packager-src/native/flutter-sidecar/src/main.rs) 一致：**命令名 `snake_case`，JSON 字段名 `camelCase`**。

| RPC 方法                 | 入参摘要                                                                | 返回摘要                                                                                                                           |
| ------------------------ | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `capture_status`         | `{ serial?, projectPath? }`                                             | `{ engineRunning, mode, port, bridgePort, device, rootMode, certState, proxyState, transparentState, dirtyDevices, projectHooks }` |
| `capture_probe_device`   | `{ serial }`                                                            | `{ serial, sdk, release, rootMode, hasApexCacerts, hasSystemCert, currentProxy, hasTransparentChain, activeReverses }`             |
| `capture_start`          | `{ serial?, mode, port?, transparent?, pushCert?, installSystemCert? }` | `{ status, warnings }`                                                                                                             |
| `capture_stop`           | `{ serial? }`                                                           | `{ status, cleaned, warnings }`                                                                                                    |
| `capture_poll`           | `{ sinceSeq?, limit? }`                                                 | `{ seq, total, events: [{ kind: "upsert" \| "remove", flow }] }`                                                                   |
| `capture_detail`         | `{ id }`                                                                | `{ flow, reqBodyBase64, respBodyBase64, reqTruncated, respTruncated }`                                                             |
| `capture_clear`          | `{}`                                                                    | `{ ok: true }`                                                                                                                     |
| `capture_export`         | `{ format: "har" \| "json", ids?, redact? }`                            | `{ path, count, bytes, redacted }`                                                                                                 |
| `capture_cert_info`      | `{ regenerate? }`                                                       | `{ hash, subject, notAfter, sha1, pemPath, cerPath }`                                                                              |
| `capture_cert_push`      | `{ serial, installSystem }`                                             | `{ ok, mode, message }`                                                                                                            |
| `capture_cleanup_device` | `{ serial }`                                                            | `{ ok, clearedProxy, removedReverses, droppedChain, message }`                                                                     |

> **说明**：`capture_*` 命令与现有 `session_network_*` **完全独立**，不共享后端记录仓库或前端状态。

### 6.1 脱敏导出规则（`redact: true`）

- 默认 `redact: false`（保留原始报文便于排查与重放）；
- 开启 `redact: true` 时，`export.rs` 导出前深拷贝脱敏：
  - **Headers**：`Authorization`、`Proxy-Authorization`、`Cookie`、`Set-Cookie`、`X-Api-Key`、`X-Auth-Token`（大小写不敏感）值替换为 `***REDACTED***`；
  - **Query / Form / JSON 字段**：键名匹配 `password`、`passwd`、`secret`、`token`、`access_token`、`refresh_token`、`id_token`、`api_key`、`apikey`、`client_secret`（大小写不敏感）时，字符串值替换为 `***REDACTED***`；
  - 导出结果 JSON/HAR 顶层附带 `comment` / `_redacted: true` 标记，避免误认未脱敏原包。

---

## 7. 自家 Flutter App 一次性 Debug 接入约定

仅用于**未 Root 真机**通过 `usb-proxy` 抓取 HTTPS 流量，所有改动严格隔离在 Debug 构建，不影响 Release 安全策略。

### 7.1 Android Debug `network_security_config.xml`

路径：`android/app/src/debug/res/xml/network_security_config.xml`（并在 `android/app/src/debug/AndroidManifest.xml` 的 `<application>` 上添加 `android:networkSecurityConfig="@xml/network_security_config"`）：

```xml
<?xml version="1.0" encoding="utf-8"?>
<network-security-config>
    <base-config>
        <trust-anchors>
            <certificates src="system" />
            <certificates src="user" />
        </trust-anchors>
    </base-config>
</network-security-config>
```

### 7.2 Dart `HttpOverrides`（可选，仅 `kDebugMode`）

当 `flutter-packager` 启用 `USB代理` 启动会话时，自动附加 `--dart-define=KITOVA_HTTP_PROXY=127.0.0.1:8899`。项目 `main()` 启动前可按需读取：

```dart
import 'dart:io';
import 'package:flutter/foundation.dart';

class _KitovaDebugHttpOverrides extends HttpOverrides {
  _KitovaDebugHttpOverrides(this.proxy);
  final String proxy;

  @override
  HttpClient createHttpClient(SecurityContext? context) {
    final client = super.createHttpClient(context);
    client.findProxy = (_) => 'PROXY $proxy';
    // 仅在显式注入了本机抓包代理且为 Debug 模式时放行抓包 CA
    client.badCertificateCallback = (_, __, ___) => true;
    return client;
  }
}

void setupKitovaDebugProxy() {
  const proxy = String.fromEnvironment('KITOVA_HTTP_PROXY');
  if (kDebugMode && proxy.isNotEmpty) {
    HttpOverrides.global = _KitovaDebugHttpOverrides(proxy);
  }
}
```

> `CaptureSetupDrawer.vue` 会自动检测当前工程是否已包含上述文件/片段，并提供一键复制按钮；**插件默认不自动修改用户业务源码**。

---

## 8. 安全边界、异常残留自愈与数据隐私

1. **CA 私钥隔离**：持久化在插件用户数据目录（Windows 下为 `%APPDATA%/app.kitova.desktop/plugin-data/flutter-packager/capture/`，与具体 Flutter 项目解耦），绝不写入项目仓库或导出文件。
2. **残留记录与自愈（`capture-dirty.json`）**：
   - 在向设备写入 `http_proxy`、`adb reverse` 或 `iptables` 链 **之前**，先将 `{ serial, proxyPort, bridgePort, chainName, modifiedAt }` 落盘；
   - 正常 `capture_stop` 或 `sidecar` 退出钩子（`main.rs` 的 `capture::cleanup()`）清理成功后删除对应条目；
   - 若遭遇插件强杀、电脑休眠断线，下次打开插件时自动读取 `capture-dirty.json` 并在宿主标题栏右侧 `badge` 点亮 **`代理已挂载 · 需恢复`**，点击进入 `抓包` 视图（或通过警示按钮）即可一键清理恢复。
3. **iptables 幂等清理**：统一使用独立链名 `kitova_cap_redir`（区别于 `ApkCaptureStudio` 的 `apkcap_redir`，避免互踩），每次启用前先执行清理再挂载。
4. **敏感信息保护**：抓取的 Header/Body 仅驻留内存，不写入常规运行日志；HAR/JSON 导出前给出明文敏感数据提示，仅在用户主动点击导出时落盘。
5. **权限最小化**：沿用 `flutter-packager` 现有 `native`、`storage`、`clipboard:write` 权限，**无需为宿主新增 IPC 命令或 ACL 权限**。

---

## 9. 分期落地计划与验证矩阵

### Phase 1：宿主标题栏入口骨架 + CA / 设备网络底座 + 脱敏导出

- [x] 新增 `HostView = "workbench" | "capture"`，在 `FlutterPackagerView.vue` 的 `syncChrome()` 中启用 `window.KitovaChrome.setState({ tabs: [{ id: "workbench", label: "工作台" }, { id: "capture", label: "抓包" }], activeTab })` 并监听 `onTab`（**宿主零改动，原有 `WorkflowBar` 零改动**）；`capture` 视图全宽独立挂载（无项目侧栏、无 `WorkflowBar`），并切换专属 `footerItems` / `badge`。
- [x] 新增独立 `useDeviceCapture.ts` 与 `CaptureWorkspace.vue`（复用纯展示组件 `JsonTreeView.vue` / `NetworkBodyViewer.vue`，不耦合 `useFlutterNetwork.ts`），补齐 `概览`、`请求参数`、`响应结果`（含图片预览）、`请求头/响应头`、`原始数据（Hexdump）`、正文搜索、`复制 cURL`、`HAR 1.2 / JSON` + **`脱敏导出`**。
- [x] 新增 `capture/ca.rs`、`capture/device_net.rs`、`capture/export.rs` 与单元测试（涵盖 `subject_hash_old` 校验、Android ≤13 / Android 14+ APEX 证书脚本构造、iptables 命令拼装与清理、`capture-dirty.json` 读写、脱敏规则全覆盖）。
- [x] 落地 `CaptureSetupDrawer.vue` 与异常残留安全阀（标题栏 `badge` 警示 + 一键恢复按钮）。

### Phase 2：`hudsucker` 代理核心 + 透明重定向桥

- [x] 引入 `hudsucker` + 精简 `tokio`，新增 `capture/store.rs`、`capture/proxy.rs`、`capture/bridge.rs` 与单元测试（SNI 解析 + HTTP 绝对地址改写 + 截断与 FIFO 淘汰 + 增量游标）。
- [x] 接通 `usb-proxy` 与 `root-transparent` 完整会话编排及 `auto` 模式自动降级。
- [x] 实测 release 产物增量体积：`flutter-sidecar.exe` `1.62 MB → 7.00 MB`（`+5.38 MB`）；规范化插件包 `flutter-packager-2.4.0.zip` `756 KB → 3.04 MB`（`+2.28 MB`），远小于 Python + mitmproxy 的 `43.6 MB / 71 MB`。

### 验证矩阵

| 场景              | 目标设备                                   | 验收标准                                                                                                                           |
| ----------------- | ------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------- |
| 无项目独立进入    | 任意（未选中工程）                         | 点击宿主标题栏 **`抓包`** 即可进入全宽独立工作台（无侧栏、无 `WorkflowBar`），刷新在线 Android 设备、开启抓包                      |
| USB 代理（HTTPS） | 未 Root 真机 + 自家 Debug 接入             | `adb reverse` 直连抓到 `dart:io` 与 WebView/OkHttp 请求；停止后 `http_proxy` 完全清空                                              |
| Root 透明抓包     | Root 测试机 / Android 14+ 模拟器           | APEX 系统证书生效，`iptables` 透明桥捕获 Release 包 `dart:io` 80/443 HTTPS 流量；停止后链与 reverse 清空                           |
| 脱敏导出          | 任意已捕获请求                             | 默认导出保留原值；勾选「脱敏导出」后 `Authorization`/`Cookie`/Token 字段全部替换为 `***REDACTED***`，HAR 可在 Chrome DevTools 打开 |
| 异常强退恢复      | 任意设备                                   | 强杀 sidecar 后重启插件，标题栏 `badge` 提示残留且提供一键恢复，点击后设备恢复直连上网                                             |
| 调试网络无回归    | 未 Root 真机 Debug                         | 原有 `工作台 → 调试 → 运行会话 → 网络` 与 `WorkflowBar` 行为、外观、性能零变化                                                     |
| UI 主题与窄窗     | `1080×720` / `1360×860` + 浅/深色/液态玻璃 | 宿主标题栏 `[工作台][抓包]` 与全宽抓包区无溢出裁切；JSON/Hexdump/图片区实色可读，符合 `kitova-module-ui`                           |
| 包体与门禁        | 构建产物                                   | 记录 `flutter-sidecar.exe` 增量；`cargo test`、`vitest`、`pnpm run check:plugins` 全部通过                                         |

---

## 10. 已确认决策记录

| 决策项               | 结论                                                                                                                                                                                                                                                             |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **主入口位置**       | **Kitova 宿主窗口标题栏（`chrome: "host"` 的 `host-tabs` 槽位）**，新增平级标签 **`[工作台] [抓包]`**；通过现有 `window.KitovaChrome.setState / onTab` 实现，**宿主零改动**；切到 `抓包` 后全宽独立展示（无项目侧栏、无 `WorkflowBar`），与 Flutter 工程物理分离 |
| **导出脱敏策略**     | HAR 1.2 / JSON 导出默认保留原始 Header，提供显式可选的 **「脱敏导出」** 开关                                                                                                                                                                                     |
| **Phase 2 代理核心** | 引入成熟的纯 Rust MITM 代理 **`hudsucker`**（基于 `hyper` + `rustls`），配合 `rcgen` / `x509-parser` / `md-5`                                                                                                                                                    |
