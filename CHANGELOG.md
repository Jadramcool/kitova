# 变更日志

本文件记录 Kitova 的所有重要变更。

> 2026-11-28 起项目统一使用 **Kitova** 品牌。

格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
版本号遵循[语义化版本](https://semver.org/lang/zh-CN/)。

## [Unreleased]

## [0.2.0-beta.5] - 2026-12-17

### 新增

- **无头插件动作（Headless Action）**
  - 普通插件的 `action` 可声明 `headless: true` 与专用 `entry`，宿主创建隐藏
    WebView 执行，不打开可见窗口、不抢焦点
  - 插件通过 `KitovaAction.onRun` 的返回值或 `KitovaAction.respond(requestId, result)`
    回传 `{ ok, message }`；15 秒内无结果视为超时
  - 新增 `plugin_action_result` 能力桥命令，仅无头动作窗口且请求 ID 与插件匹配时可用
  - 隐藏窗口使用 `plugin-{id}:action-{request}` 身份，仍按 Feature 权限执行能力校验
- **动态入口与场景切换插件**
  - `dynamicFeatures` 后台页 + `KitovaDynamicFeatures.register`；条目进入工具箱 / 命令面板 / 快捷面板
  - 新市场插件 `scene-switcher` 1.0.0：场景配置、启动/关闭进程、两阶段关闭、保护黑名单、撤回恢复
  - 场景启动通过短命启动助手脱离 sidecar 进程树，宿主回收 sidecar 时不会误杀已启动软件
- **插件运行状态与资源占用**
  - 新增 `plugin_runtime_status`：可见窗口、后台窗口、sidecar、WebView2 进程树的内存与 CPU
  - 新增独立「资源监控」一级页面（左侧导航）：汇总运行中 / 后台运行插件与内存 / CPU / 进程，支持状态筛选、窗口类型标识与 2 秒自动刷新；插件页保持管理职责
  - 资源监控页支持行内「关闭」：关闭插件全部窗口与 sidecar，保留授权和启用状态
- **快捷面板缓存**
  - 应用与工具索引写入本地缓存，首次打开立即显示上一次结果，不再出现加载骨架屏；后台静默刷新
- **插件图标重构与自定义图标**
  - 全部插件 / 功能图标重绘为扁平、拟物与液态玻璃风格的深浅两套 SVG
  - 插件页支持上传 PNG / JPEG / WebP / SVG 自定义图标并一键恢复默认
- **皮肤与主题热插拔**
  - 新增亚克力、液态玻璃皮肤，保留默认主题与深浅切换
  - 设置页支持导入 JSON 自定义主题并即时应用，校验并过滤危险的 CSS 令牌

### 优化

- **宿主性能与资源占用**
  - `runtime_stats`、`dev_metrics` 与剪贴板命令改为 `async fn` + `spawn_blocking` 异步执行，消除主线程/命令线程阻塞
  - 前台窗口追踪改为 `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` 事件驱动；`glow` 收窄钩子事件并跳过边框重绘
  - `system_info` 缓存静态硬件元数据与显示刷新率并保留首次 CPU 基线；`script_runner` 缓存解释器路径；`dynamic_features` 与 `market` 增加磁盘缓存校验
  - 前端修复主视图 `KeepAlive` 缓存与脏标记按需刷新，定时器统一接入 `visibilitychange` 启停，列表重排读写分离并移除 `.card` 嵌套 `backdrop-filter`
- **包体拆分与进程树回收**
  - `ToolIcon` 禁用内联 SVG，改为 88 个独立静态 SVG 资源按需加载（`ToolIcon.js` 123.4 KB → 12.74 kB）
  - `pinyin-pro` 改为按需懒加载异步分包（`QuickLauncher.js` 328.4 KB → 33.75 kB）
  - 速记贴图改为外置 `quick-note-images/` 文件与 `quick-note-image://` 协议按需提供，自动迁移旧版内联 Base64 并清理无用贴图
  - Windows 子进程绑定 `JobHandle`（`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`），优先通过 `TerminateJobObject` 回收整棵进程树

### 修复

- 修正 Windows 下 `plugin://localhost` 与 `http://plugin.localhost` 页面加载匹配
- 隐藏动作 / 动态后台窗口按插件子窗口身份放行静态资源
- 加固插件静态资源路径边界校验（拦截 UNC/设备路径与任意 CORS）、功能权限回滚与多窗口 sidecar 回收保护
- 市场安装增加流式大小限制、短读校验、取消状态清理与全窗口关闭保护；速记损坏文件自动备份，剪贴板黑名单前置并修正去重与统计边界

## [0.2.0-beta.4] - 2026-12-14

### 变更

- **宿主与插件拆成两个发布单元**
  - 新增 `check:host` / `check:plugins`，`pnpm run check` 保持聚合门禁
  - 宿主与插件测试、lint 配置拆分；CI 在同一个必需检查内分两步执行
  - 新增 `check_versions.py --scope host|plugins` 与 `apiVersion` / `minHostVersion`
    兼容校验
- **市场产物锁与独立 Market Build**
  - 新增 `plugin-sdk/market/artifact.json`：宿主版本、index 哈希与插件源码摘要
  - ZIP 固定时间戳与条目顺序，生成的 JSON / plugin.json 统一 LF
  - 宿主 `beforeBuildCommand` 校验市场锁；新增 `Market Build` 工作流构建并上传
    `plugin-sdk/market` artifact
- **市场可靠性**
  - 按 SemVer 判断更新；市场版本较低时显示“本地较新”，不诱导降级
  - 安装时校验包内 `plugin.json.version` 与市场条目一致
  - 流式下载进度、下载阶段取消、单任务互斥，新增
    `market_install_status` / `market_install_cancel`
  - 每个市场源缓存最近一次成功索引，拉取失败时回退并标记缓存时间

### 修复

- 发布工作流删除没有 tag ref 的 draft Release 时返回 422
- 更新清单改用浏览器下载 URL，避免经系统代理时 GitHub API 资产地址返回 403
- Windows CI 预取 sys-ai sidecar 依赖，修复离线检查缺少 `if-addrs`
- 市场构建在 GitHub Windows runner 上的 Python 中文输出编码崩溃
- 源码摘要改为换行无关，修复 CRLF 工作树与 LF CI 检出不一致

## [0.2.0-beta.3] - 2026-12-14

### 新增

- **系统与 AI 监控 1.4.0（新市场插件）**
  - CPU / GPU / 内存 / 网络 / 磁盘实时采样，聚合 DeepSeek、OpenCode Go、Antigravity 配额，原生 sidecar
  - 按需启用的手机局域网视图，启动时生成一次性访问令牌，默认不监听端口
  - 手机端横屏单屏展示、竖屏视口 CSS 自动旋转、沉浸式布局、一键全屏与 OLED 防烧屏
- **Flutter 调试工作台 2.2.0 / 2.3.x：ADB 无线调试**
  - 内置 ADB 无线调试抽屉：Platform-Tools 检测、USB / Wi-Fi 设备列表、配对码配对、mDNS 自动发现与连接
  - Android 11+ 支持官方 `WIFI:T:ADB` 扫码配对，密码只驻留 sidecar 内存，二维码约 2 分钟有效
  - ADB 仅开放固定操作白名单，地址参数校验，配对输入加固；连接成功后自动刷新并选中无线真机
- 快捷面板支持已安装、已授权插件由宿主按需启动隐藏 provider 并注册实时结果。输入 query 会转发给插件，结果按来源展示；选择后只把插件内结果 ID 交回发布结果的插件页面。
- 本地搜索 0.5.0 通过 `launcherProvider` 提供后台实时结果，无需先打开本地搜索窗口。新增权限 `launcher:provide`，升级后需重新授权；接入见[开发指南](docs/PLUGIN_LAUNCHER_RESULTS.md)。

### 变更

- **快捷面板外观与结果层级**
  - 收紧快捷面板外壳、结果分组与键盘选中态视觉
  - 插件实时结果限制数量并统一移到固定项与 Kitova 工具之后
- **Flutter 调试工作台 2.1.0：独立顶部工作流栏**
  - 将调试、打包和 Git 从宿主标题栏移入插件独立顶部工作流栏，三个主模式始终完整可见
  - 选中模式使用高对比整块状态，项目信息、运行状态、刷新与主操作集中在同一工作流栏
  - 宿主标题栏只保留产品身份、版本、运行状态、置顶和窗控
  - 重新整理工作台壳层，左侧项目栏与主画布在工作流栏下方独立布局
  - 1360×860 与 1080×720 浅色/深色 Visual QA 通过，无标题与支持宽度溢出问题
- **Flutter 调试工作台 2.0.0：三工作流重构**
  - 一级入口收敛为调试、打包和 Git，宿主标题栏直接承载 `Ctrl+1/2/3` 切换
  - 调试配置、运行会话和测试合并为调试工作区，删除重复工程状态栏并折叠高级启动参数
  - 构建任务与打包合并为单一打包流程，统一平台配置、任务日志和产物管理
  - Git 页独立承载 Fetch、Pull、Commit、Push 和分支切换，移除全局默认 Push
  - 测试降为调试次级视图，自定义命令降为 Git 旁的仓库工具并增加实时任务输出
- **Kitova 0.1.0 干净基线**
  - 项目从 Kitova `0.1.0` 重新开始，不包含旧品牌兼容或数据迁移
  - 产品名、Rust crate、npm 包名、托盘、标识和界面文案统一为 Kitova
  - 官方插件全部使用 Kitova 全局对象、事件和桥脚本路径

### 修复

- **系统与 AI 监控手机端**
  - 修复局域网视图启动后无法连接的问题，恢复令牌与静态资源鉴权链路
  - 手机端从竖屏重排改为横屏单屏版式，避免内容超出视口
- **ADB 无线调试**
  - 延长宿主 `native_call` 对 ADB 长操作的超时，避免配对 / 连接被提前中断
- **Flutter 调试工作台 1.1.4：项目 SDK 与 Android 跨盘构建兼容**
  - SDK 解析新增项目 `android/local.properties` 的 `flutter.sdk`，避免 monorepo 子工程错误落到 PATH SDK
  - Windows 下 Pub 缓存与项目跨盘时自动关闭 Kotlin 增量编译，规避第三方插件 Kotlin 缓存失败
- **插件扫描忽略升级备份目录**
  - `plugins/<id>-...-backup-*` 不再作为损坏插件进入加载失败列表
  - 插件升级备份可保存在应用数据目录的 `plugin-backups/` 下，不影响插件扫描
- **Flutter 调试工作台 1.1.3：Android 旧工具链兼容**
  - 读取 Flutter SDK 的 Gradle / AGP / Kotlin 支持阈值，仅在项目工具链低于阈值时自动追加 Android 依赖校验跳过参数
  - 已使用 `lark-flutter` 的 Gradle 8.11.1、AGP 8.9.1、Kotlin 2.1.0 验证 Release APK 构建成功
- **Flutter 调试工作台 1.1.2：项目 NSIS 参数契约兼容**
  - 自动识别 `Version + BuildNumber` 型项目脚本并按命名参数调用，避免 `VIFileVersion` 收到带 `+` 的完整版本
  - 兼容项目脚本输出到 `build/bin`，自动回收并规范化到配置的 installer 输出目录
- **Flutter 调试工作台 1.1.1：Windows NSIS 工具链与项目脚本兼容**
  - 自动查找 PATH、系统安装和 Tauri 下载的 `makensis.exe`
  - 复用项目 `build_nsis.ps1` 时通过 `MAKENSIS` 注入解析结果
  - 修复项目脚本收到 `Version / EnvName / OutputDir` 参数后无法拆分构建号或忽略输出目录的问题
  - 已实际生成 `1.0.0+26112813 / preview` NSIS 安装包
- **默认插件市场随安装包分发并在启动时自动恢复**
  - `index.json` 与 `packages/*.zip` 纳入 Tauri 安装资源
  - 启动时按内容差异原子同步到 APPDATA，干净安装和升级后都不会出现默认市场为空
  - `make_demo_market.py` 保留为开发态打包与即时同步工具
- **Flutter 调试工作台 1.0.4：停止会话后的配置入口**
  - 会话停止、自然结束或启动失败后，运行页显示「返回配置」按钮
  - 返回后保留当前项目、运行环境和启动参数，可直接修改后重新启动
  - 增加停止态、结束态、失败态与运行态导航回归测试

### 新增

- **Flutter 调试工作台 1.0.3：调试运行环境选择**
  - 启动 Debug / Profile / Release 前可选择生产、预发布、测试或自定义运行环境
  - 复用打包页环境配置，自动注入入口文件、Flavor、API Base URL 与 Dart Define
  - 运行环境会覆盖同名的入口、`--flavor` 和 Dart Define 手动参数，启动命令预览与 DAP 请求保持一致
  - Attach 模式不注入启动环境；会话列表与详情显示本次运行环境
  - 新增环境参数合并、持久化归一化和会话启动回归测试

- **快捷面板支持粘贴内容并将输入显式交给插件**
  - 支持从 `Ctrl+V` 捕获文本、JSON、文件和图片，并自动识别内容类型
  - 功能通过 `quickInput` 声明 `text` / `json` / `files` / `images`，快捷面板只展示兼容工具
  - 新增 `quick-input:read` 权限与 `quick_input_take` 一次性能力桥，输入绑定到具体插件功能并在取走后删除
  - JSON 工具 `0.4.8` 支持直接载入文本与 JSON

- **图片工具箱 1.0.0**
  - 支持文件多选、Windows 资源管理器拖放、页面内 `Ctrl+V` 与快捷面板图片输入
  - 提供格式转换、压缩、尺寸调整、旋转翻转、可视化裁剪、文字水印和导出命名
  - 支持原图 / 结果对比、局部滚轮缩放、实时预览、批处理进度与失败隔离
  - 单张保存、目录批量保存和 ZIP 回退；图片只在本机处理

- **Flutter 调试工作台 0.2.25：P2 架构与可靠性收口**
  - 存储反序列化改为字段级深度校验，损坏的命令、环境、设备、launch 和断点记录不再拖垮整个对象
  - 删除旧 `run_*` / `list_installers` 双轨链路，构建、测试、会话和安装包统一走 `task_*`、`session_*` 和 `package_*`
  - 前端拆分命令、Git、launch.json、打包和构建完成同步 composable；Rust 拆出 package、DevTools、网络和源码监听模块
  - 统一提取错误消息、时间/字节/状态格式化、主操作推导等公共方法
  - NSIS 轮询增加 30 分钟总超时、组件卸载中止和 sidecar 错误透传
  - 增加侧栏、打包、构建、会话、项目概览与主操作关键 UI 回归测试

- **Flutter 调试工作台 0.2.16：真实构建环境配置**
  - `prod / preview / qa` 环境分别保存 Flavor、入口文件、API Base URL 和额外 Dart Define
  - 切换环境会实时更新 Flutter 构建参数，不再只改变文件名
  - 自动传入 `--dart-define=ENV=<环境>`，兼容 `assets/config/<env>.json` 环境配置
  - 可选传入 `--flavor`、`--target` 和 `--dart-define=API_BASE_URL=...`
  - 打包页实时显示当前环境参数和最终交付文件名

- **Flutter 调试工作台 0.2.15：规范打包版本与产物命名**
  - 打包版本统一支持 `buildName+buildNumber`，例如 `0.9.9+26111010`
  - Android/iOS 构建自动传递 `--build-name` 与 `--build-number`
  - 构建成功后按 `应用显示名-环境-buildName.buildNumber.ext` 重命名产物
  - 示例：`魔方管家-preview-0.9.9.26111010.apk`
  - Windows NSIS 输出复用同一命名规则，项目自定义 NSIS 脚本的最新安装包也会重命名
  - Flutter 工程版本扫描保留完整版本号和构建号，旧版仅含 buildName 的配置会自动补全

- **Flutter 调试工作台 0.2.14：统一打包工作区**
  - 左侧工具区改为单列纵向布局，`Windows 打包` 合并为统一入口 `打包`
  - 打包页支持 Android APK / AAB、iOS App / IPA、Windows Release 三类平台交付
  - Windows 可勾选构建完成后自动生成 NSIS 安装包，也可使用已有 Release 单独重打安装包
  - 打包平台、产物目标、版本、参数和输出目录按工程持久化，并兼容旧版安装包配置
  - sidecar 默认安装器从 Inno Setup 切换为 NSIS；优先复用项目 `build_nsis.ps1`，否则调用 `makensis.exe`
  - 安装包继续输出到 `installer/out`，构建日志、停止、移除与产物定位复用后台任务中心

- **Flutter 调试工作台 0.2.13：JSON 深层缩进修复**
  - 移除 JSON 树第 3 层后的缩进截断，每个嵌套层级继续按 14px 递增
  - 深层子节点不再与父节点显示在同一水平位置，增加回归测试防止再次退化

- **Flutter 调试工作台 0.2.12：JSON 树节点右键菜单**
  - 网络正文 JSON 节点支持右键复制格式化子树、紧凑子树、节点值、键名与 JSONPath
  - 父节点支持一键展开或折叠当前子树；复制子树不受树视图 200 个可见节点限制
  - 支持 `Shift+F10` / Context Menu 键打开菜单，点击外部、滚动、窗口缩放或失焦时关闭
  - 菜单通过 Teleport 渲染，不受详情滚动容器裁切；复制结果继续走现有剪贴板桥

- **Flutter 调试工作台 0.2.11：网络请求检查器**
  - 网络详情改为“概览 / Headers / 请求 / 响应”，请求与响应正文不再左右挤压
  - 新增递归 JSON 树，支持逐节点展开、全部展开、全部折叠以及格式化 / 原始切换
  - Query String 与 `application/x-www-form-urlencoded` 使用键值列表展示，重复参数不合并
  - 非法 JSON 自动回退原始文本并显示解析错误；二进制正文使用独立状态
  - 正文复制区分格式化 JSON 与原始内容，并显示 sidecar 截断提示

- **Flutter 调试工作台 0.2.10：紧凑启动命令面板**
  - 启动命令面板改为 170–210px 的自适应紧凑高度，默认窗口下明显缩短
  - 缩小的空间由参数表单吸收，底部参数编辑区继续拉伸，不产生新的页面空白
  - 命令仍保持单区域滚动，长命令不会被裁切

- **Flutter 调试工作台 0.2.9：表单对齐与纯命令预览**
  - 启动方式、运行模式改用统一字段容器，修复输入框顶线与切换器不一致
  - 自动热重载改为与其他字段相同的标签和控件结构，三行表单保持列对齐
  - Flutter 工具参数与应用参数编辑区加高，仍随参数区整体滚动
  - 等效启动命令只输出可执行 PowerShell 命令，不再包含 DAP 说明、SDK 注释或兼容提示
  - 移除命令区底部说明文字，复制内容与预览内容保持一致

- **Flutter 调试工作台 0.2.8：设备选择与页面填充**
  - 设备 ID 合并到运行设备下拉项，移除选择器下方单独占行的 ID 提示
  - 启动配置卡片在主工作区内纵向拉伸，参数区按内容限高并内部滚动，命令预览占据剩余高度
  - 修复主工作区下方遗留空白，设备、参数和命令预览在默认及最小窗口下仍保持内部滚动

- **Flutter 调试工作台 0.2.7：启动配置布局收敛**
  - 将常驻底部的 VS Code Launch 配置面板改为项目启动配置标题栏入口和右侧抽屉
  - 默认页只保留启动参数、实时命令预览与工程状态，释放主工作区的纵向空间
  - 抽屉承载配置列表、应用预览、字段统计、兼容诊断、重新导入和打开源文件
  - 应用配置后自动关闭抽屉并回到启动工作区，焦点返回 `launch.json` 入口；支持关闭按钮
    和点击遮罩关闭

- **Flutter 调试工作台 0.2.6：实时启动命令预览**
  - 项目配置中的启动方式、设备、运行模式、入口、SDK、Flutter 参数、应用参数和
    `launch.json` 应用结果变化时，实时推导并展示 Windows PowerShell 等效命令
  - 预览显示工作目录、环境变量、SDK / customTool、`--start-paused` 与程序参数边界，
    支持一键复制；实际执行入口仍是 Flutter Debug Adapter，不会另起 `flutter run`
  - Attach 预览使用 Flutter 当前支持的 `--debug-url`，并对 `flutter attach` 不支持
    Release 模式、应用参数等情况给出明确注释
  - 命令预览固定在启动配置面板底部，配置表单独立滚动；复制内容包含本地环境变量值，
    界面提示分享前脱敏

- **Flutter 调试工作台 0.2.5：VS Code launch.json 完整导入**
  - 从当前工程向上查找最近的 `.vscode/launch.json`，支持多应用仓库根目录配置
  - 解析 JSONC 注释、块注释、尾逗号、多 configurations、compounds 和 inputs
  - 支持 launch / attach、program、cwd、args、toolArgs、env、envFile、vmServiceUri、
    flutterMode、deviceId、noDebug、stopOnEntry、runViaFlutter、customTool 和 SDK 路径
  - 支持 `${workspaceFolder}`、`${workspaceFolderBasename}`、`${pathSeparator}`；
    其他变量原样保留并显示警告
  - 多应用仓库配置会按 `cwd` 自动切换到对应 Flutter 子工程
  - 未支持字段保存在原始 JSON 中并逐项显示，不静默丢弃；compound 和 inputs 也会保留
  - 项目配置页新增 launch 配置列表、应用预览、字段统计、兼容诊断和打开源文件入口

- **Flutter 调试工作台 0.2.4：网络请求面板**
  - 通过 DAP `callService` 调用 VM Service HTTP profiling，自动定位 main isolate 并启用
    `ext.dart.io.httpEnableTimelineLogging`
  - 使用 `getHttpProfile.updatedSince` 增量合并请求，避免每次刷新重复传输完整历史
  - 提供 URL / HTTP 方法 / 2xx / 3xx / 错误状态筛选，以及状态码、耗时和请求时间列表
  - 请求详情提供概览、Request / Response Headers 和 Body，支持复制 URL 与 cURL
  - 正文在 sidecar 侧限制为 256 KiB；支持清空 profiler 记录，失败时保留上一帧数据
  - 明确限制为 Debug 会话中的 `dart:io` HttpClient；Flutter Web、Profile / Release、
    原生 SDK 网络栈和未接入 VM profiling 的请求不会伪造展示

- **Flutter 调试工作台 0.2.3：内嵌 DevTools**
  - sidecar 使用当前项目 SDK 执行 `dart devtools --machine`，解析 `server.started`
    事件获得实际回环地址，并将 DevTools 作为会话详情中的第三个工作区内嵌显示
  - 自动把 DAP 的 WebSocket VM Service URI 转换为 DevTools CLI 可用的 HTTP 地址，
    同时保留 WebSocket URI 供 DevTools 页面连接
  - DevTools 服务按会话复用；VM Service 变化时重启，会话停止、窗口关闭和宿主退出时回收
  - 内嵌页面支持重新加载；启动或加载失败时保留明确错误与“浏览器打开”降级入口
  - 插件 CSP 仅对 `flutter-packager` 放行 `http://127.0.0.1:*` 与
    `http://localhost:*` iframe，其他插件继续维持同源 frame 限制

### 界面与多分辨率

- **Flutter 调试工作台 0.2.2 布局重构**
  - 信息架构改为参考项目的“左侧工作对象、右侧当前上下文”：统一侧栏承载项目树、
    子工程、会话、后台任务和工具入口，右侧使用紧凑工具栏与当前工作区
  - 移除品牌 Hero、项目头、六个顶层工具页签和独立子工程竖栏，消除多层左侧导航
  - 新增项目配置页；点击项目查看设备、运行模式、入口、SDK、参数和工程状态
  - 会话页只保留当前会话的日志与调试，不再重复设备、会话和启动表单元数据
  - 构建任务中心移除内部任务侧栏，直接由统一侧栏选择任务；工具区固定提供运行、测试、
    Windows 打包、Git 和自定义命令入口
  - 启动时自动完成当前项目设备发现，项目配置可直接显示实际设备列表

### 架构与安全

- 插件私有 KV 在 Windows 上改用当前用户 DPAPI 加密落盘，并按插件 ID 派生
  DPAPI entropy；旧版明文 `store.json` 会兼容读取并在首次打开时自动迁移
- 新增插件窗口外壳契约 `window.chrome = native | host | custom`：`host` 由
  `PluginHostView.vue` 提供 36px 标题栏、动态页签、置顶/最小化/最大化/关闭和 Footer，
  插件 iframe 通过注入的 `window.KitovaChrome` 提交标题、徽标、页签、状态和快捷键；
  旧清单继续按 `decorations` 推断 `native` / `custom`
- 二维码 `1.0.4` 与 JSON 工具 `0.4.7` 迁移到 Host Chrome：删除插件自绘标题栏与 Footer，
  页签、窗控和快捷键统一由宿主承载；补齐 iframe 的 `http://plugin.localhost` 加载、
  按插件 ID 注入 `/__kitova/chrome.js`、跨源消息校验与 WebView2 IPC 验证
- Host Chrome 的插件 iframe 在首帧就携带内容 URL，不再等待最大化、置顶和 resize 监听；
  窗口控制状态改为后台并行同步，缩短插件内容开始加载的关键路径
- 二维码 `1.0.5` 修复低完整性 / 受限目录下历史删除和清空报 `os error 5`：
  历史写入增加 `%TEMP%\Low` 回退，并按最近修改时间读取最新副本，避免回退写成功后
  仍读到旧主文件
- 插件窗口改为每插件独立 WebView2 数据目录，`plugin://` 资源请求同时校验路径与窗口 label，避免跨插件读取静态资源和共享 Web Storage；保留标准 `plugin.localhost` URL 以确保 Tauri 窗口 IPC 正常
- 新增 `Feature.entry` 执行路由与 `KitovaFeature` 事件通道；同一入口的多个 module 可无刷新切换
- 能力桥增加 Feature 级 permissions 检查：从工具箱启动功能时按该功能声明的最小权限执行
- 宿主内建工具收敛到 `toolbox/host_tools.rs` 单一注册表，并拆出 `clipboard_window.rs`
- 内建工具窗口前端改为 `src/lib/hostTools.ts` 动态 import 注册
- `plugin.json` 新增 `apiVersion` / `minHostVersion`；扫描、安装和市场索引均校验兼容性
- 新增 `remove_plugin`：关闭窗口、回收 sidecar、删除安装目录与授权记录；默认保留工具箱
  偏好和插件存储，用户也可在确认弹窗中选择一并删除
- 新增插件级启用 / 停用：停用会关闭窗口、注销热键并隐藏其工具，但保留授权和功能开关；
  插件页直接提供启用 / 禁用与卸载操作，状态落盘在 `plugin-state.json`
- 插件目录变更、授权撤销和市场更新时同步重载或关闭已打开窗口
- 功能移出工具箱后立即注销其全局快捷键
- 二维码插件源码中的 QR 组件、纯函数、类型和 `qr-core` 迁入插件源码树，宿主不再引用二维码业务实现
- 插件自绘标题栏增加置顶 / 取消置顶按钮，并修复最小化、最大化和关闭按钮因 origin 判定失败而失效的问题

### 界面与多分辨率

- 新增屏幕级字号舒适档位：根据 `screen.width × devicePixelRatio` 识别 2K / 4K，
  物理宽度达到 2200px 时字号倍率 1.12，达到 3200px 时倍率 1.25
- 图片工具箱、文件工具箱、API 工作台与 Flutter 打包工具统一接入 `initDisplayScale()`，
  `plugin.json` 窗口尺寸和最小尺寸继续保持逻辑像素
- 四个插件的 UI 文本由大量 6–11px 固定字号迁移到 `--kt-fs-xs/sm/md`，
  同时放大图标、行高与必要控件尺度
- 文件工具箱在 4K 下加宽导航/队列列宽；最小窗口时重命名工作区改为上下布局，
  避免横向裁切；图片工具箱最小窗口下收紧队列底栏说明
- 已在 4K 模拟屏幕下验证四个插件默认与最小窗口，2K 根字号为 17.92px、4K 为 20px
- 逐页修正四个工具在窄窗与高字号档位下的布局：侧栏随字号伸缩，刷新按钮固定宽度并禁止竖排，
  面板标题与 Git 元数据标签保持单行；文件工具箱修复窄窗列宽覆盖导致的右栏裁切，
  API 工作台最小窗保留 cURL 导入入口，Flutter 构建/安装包页收紧辅助文案并提供内部滚动
- Flutter 打包工具支持多次导入多个项目并在左侧项目列表分别切换；工作区子工程使用内容区左侧的纵向导航，最小窗口自动收缩为图标列，搜索可命中后代工程并按项目记忆上次选择
- Flutter 运行页修正主区域未撑满导致的大块空白，扩大设备栏并统一工具栏、设备列表、运行配置和日志区的间距
- Flutter 工具改为平台中性的构建入口，新增 Web Release 预设并将 Windows 安装包保留为独立次级工作流
- Flutter 打包工具在工具箱中只暴露一个模块入口，构建、运行、安装包、Git 与命令统一收进同一工具库，移除重复 action
- Flutter 打包工具打开后自动扫描上次选中的默认项目；其他已导入项目仍在首次切换时按需读取
- Flutter 打包工具支持每个子工程独立配置默认打包预设和打包版本；顶部“构建项目”使用默认预设，版本与 Windows 安装包页共享

### 修复

- **API 工作台 1.0.0**
  - 七种 HTTP 方法、Query 参数、请求头、JSON / 文本 / 表单请求体与重定向控制
  - cURL 导入时拆分 Query 参数，发送请求与复制 cURL 统一序列化参数页
  - 请求区与响应区支持拖拽、方向键调整和双击恢复默认高度
  - 最近发送保存响应快照，可同时恢复请求与响应
  - URL 在发送前完成格式、变量和 HTTP(S) 协议校验，错误紧贴 URL 输入框展示
  - 超时、非法地址、非 HTTP(S) 协议和网络连接失败转换为可操作的中文提示，技术细节按需展开
  - 宿主主题变化会同步到已打开和之后打开的插件窗口，插件内容与 Host Chrome 同步切换深浅色

- **文件工具箱 1.0.0：重命名预检与任务可靠性**
  - 重命名冲突改为按目录与文件名判断，不同目录下的同名文件不再误报
  - 模板变量改为单次展开，文件名中的 `{index}`、`$&` 等文本不会再触发二次替换
  - 无效正则、Windows 保留名、控制字符和尾部空格/点在预览阶段直接阻止执行
  - 原生任务进行中锁定队列、工作流切换和关闭操作；哈希/重复扫描失败不再残留旧结果
  - 修复扫描恰好达到文件上限时误报截断；截断与跳过原因改为页面内持续提示
  - 移除与 Host Chrome 重复的插件内 Footer，主操作统一落在各工作流面板，并修正深色主题按钮对比度
  - sidecar 补充扫描上限、目标冲突零改动、非法哈希算法等回归测试

### 新增

- **独立插件：Flutter 调试工作台（0.2.1）**
  - 产品从单一打包器升级为 Flutter 运行、调试、热更新、构建、测试和打包工作台
  - 支持多根目录和多应用仓库；子工程区分应用与库，并恢复项目与子工程选择
  - Flutter SDK 按项目配置、FVM、`FLUTTER_ROOT` 和 PATH 解析，日志展示实际路径与版本
  - 使用 Flutter Debug Adapter 管理真实会话，支持 Debug / Profile / Release、多会话和安全停止
  - 支持手动和保存后自动热重载、热重启、暂停、继续与单步调试
  - 支持调用栈、作用域、变量、表达式求值、只读源码和按项目持久化断点
  - 支持打开当前 SDK 的 DevTools 并连接会话 VM Service
  - 构建改为结构化后台任务，支持多目标、日志分页、取消、产物定位和不同项目并行
  - Windows Job Object 持有完整进程树，窗口关闭或任务取消后不会残留 Flutter、Dart、MSBuild 子进程
  - 测试页发现 `test/**/*_test.dart`，支持运行全部或单文件，并统计通过、失败和跳过
  - Windows 安装器改为后台任务，复用 POS / KDS 安装脚本或生成通用 Inno Setup 模板
  - Git 支持状态、Fetch、Pull --ff-only、Push、全部暂存提交和分支切换

- **独立插件：API 工作台（API Workbench）**
  - 新增 `api-workbench` 市场插件与 Rust HTTP sidecar，Host Chrome 工作台默认 1220×780、最小 940×640
  - 支持七种 HTTP 方法、Query 参数、请求头、JSON / 文本 / 表单请求体与重定向控制
  - 支持环境变量插值、请求保存、最近 50 次历史、响应状态 / 耗时 / 大小 / 响应头与 JSON 格式化
  - 支持 cURL 导入与导出；环境变量、请求与历史使用插件本地存储
  - 限制 HTTP/HTTPS、1–120 秒超时、8 MB 响应体和 10 跳重定向
  - 暴露新建 API 请求与导入 cURL 两个启动器 action

- **独立插件：文件工具箱（File Toolkit）**
  - 新增 `file-toolkit` 市场插件与 Rust sidecar，Host Chrome 工作台默认 1160×740、最小 900×620
  - 支持文件多选与文件夹递归扫描、扩展名过滤，默认上限 10,000 个文件
  - 批量重命名支持模板变量、序号、大小写、文本/正则替换、冲突预览、失败回滚与最近一次撤销
  - SHA-256 / SHA-512 流式计算，显示完整路径、大小、相同哈希标记并支持复制
  - 重复文件先按大小分组，再以 SHA-256 确认；只读扫描，不自动删除
  - 文件选择、哈希和递归扫描纳入宿主 180 秒长任务超时；sidecar 拒绝 Windows 非法文件名与已存在目标
  - 暴露批量重命名、文件哈希、查找重复文件三个启动器 action

- **独立插件：图片工具箱（Image Toolkit）**
  - 新增 `image-toolkit` 市场插件，Host Chrome 工作台，默认 1180×760、最小 900×620
  - 支持多选 / 拖放 / Ctrl+V 导入，批量 PNG、JPEG、WebP 压缩和格式转换，GIF、BMP、SVG 转 PNG
  - 支持百分比、长边和指定画布尺寸缩放，0/90/180/270 度旋转、水平/垂直翻转
  - 支持原图拖拽裁剪，内置 1:1、4:3、3:2、16:9、9:16 比例
  - 支持九宫格文字水印、模板/序号命名、原图与结果对比、单张保存和多张 ZIP 导出
  - 图片仅在本机处理；插件只申请 `storage` 保存处理设置，不保存图片或历史
  - 暴露压缩、转 WebP、缩放、裁剪、水印五个启动器 action

- **本地开发市场收敛**
  - 当前市场上架 `json-formatter@0.4.7`、`image-toolkit@0.1.2`、`file-toolkit@0.1.2` 与 `flutter-packager@0.2.25`，其余插件源码保留但不上架
  - `make_demo_market.py` 改为以 `index.json` 为白名单，只构建和分发当前引用包，
    并自动清理未引用 ZIP
  - 新增插件市场开发文档，明确当前本地模式、维护流程，以及 SemVer 更新、缓存、
    事务化安装、回滚与签名等后续规划

- **独立插件：文本工具（TextKit）**
  - 新增 `text-kit` 市场插件，提供 Base64 / URL / HTML 编解码、SHA-256、JWT 与 URL 解析、
    时间戳转换、UUID，以及一次生成五种常用命名格式（每种格式独立展示和复制）
  - Host Chrome 双栏工作区，输入实时转换；默认 1040×720、最小 800×560
  - Base64 解码、URL 解码、JWT 解析、时间戳、UUID、SHA-256 暴露为启动器 action，
    只负责打开对应功能；插件不读取剪贴板，仅写入用户主动复制的结果；输入与历史不落盘

- **统一右键菜单**
  - 主窗口、输入面板和全部插件窗口接管浏览器右键，不再出现 WebView2 默认菜单
  - 输入区域提供撤销、剪切、复制、粘贴和全选；启动器条目提供打开、固定和复制名称
  - 插件宿主自动注入 `window.KitovaContextMenu`，第三方插件可注册上下文相关菜单项
  - 菜单支持禁用、危险操作、选中标记、快捷键提示、分隔线和键盘导航

- **启动器：开始菜单应用**
  - 无显式功能插件自动生成的打开动作改为直接使用插件显示名；JSON 工具在启动器中显示为
    `JSON`，不再显示为“打开JSON工具”
  - 自定义输入面板热键升级为独立全局启动器，搜索 Windows 开始菜单应用和 Kitova 工具；
    主窗口 `Ctrl+K` 继续保持只处理 Kitova 工具的独立命令面板
  - 第一阶段扫描当前用户和公共开始菜单 `.lnk`，过滤卸载器 / 帮助 / 文档类噪音；
    索引十分钟内复用，应用索引与固定 / 最近使用状态分文件原子落盘
  - 支持中文、英文、拼音全拼与首字母搜索，固定项和最近使用优先；`Enter` 通过
    Windows Shell 启动，`Ctrl+P` 可固定应用或 Kitova 工具，`Ctrl+R` 重新扫描
  - 空查询和搜索均使用紧凑图标卡片；快捷方式真实图标由 Windows Shell 提取并随索引缓存；
    Kitova 工具区改为两行，应用和工具固定项统一收进底部「固定入口」
  - 方向键按当前网格换行，并可连续在应用、工具和固定入口三个区域间移动
  - 启动器在后台预热索引；开始菜单移除或快捷方式失效时返回可理解的错误，不静默失败

- **系统工具：速记**
  - `plugin:system:quick-note` 从占位 widget 升级为独立 module：860×620 置顶便签，
    关闭即隐藏，再次打开瞬时恢复；默认 `Ctrl+Alt+N` 全局切换，可另行改键
  - 支持多条文字速记、搜索、自动保存、`Ctrl+N` 新建、`Ctrl+Enter` / `Esc` 收起
  - 编辑区可直接 `Ctrl+V` 粘贴截图、拖入图片或选择文件；仅接受常见位图格式，
    单张 8 MB、单条最多 12 张
  - 语音输入调用 Windows 本机 `System.Speech`，最长等待 15 秒，识别结果插入光标位置，
    不依赖 WebView 麦克风权限或云端服务
  - 文本与贴图原子落盘在 `quick-notes.json`；速记命令只授权宿主窗口，不向插件暴露
  - 老配置的 `featureHotkeys` 会执行一次幂等迁移，补齐 `Ctrl+Alt+N/T/R`；用户改过的键不覆盖，
    清空后也不会在重启时再次补回
  - 标题与正文拆成独立字段：标题可单独编辑、搜索和排序展示；旧版本数据缺少标题时自动回退为空标题，
    正文与贴图保持兼容
  - 正文改为 Markdown：提供格式工具栏与安全预览，支持标题、强调、代码、列表、引用、链接和表格；
    原始 HTML / 危险协议 / 远程图片不会执行或加载
  - 新增三种可切换视图：源码、实时分栏、类似 Typora 的单区域即时渲染；
    `Ctrl+1/2/3` 切换，即时编辑结果仍序列化为 Markdown 保存
  - 修复速记窗口最小化后热键只能“显示已打开”却不恢复到前台的问题；计时器、脚本运行、
    剪贴板历史与系统信息窗口同步采用 `unminimize + show + focus`

- **系统工具：计时器**
  - `plugin:system:timer` 升级为独立 module：包含番茄钟、倒计时、秒表三种模式，
    默认 `Ctrl+Alt+T` 打开
  - 番茄钟支持可调专注 / 短休 / 长休时长、长休间隔、自动接续和完成轮次统计
  - 倒计时支持时分秒输入与常用预设，最长 24 小时；暂停 / 继续保留剩余时间
  - 秒表支持开始 / 暂停 / 重置与分段计次
  - 到期提醒由宿主后台线程负责，关闭窗口或宿主重启后仍可恢复；使用 Windows
    系统通知，并通过 `timer://finished` 通知页面同步状态
  - 计划原子落盘 `timer-schedule.json`；通知开关可在运行中切换并重新登记剩余计划

- **系统工具：脚本运行**
  - `plugin:system:script-runner` 升级为独立 module：1000×720 代码编辑器 + stdout / stderr
    分流输出，默认 `Ctrl+Alt+R` 打开
  - 自动探测 Python（含 `py -3` 回退）、Node.js、Windows PowerShell / PowerShell 7，
    展示可用状态与版本，缺失时禁用运行并给出安装提示
  - 三种语言各自保留草稿；支持 `Ctrl+Enter` 运行、`Ctrl+.` 停止、15–120 秒超时与手动停止
  - Python / PowerShell 强制 UTF-8 输出；隐藏控制台窗口，不等待 stdin；输出各限制 256 KiB，
    超限后继续排空管道并标记截断
  - Windows 停止时结束整个派生进程树；关闭窗口任务继续，宿主退出时统一回收
  - 脚本命令只授权宿主窗口，不向 web 插件开放

- **启动器行为统一**
  - `Alt+Space` 输入面板改为与 `Ctrl+K` 相同的功能命令面板：直接搜索工具箱中的具体工具，
    一级列表 `Enter` 启动，不再先选插件再展开动作
  - 两者共用功能目录过滤、可执行判定与禁用原因，均可直接打开系统工具或插件功能

- **系统信息独立窗口**
  - 系统插件中的 `sysinfo` 从不可执行的 widget 升级为 `module`：从工具箱 / 命令面板
    打开 1000×700 的自绘标题栏窗口，最小 760×540，关闭后隐藏并复用
  - 新增宿主命令 `system_info_snapshot`，采集 CPU 型号 / 核心 / 实时负载、内存与交换文件、
    磁盘卷容量、系统版本、架构、设备名、启动时刻和运行时长
  - 页面每 1 秒刷新，支持 `F5` 立即刷新、`Space` 暂停 / 恢复、`Esc` 关闭；
    失焦 / 隐藏时停止定时器，首帧 CPU 使用率先建立计数基线
  - CPU 主指标切换到任务管理器同口径的 `% Processor Utility`，同时显示
    当前频率、RAPL 封装功耗、ACPI 热区温度和传统 `% Processor Time` 忙碌时间
  - 设备区提供「复制摘要」与 `Ctrl+Alt+C`：生成包含系统、CPU、内存、磁盘、
    运行时长和采样时间的纯文本，方便直接粘贴到问题反馈
  - CPU / 内存改用紧凑的非对称卡片：环形仪表、60 秒本地趋势和图标指标替代长文字行；
    内存卡可在「概况 / Top 3」之间切换
  - 新增内存占用 Top 3 进程，显示名称、PID、常驻内存和占整机比例，每 5 秒更新；
    复制摘要同步包含 Top 3
  - 支持浅色 / 深色与紧凑布局；刷新失败保留上一帧，磁盘刷新失败只显示局部 warning，
    不用空白或旧数据冒充成功

- **系统信息 P1：GPU、电池、网络与显示**
  - GPU 通过独立采样线程读取型号、厂商、驱动版本、实时利用率与专用显存占用；
    NVIDIA 独显使用 NVML 补充负载、显存、温度和功耗
  - 笔记本显示电量、交流电 / 充电状态和系统预计可用时间；台式机自动隐藏电池区域
  - 网络显示活动接口、IPv4、链路速率与实时接收 / 发送速率，所有接口仅在本机处理
  - 网络测速提供百度、GitHub、YouTube 与临时 `http/https` 网址，记录首字节延迟、
    下载规模和 Mbps；单次最多读取 16 MiB 或持续 8 秒，失败不伪装成 0
  - 显示区枚举当前活动显示器，展示物理分辨率、当前 / 最高刷新率、DPI 缩放和主屏状态；
    新增桌面排列缩略图、当前 HDR 开启状态、色深、方向、输出接口与当前适配器显卡
  - 复制摘要同步纳入 P1 信息；不可稳定获取的电池健康度、温度与风扇不作估算

- **剪贴板历史：去空格复制**
  - 预览面板新增「去空格」按钮，`Ctrl+Enter` 等价：把选中项里的空格、制表、换行、
    全角空格与 NBSP 全部删掉再写回剪贴板，适合从 PDF / 聊天记录里复制断行文本后直接粘贴
  - 宿主命令 `clipboard_history_copy` 增加可选参数 `stripWhitespace`（默认 false）；
    删完为空时返回可读错误，不把空串写进剪贴板

- **二维码独立插件**（`plugin-sdk/market/packages/qrcode-src/`；当前源码 `1.0.5`，
  默认本地市场暂不上架，可按需重新构建）
  - 从宿主的 `qrcode` module / 9 个 `qr_*` 命令 / `capabilities/qrcode.json` 中**完整抽离**：
    Vue 插件页面 + Rust sidecar（`qr-sidecar.exe`），宿主只保留 `native_call` 一条能力桥
  - 插件声明自己的窗口：1080×720、最小 900×600、无边框、可调整；页面自绘标题栏，
    支持拖动 / 最小化 / 最大化 / 关闭，关闭即销毁窗口并回收 sidecar
  - 功能保持：离线生成 8 类载荷、自动容错、颜色/码点/码眼/Logo、PNG + 保样式 SVG、
    单图多码识别、结构化解析 + 风险提示、历史（200 条、60 秒去重）与草稿
  - sidecar 负责编码/解码、原生图片选择与保存对话框、历史落盘、打开链接/定位文件；
    历史优先写 `%APPDATA%\app.kitova.desktop\qrcode-history.json`，不可写时回退临时文件
  - 平台能力：插件 manifest 新增 `window` 配置；原生文件对话框超时放宽到 180 秒，
    并把插件窗口 HWND 作为 owner，避免对话框跑到其它应用后面
  - Rust 算法抽到共享 crate `crates/qr-core`（63 个测试），sidecar 与宿主解耦；
    宿主命令总数 37 → 28，capability 收敛为 `default.json` + `plugin.json` 两份
- **剪贴板历史 v2**（命令 `clipboard_history_list` / `clipboard_history_text` /
  `clipboard_history_copy` / `clipboard_history_set_pinned` / `clipboard_history_remove` /
  `clipboard_history_clear` / `close_clipboard_window`）
  - 监听不变：独立 OS 线程 + `AddClipboardFormatListener`（不是轮询），空白不记录；
    单条超过 100KB 先按字符边界截断再存并打「已截断」标记；与队首相同的重复通知丢弃，
    同一段内容隔几条再复制会「上移 + 命中次数 +1」
  - **来源应用**：记录剪贴板 owner 进程名（去目录、去 `.exe`、保留大小写），
    列表与预览据此显示「来自哪个程序」；命中黑名单的复制仍静默丢弃、不污染去重状态
  - **类型识别**：入库时判定 text / link / email / code / json / color / path，
    前端据此画类型图标、按类型筛选，并给代码 / JSON 用等宽预览
  - **固定**：`pinned` 独立分组、不参与淘汰、清空默认保留（最多 100 条）；
    只有全部记录都已固定时，「清空」的确认文案才改成连固定项一起清
  - **容量**：最多 500 条 / 8 MiB 文本预算；超限从队尾淘汰**未固定**项，
    只剩固定项时允许超限（固定是用户的明确意愿，不能静默丢弃）
  - **列表与 IPC 解耦**：`clipboard_history_list` 只回 240 字预览 + 元数据，全文由
    `clipboard_history_text` 按需拉取，避免把整份历史（最坏几十 MB）塞进 WebView
  - **落盘 v2 + 迁移**：`clipboard-history.json` 增加 revision / pinned / source / kind / hits；
    v1 文件可直接读入并补算 kind（读入不写盘），下一次变更才按 v2 落盘；损坏 / 未知版本
    仍按空历史处理且不回写
  - **独立窗口升级**（label `clipboard`，880×620、可调整、最小 720×460、无边框置顶）：
    三段式外壳（顶部 36px / 内容区 / 底部 ≥32px），左侧列表 + 右侧 320px 预览双区
  - **交互**：搜索常驻（匹配预览与来源进程）、类型 / 固定筛选、已固定 / 今天 / 昨天 / 更早
    分组、全文预览与元数据、清空前二次确认；键盘 ↑↓ / Home / End 选择、Enter 复制、
    Alt+1…9 取第 N 条、Ctrl+P 固定、Delete / Shift+Delete 删除、Ctrl+F 搜索、
    Esc 分级（先清搜索 / 关确认条，再关窗）；关窗 = 隐藏，不退出宿主
  - 复制回填由宿主写回并自己关窗（前端不调 close）；写回触发的系统事件会被去重吸收成
    「挪到队首」，不会重复入库
  - 隐私与边界不变：历史明文落盘在应用数据目录、不向 web 插件开放；插件仍只有
    `clipboard:read` / `clipboard:write` 两条能力桥
  - 随「剪贴板历史」功能开关起停；黑名单在设置页「剪贴板」分区配置，
    保存后由 `reload_hotkeys` 顺带同步监听（黑名单变了才重启监听线程，不需要重启宿主）

- **置顶窗口的视觉强调：外发光 + 系统描边**
  - 外发光是真正画在窗口**外面**的一圈光晕（约 14dp 紧贴窗框，圆形渐变到透明，颜色同
    强调色 `#1d6edc`）：独立的分层覆盖窗用 `UpdateLayeredWindow` 贴上去，压在目标窗口
    **正下方**，所以只露出窗外那一圈，窗口本身一像素都不碰
  - **最大化 / 满屏的窗口改成画在里面**：这类窗口外面根本没有屏幕，原来那圈光晕全落在屏幕
    外，等于没效果。现在按 `IsZoomed`（含四边贴屏兜底）自动切换形态，覆盖窗压到目标之上、
    沿窗边向内画 10dp 的柔和光带（中间全透明），所以置顶一个最大化的浏览器也看得见
  - 覆盖窗只负责像素：鼠标穿透（`WS_EX_TRANSPARENT`）、点击不激活（`WS_EX_NOACTIVATE`）、
    不进任务栏也不进 Alt-Tab（`WS_EX_TOOLWINDOW`）；同时在场的上限 8 个，超了先撤最老的
  - 跟随用 `SetWinEventHook`（移动 / 缩放 / 显隐 / 最小化 / 关闭）：窗口一隐藏或最小化整层收
    起，窗口关掉就删掉记录；几何取 DWM 的 `DWMWA_EXTENDED_FRAME_BOUNDS`（和 `GetWindowRect`
    对不上就不用它），贴的是眼睛看到的那圈窗框，不是含不可见边框的外沿
  - 另有 Win11 21H2(22000)+ 的 `DWMWA_BORDER_COLOR` 描边（1px）打底：个别自绘标题栏的
    Electron 应用、全屏游戏会盖住外发光，描边还在；老系统上这条静默跳过
  - 宿主退出时统一收掉（`clear_highlights`），不留一帧悬空的光；排障时设 `KT_GLOW_TRACE=1`
    可以把每轮的几何打到 stderr

- **功能快捷键**（命令 `set_feature_hotkey`）
  - **在工具箱的卡片上直接配**：footer 左侧「＋ 快捷键」点一下就地录制，按下组合键即保存；
    已配的显示成芯片，点它重设、hover 出的 ✕ 清除，Esc 退出录制（Backspace 才是清除）
  - 设置页「全局热键」下也有一份同样的列表，两处写的是同一张表、同一套冲突检测
  - 与主窗显隐、输入面板、插件热键共用一套组合键命名空间：撞了会被拒绝，并直接说清被谁占着
  - 存在 `config.json` 的 `featureHotkeys` 表里（键是功能的稳定标识 `plugin:<插件>:<功能>`，
    值是规范化小写组合键）；插件卸掉后留下的孤儿键在注册时静默忽略，不会报错
  - 热键回调与工具箱「执行」按钮走同一条 `toolbox::run::run`：动作 / 模块 / 宿主补的打开行为
    表现完全一致；执行会开窗口、动 Win32，所以回调里另起线程，不阻塞消息循环
  - 工具箱卡片右上角显示已配的组合键，不点进去也能看到

- **工具箱「已隐藏的窗口」列表**（命令 `hidden_windows` / `restore_hidden_window`）
  - 隐藏过的窗口在工具箱顶部单独成块，逐条「唤回」；不受搜索与分类过滤影响
  - 记录落盘（`hidden-windows.json`），重启宿主后仍然可以唤回

- **插件 `action` 可以被执行了**（此前点了只回一句「宿主侧执行通道尚未开放」）
  - 宿主打开（或聚焦）插件窗口并通知它跑哪个功能；动作逻辑仍然写在插件页面里
  - 窗口**已开着时不重新加载**，插件正在编辑的内容与滚动位置不丢
  - 宿主提供 `/__kitova/actions.js`，插件只写一行 `KitovaAction.onRun(cb)` ——
    桥内部处理了「窗口是新建的（动作随 URL 来）」与「窗口已开着（直接派发事件）」
    两种入口的差异，并会给注册前到达的动作排队补发
  - `dev-demo` 示例插件的「打个招呼」动作现在真能跑（发一条系统通知）

### 修复

- **剪贴板历史 / 快速面板窗口的四角不是圆角，露出一块窗口底色**
  - 两个窗口都是透明无边框，`.panel` 本身有 12px 圆角；但组件里的 `body { background: transparent }`
    与 base.css 的 `body { background: var(--kt-bg) }` 特异性相同，而 SFC 样式先于 base.css 注入，
    后者的不透明底色在层叠中胜出，圆角外面就被铺成了窗口底色
  - 改用 `html body`（0,0,2）提高特异性，透明窗口的四角现在真正透出桌面；
    快速面板同一处潜藏问题一并修掉

- **隐藏 / 唤回窗口不再谎报成功**（`ShowWindow` 的返回值被丢弃，也从不复核结果）
  - UIPI：目标窗口以更高权限运行时 `ShowWindow(SW_HIDE)` 会被静默拒绝，旧代码照样提示「已隐藏」
  - 现在隐藏后立刻 `IsWindowVisible` 复核，没变就报「隐藏被拒绝 —— 目标窗口可能以更高的权限运行
    （试试用管理员身份启动 Kitova）」；唤回后同样复核可见性，再 `SetForegroundWindow` 把窗口带到前台
    （被最小化的先 `SW_RESTORE`，而不是只 `SW_SHOW` 留一个看不见的恢复按钮）

- **被隐藏的窗口不会再永久丢失**（原先只有内存里的一个 `LAST_HIDDEN` 槽：无列表、无撤销、不落盘）
  - `SW_HIDE` 让窗口从任务栏和 Alt-Tab 一起消失 → 连续隐藏两次或重启宿主，
    前一个窗口就只能去任务管理器处理
  - 现在每次隐藏都记进 `hidden-windows.json`（最多 16 条，走 `store::atomic` 原子落盘），
    工具箱顶部列出「已隐藏的窗口」可逐条唤回；窗口已关闭的死记录在列出时自动清掉

- **唤回按窗口身份校验，不再只认句柄**
  - `HWND` 会被 Windows 回收复用：旧代码只看 `IsWindow`，句柄落到别的窗口上就会把**无关窗口**显示出来
  - 记录里同时存 pid + tid，唤回前要求三者都匹配，否则整条丢弃（宁可报「记录已失效」也不显示错窗口）

- **外部目标窗口加了过滤与保鲜期**（原先唯一条件是「pid ≠ 本进程」）
  - 点一下桌面（`Progman` / `WorkerW`）也会被记成「最近使用的外部窗口」，
    之后置顶 / 隐藏作用在桌面上，用户完全看不出发生了什么
  - 现在跳过 shell 表面、无标题窗口、`WS_EX_TOOLWINDOW` 工具窗口；记录 90 秒后过期
    —— 切走太久的目标不该被一个旧快捷键操作

- **保存一处设置会清空另一处**（set_config 实际是整体替换，前端却按部分更新调用）
  - 设置页保存热键时只传两个热键 → market_source 被写成空字符串
  - 市场页「记住市场源」时只传市场源 → 两个热键被写成 **serde 默认值**（不是用户当前设置），
    下一次任何 register_all（插件目录变动 / 授权 / 撤销）就静默生效
  - 两处都成功返回、无任何报错，只是静默清空对方的配置 —— 所以很难发现
  - 现在 set_config 收 HostConfigPatch（字段全为 Option）：缺省 = 保持原值，
    只校验真的被改到的字段（空热键拒绝、空市场源合法），并返回合并后的完整配置

- **5 处用户状态改为原子落盘**（新增 src-tauri/src/store/atomic.rs：同目录临时文件 + rename）
  - 原先都是 fs::write（truncate + write），进程在中间被结束即留下截断文件
  - 后果按文件递增：config.json → 回默认值；dashboard.json → 回落默认布局（看板被清空）；
    插件 KV store.json → 数据全丢；plugin-auth.json → load_auth 恒返回 Err，
    **注册表刷新与整条授权链路同时失灵，且不会自愈**
  - 这 5 个文件都在 appdata 根目录，不在插件监控目录内 —— 不会引入额外的热重载抖动
  - system-plugin 的物化写刻意保持原样：它在被删/篡改后会于下次启动自愈，
    而它的目录**在**监控范围内，加临时文件反而会制造无意义的监控事件

- **市场安装的 zip 解压改为「先校验、后写盘」**（此前是反的）
  - 原实现先 File::create + copy、再 canonicalize + starts_with 校验：
    越界条目**已经落盘**才被拒绝，校验只能挡住后续使用，挡不住写入本身
  - 现在 safe_join 在写任何文件前逐段检查 Path::components：
    ParentDir / RootDir / 盘符 / UNC 一律拒绝（原来只靠 rel.contains("..") 挡字面 ..）；
    父目录建好后仍复核一次真实落点，兜住符号链接与联接点
  - 没有实际落点的条目（空名 / 只有 ./）跳过而不是让整个安装失败
  - 补体积上限：下载 128 MiB（read_limited 边读边累计，不信 Content-Length）、
    解压总量 256 MiB、条目数 4096 —— 挡住 zip bomb 与「一个 URL 吃掉几 GB 内存」

- **市场安装后不刷新插件注册表**
  - 原先只广播 plugins_changed：前端收到事件去 list_plugins 拿到的是**旧表**，新插件不显示
  - 只能靠文件监控的 700ms 防抖兜底，而 start_plugins_watcher 有多条提前 return 的失败路径 ——
    监控没起来时，装完的插件要等到重启才出现；插件声明的 hotkey 也因此不会注册
  - 现在安装成功后显式 registry.refresh()，**且排在注册热键与广播之前**

- **热键身份改用插件 ID（此前用插件显示名）**
  - 两个同名插件会互相冒充：第二个在差异比对里被判成 unchanged，
    于是它的热键**从来没注册**，设置页却显示注册成功
  - 注销原先按组合键字符串匹配：A 消失时会把恰好同键的 B 一起解绑，
    而「已注册集合」仍认为 B 在位 → B 的热键永久失效，直到下次配置变化才可能恢复
  - 现在 HotkeyEntry 带 id（内置项 host:… / 插件 plugin:<插件 ID>），展示名单独一列；
    注销按**条目**而不是字符串，只动这一条原来占的那个键
  - 插件 ID 只允许 [a-z0-9_-]、不含冒号，所以内置项与插件项不可能互撞

- **已打开的插件窗口绕过授权门禁**
  - open_plugin_window 原先在「窗口已存在」这条早退**之后**才检查 is_authorized：
    插件升级后清单权限变多（granted 不再覆盖 permissions），宿主仍会把窗口推到前台
    并派发 action
  - 现在门禁提到早退之前，打开 / 唤起 / 派发三条路径统一受检

- **前端每次切页都会多留一份宿主事件监听**
  - 视图用 v-if 切换，切页即销毁重建组件；而 Tauri 的 listen() 注册的是**窗口级**
    监听，不随组件销毁 —— 切 10 次工具箱就留下 30 个监听器，之后一次
    toolbox-changed 会触发 30 次 scheduleSync、10 次 toolbox_catalog（每次全量克隆 + 磁盘读）
  - 第二个坑：这些页面的 onMounted 是 async，listen 排在若干 await 之后，快速切页时
    组件已经卸载、promise 才 resolve，监听被注册给一个已销毁的实例
  - 新增 composables/useHostEvents.ts：注册即记账、卸载即注销，「已卸载」后拿到的
    监听当场注销；记账逻辑抽成纯函数 createUnlistenTracker 并有单测（4 条）
  - 看板 / 插件 / 工具箱 / 市场 / 快速启动 5 个视图全部接入

- **widget 能力桥的身份可伪造（跨插件越权读写）**
  - wry 在 Windows 上把初始化脚本注入**每个子帧**（wry-0.55 lib.rs 原话：
    scripts are always added to subframes regardless of for_main_frame_only），
    而 ACL 按窗口判、iframe 的 label 同样是 dashboard —— widget iframe 能直接调宿主命令
  - 原先 widget_call 的身份取自参数 pluginId，等于可冒充任意插件读写其私有 KV、
    读剪贴板、发通知；原设计的三层防线里第 2 层（检查 window.label）区分不了帧
  - 现在身份由**宿主按文档签发的令牌**承载（新增 core/widget.rs，纯逻辑 + 4 条单测）：
    提供 bridge.js 时按路径里的插件 ID 签发，形状 <id>:<sha256(secret || id)>，
    ID 段与 MAC 必须自洽；widget_call 从令牌反解 ID 再走 require()
  - 桥协议多一个字段 {__kt_widget:1, id, token, cap, args}；WidgetFrame 转发子帧的令牌
    而不是看板的 pluginId；capabilities/dashboard.json 说明与 docs/UI.md 同步纠正
  - 仍未闭合：iframe 仍能调用看板白名单里的其余命令（run_feature / dashboard_save_layout 等）
    —— 那是同窗 ACL 共享的固有限制，需独立 webview 才能根治

- **侧载进程的待回包记录会泄漏**
  - write_line 失败时直接 ? 返回，先前插入 pending 的 request id 没有删除：
    每个失败请求留一个无界 channel，宿主侧永远等不到超时清理
  - 现在失败路径先 remove 再返回错误

- **widget 桥的 storage_save 缺 data 时会静默清空插件存储**
  - 原先缺参数按 {} 写入，等于一次调用把该插件整个 KV 抹掉，且返回成功
  - 现在缺 data 报错并提示「要清空请显式传 {}」

- **插件 KV 没有容量上限**
  - 插件可以无限往自己的 store.json 里塞数据（写盘时还要整份序列化一遍）
  - 现在单插件上限 1 MiB，超限直接拒绝写入并报错

- **看板布局缓存可能存成「旧时间戳 + 新内容」**
  - 缓存原先用**读之前**取的 mtime 记录**读之后**的内容：读的瞬间文件被改写，
    下次就会认为缓存仍然新鲜，看板一直显示旧布局
  - 现在读完再取一次 mtime 入缓存；保存成功后顺手把新内容与写后 mtime 填进去

- **工具箱收藏在多窗口下会丢更新**
  - dashboard 的 prefs 是「读 toolbox.json → 改 → 写回」且不持锁：
    两个窗口同时改，后写的把先写的整段覆盖
  - 现在 store::toolbox 提供 update(app, f)（一把进程内锁包住整个读改写），
    prefs 改成一次闭包拿齐 (list, total)

- **插件监控线程在监视线程报错后 2 秒空转、且没有出口**
  - 现在报错即打印并结束该线程，不再无限重试

- **两个同名的坏插件目录会在扫描结果里互相覆盖**
  - 草稿条目的 id 原先是 invalid:{目录名}，跨扫描根同名即冲突，HashMap 里后者吃掉前者
  - 现在带根类型前缀：invalid:{system|dev|installed}:{目录名}

- **托盘创建失败时程序退不出去**
  - 主窗关闭原先恒被改成隐藏；托盘没建成功就没有任何入口能再打开或退出，
    用户只能去任务管理器杀进程
  - 现在只在托盘建成功时才拦截关闭，失败即保持「关闭 = 退出」

- **插件窗口没有对 entry 做 URL 编码**
  - 路径含空格时 Url::parse 直接失败（窗口打不开）；含 ? 或 # 时后半段被当成
    query / fragment，入口页面找错，动作也随之丢失
  - 现在按路径段白名单（保留 - _ . ~ /）做百分号编码

- **退出时后台线程不会停**
  - 前台窗口轮询、光标轮询、插件监控三条线程原先没有停止信号，
    退出过程里仍可能对着已销毁的窗口句柄干活
  - 新增 shutdown 模块（进程级标志，带单测），RunEvent::Exit 先置位；
    三条线程各自检查后退出，监控线程改 recv_timeout 轮询以便及时响应

- **光标贴边判定在多显示器变化后失效**
  - 展开态屏幕上「是否是最后一块屏的右边缘」只在启动时算一次，接上/拔掉显示器后不校正
  - 现在每 2 秒用 current_monitor() 复核一次，边缘变化时连窗口尺寸缓存一起作废

### 性能

- **两处常驻轮询改为自适应降速**
  - 前台窗口轮询原为固定 300ms（约 28.8 万次唤醒/天）：窗口值连续若干轮不变时
    降到 1000ms，一变立刻回到 300ms，切换响应不变而空闲唤醒少约 2/3
  - 光标轮询原为固定 30ms（约 285 万次/天）：按上一轮光标与边缘的距离选
    30ms（近，贴边高亮跟手）或 150ms（远，不可能立即触发），
    复用上一轮坐标做判断以省掉一次 GetCursorPos

- **plugin:// 资源请求不再每次重复规范化插件目录**
  - 每个资源请求原先要做两次 canonicalize（目录一次、目标文件一次）+ 全量 fs::read
  - 现在插件目录的规范化结果按 DB 里的目录路径缓存（进程级、路径不可变才命中），
    目标文件仍每次真实 canonicalize —— 缓存的是**根**而不是文件，
    遍历防护一点没松

- **权限检查与插件上下文访问不再整份克隆**
  - require() 每次都要 id.clone()、两次 expand_list；native 调用每次 ctx.meta()
    克隆整个 PluginMeta（含若干 Vec<String>）
  - 新增 core::permission::covers_one（先按名字命中，未命中才展开通配，
    有单测保证与 covers 逐个权限等价）与 Capability::with_meta（借用式访问）

- **市场解压移出 async 运行时**
  - market_install 是 async，里面直接做 extract_zip / copy_dir_recursive 的阻塞 IO，
    会占住异步执行线程；open_plugin / run_feature / native_call 早已正确用了 spawn_blocking
  - 现在解压走 spawn_blocking（压缩包字节直接 move 进去，不克隆）

### 变更

- **系统插件升到 0.2.0**
  - 剪贴板历史模块升级后，系统插件（工具箱里的「系统工具」）清单版本 0.1.0 → 0.2.0，
    工具箱卡片上的 `v<版本>` 随之更新；功能清单与执行逻辑不变
  - 启动物化逻辑照旧：数据目录里的旧清单内容不一致会被重写，用户不需要手动清缓存

- **移除市场示例插件 `clipboard-history`**
  - 它是「插件窗口打开期间才记录」的早期 demo，能力早已被宿主内置的剪贴板历史取代；
    同名条目与内置模块并列，容易让人误以为内置功能来自这个插件
  - 从 `plugin-sdk/market/index.json` 与 `packages/` 移除示例包（源码与 zip），
    本机已安装副本与授权记录一并清理；`make_demo_market.py` 按目录自动发现，脚本无需改动

- **工具箱：宿主已实现的组件卡片补上「打开」按钮**
  - `toolbox_catalog` 新增 `runnable` 字段：`action` / `module` 恒为 true，
    `widget` 只有宿主**已经实现**的组件才为 true（与 `run_feature` 共用
    `builtin::IMPLEMENTED` 分派表），避免给出点了只会报「没有看板」的死按钮
  - 剪贴板历史此前因为声明成 `widget` 而没有执行入口，现在卡片右侧出现「打开」按钮，
    点击等同执行 `run_feature`；命令面板同步改按 `runnable` 判断，不再把已实现的组件灰掉

- **剪贴板历史选中行去掉左侧竖条**
  - 选中态只保留 `--kt-accent-soft` 浅底 + 类型图标着色，竖条不再出现：
    避免被看成分隔线，也避免和状态标记混用
  - 该规则已写进 `kitova-module-ui` skill（§9 选中态不立竖线），后续列表默认照此执行

- **工具箱卡片改成「大图标 + 通栏操作条」**
  - 图标 36 → **48px**（`--kt-tool-ico`），圆角 12、accent 色字形 + `--kt-surface-2` 中性底
    （不用 accent 软底：浅底卡片 .on/.off/.attn 本身就是强调色底，再压同色会糊成一块）
  - 名称升到 `--kt-fs-lg`，与类型标签**同一行**（原先标签在下面那行，把标题挤成两行）；
    来源 + 版本独占一行
  - 操作条改**通栏**：负外边距吃掉卡片内边距，上分隔线一路铺到圆角两端（只留线，不铺底色）。
    原先 footer 只是最后一行，长描述会把「执行」推到视线外；现在操作区与阅读区分成两块
  - `--kt-tool-min-h` 208 → 216px（紧凑档 172 → 184px）；新增槽位类 `.tc-line`

- **工具箱卡片放大，单卡能看的信息翻倍**
  - 尺寸：`--kt-tool-min-w` 208 → 300px、`--kt-tool-min-h` 132 → 208px、内边距 14 → 16px、
    图标 30 → 36px（紧凑档 `--kt-tool-min-h` 108 → 172px）；980px 窗口由 3 列变 2 列
  - 新增两个槽位：描述由一行放开到**三行**；「事实行」= 实现方（宿主内置 / 插件页面）+
    这个功能自己申请的权限（`需要 · 读取剪贴板`，虚线胶囊 + warning 文字）
  - 来源后面补 `v<版本>`；`CatalogEntry` 相应增补三个真实字段 —— `permissions`
    （清单 feature 上的功能级权限，与插件级权限分开）、`host`（宿主实现还是插件页面自己实现）、
    `pluginVersion`；`entry_for` 多收一个版本参数，系统插件内嵌清单兜底路径一并带上版本
  - 不做成「小卡 + 详情页」：挑工具时「谁实现、会碰什么」正是用户敢不敢点的那条信息，
    挪进详情等于每次都要多点一次
  - 卡片槽位类补 `.tc-ver` / `.tc-facts` / `.tc-fact`；`.tc-desc` 改 `-webkit-line-clamp: 3`

- **工具箱卡片重排为三行，快捷键收进卡片**
  - 原先：头部（图标 · 名称 · 来源/类型 · 右侧快捷键角标）/ 两行描述 / 分隔线 + 执行按钮，
    约 150px 高，一屏 3×3；快捷键只能去设置页配，卡片上只是个贴纸
  - 现在：① 图标 · 名称 · 类型+来源 · 右侧低频操作（「移出工具箱」，hover / 键盘聚焦才显形）
    ② 描述压成一行（完整文案进 `title`）③ footer = 快捷键芯片（左）+ 执行按钮（右）
  - 每张卡少约 40px 高、描述不再两行截断后高度参差，同一窗口一屏能多排一行卡片
  - 新增就地把功能移出工具箱（与插件页同一个 `set_feature_enabled`，两处状态同源）
  - `.tcard` 的槽位类补 `.tc-meta` / `.tc-more`，描述由 `-webkit-line-clamp: 2` 改为单行省略

- **整套看板子系统已移除（准备重设计）**：界面层与 Rust 侧一并删除，不再留在树里等复用
  - 界面：`src/DashboardView.vue`（826 行）、`src/WidgetFrame.vue`、
    `src/DragHandle.vue`（拖动排序窄轨，看板之外没人用）、`src/App.vue` 里的
    `#/dashboard` 分流、`tauri.conf.json` 的 `dashboard` 窗口；`src/lib/grid.ts`、
    `src/lib/placement.ts`、`src/types/dashboard.ts` 及其单测随之作废
  - 宿主事件总线：`dashboard-changed` / `dashboard-collapsed` 两个事件及其载荷、广播函数
    一并删除（`src-tauri/src/bus.rs` 现只剩 `plugins-changed` / `task-output` / `toolbox-changed`）
  - Rust：`src-tauri/src/dashboard/*`（layout / catalog / runner / edge / prefs / builtin）、
    `dashboard_get_layout` / `dashboard_save_layout`、`bridge::widget_call`、
    `core/widget.rs`（widget 令牌）、`capabilities/dashboard.json` 与 ACL 看板白名单
  - 仍要用的 `toolbox_catalog` / `set_feature_enabled` / `run_feature` 迁到
    `src-tauri/src/toolbox/`：布局来源从 `PlacementSource` 换成 `FeatureRef`，
    `CatalogEntry` 去掉 `added` / `size_w` / `size_h`，宿主命令总数 22 → 20
  - `widget` 类型的功能暂不可用：执行时返回「「X」是常驻组件，当前版本还没有看板可以
    承载它」；插件清单格式不变，仍可声明，只是没有承载物

- **热键注册改为差异注册**：只注销/注册**发生变化**的热键，不再每次全量重来
  - 原先热重载（插件目录一变就重扫）会把所有热键摘掉再挂上，中间有一段全部失效的窗口；
    更要紧的是某个热键被别的程序临时占用时，全量重注册会让**本来没变**的也一起失败
  - 现在拿「上次注册成功的集合」与目标比对，未变的一个都不碰

- **开发环境资源监控**（底部一条 DEV 状态栏，只在开发构建里存在）：
  - 实时显示**当前项目进程树**的资源占用：CPU、内存、进程数（含 WebView2 子进程数）、
    线程、句柄、已运行时长；点一下展开明细面板：CPU / 内存各一条 60s 趋势图 + 逐进程表格
  - 数据来自宿主命令 `dev_metrics`（`src-tauri/src/dev_metrics.rs`）：用 `CreateToolhelp32Snapshot`
    取全系统进程表、按父子关系从自己出发 BFS 出**进程树**，再用 `K32GetProcessMemoryInfo` /
    `GetProcessTimes` 取每进程的工作集与 CPU 时间，CPU% 由两次采样的差值算出
    （单核 = 100%）；沿用 `platform::win32` 的做法直接 `extern "system"`，**不新增任何依赖**
  - **只在开发构建里存在**：release 下 `imp::snapshot` 是桩、整块 Win32 代码被
    `#[cfg(all(windows, debug_assertions))]` 裁掉；前端用 `import.meta.env.DEV` 判断是否渲染，
    发布产物里既没有采集逻辑也不会调这个命令
  - 趋势图用**零基准 + 档位取整的量程**（CPU 5/10/25/50/100%，内存 256MB 整数倍）：
    峰值自适应会让平稳数据永远贴顶边像空图，纯 min..max 拉伸又会把噪声放大成剧烈波动，
    零基准两头都躲开，线的高度有绝对含义，常见的 5% CPU / 500MB 内存也落在框子中间
  - 统计范围的口径写在面板脚注里：**Vite / cargo 由终端启动，不是宿主进程的子进程，不计入**

- **插件开发目录**：环境变量 `KITOVA_PLUGIN_DIR`（多个用 `;` 分隔）
  - 与已安装目录**一起扫描**，不是替换；同名插件开发目录优先
  - 开发目录里的目录名**不必**等于插件 ID（仓库目录名通常是给人看的）
  - 开发目录同样纳入文件监控 → 保存即重扫 + 重注册热键 + 刷新界面
  - 界面上带「开发中」标签，「插件」页新增对应分类
  - 解决的问题：宿主原本只认 appdata，插件源码必须复制出仓库才能调试
- **插件加载失败可见化**：清单解析失败 / 目录名与 id 不一致不再只打 stderr，
  而是生成带 `loadError` 的草稿项，在「插件」页「加载失败」分类里显示
  原因 + 路径，并可一键复制
- `plugin-sdk/README.md`：插件开发指南（清单字段 / 宿主 API / 权限模型 /
  `features` 声明 / 调试手段 / 安全模型）
- `plugin-sdk/examples/dev-plugin/`：开发目录示例，同时演示
  action / widget / module 三种 `features`
- **功能执行**：新增 `run_feature` 命令与 `src-tauri/src/dashboard/runner.rs`
  - 内置 action：置顶 / 隐藏 / 唤回窗口，由宿主直接调 Win32 实现
  - 插件 module：复用 `plugin://` 机制打开独立窗口
  - 插件 action：明确返回「不支持」而非静默失败（宿主侧 bridge 通道待开）
- 工具箱目录纳入 `module` 类功能（此前被 `continue` 跳过，导致完整界面类工具不可见），
  以「模块」标签展示、操作为「打开」，不上看板
- 看板上的 Action 卡片支持直接点击执行（▶）
- 新增设计令牌 `--kt-rail-w` / `--kt-side-w` / `--kt-row-h` / `--kt-side-*`，
  以及 `base.css` 共享骨架：`.split` / `.side` / `.pane` / `.list` / `.row` /
  `.tag` / `.dot` / `.skeleton`

- **系统插件（系统工具）**：宿主自带能力不再是一张与插件并列的硬编码表，而是归一个
  真正的插件 —— 清单在 `src-tauri/system-plugin/plugin.json`（编译期内嵌），
  启动时物化到 `%APPDATA%\app.kitova.desktop\system-plugins\system\`，内容不一致就重写
  - 8 个内置功能（置顶 / 隐藏 / 唤回窗口、剪贴板历史、脚本运行、速记、计时器、系统信息）
    以 `features` + `host: true` 声明，**执行仍在宿主**（`dashboard/runner.rs::run_builtin`），
    不需要 `entry` 页面
  - 免授权、不可撤销、不可卸载；「插件」页显示「系统」标签，只能「打开」说明页
  - 工具箱里作为置顶分组「系统工具」出现，左侧「来源」可「只看系统工具」；
    每一项都能回答「它属于谁」——此前内置功能没有任何归属
  - 身份防伪：只有「位于系统插件根 + id 为 `system` + 清单声明 `system: true`」三条同时成立
    才算系统插件，普通插件目录里声明 `system` 会被判为加载失败；
    `system` 也是市场保留 ID，装不进已安装目录
- `dashboard/builtin.rs` 收敛为**实现分派表**（`KEYS`）：名称 / 图标 / 描述 / 顺序的唯一事实
  来源改为系统插件清单，两份由单元测试锁死一致（少一个 → 用户看不到，多一个 → 点了报错）
- 工具箱目录与执行对系统插件有**兜底**：插件目录缺失时，目录仍用内嵌清单列出，
  `run_feature` 仍能执行宿主实现的动作，而不是回一句「未找到插件 'system'」
- 清单新增保留字段 `system`（插件级）与 `host`（功能级），已补进 SDK schema 与
  `plugin-sdk/README.md`；`plugin-sdk/schema` 同步

- **工具箱开关：声明 ≠ 显示**。插件清单里的 `features` 只说明「能提供什么」，
  实际显示哪些由用户在「插件」页点该插件的「功能」按钮逐项开关，落盘在
  `%APPDATA%\app.kitova.desktop\toolbox.json`
  - 语义是 **opt-out**（缺省全开，只记「被移出」的名单）：插件升级新增的功能会自动出现，
    不会被静默藏起来；单独一个文件，避免被设置页整份回写 `config.json` 时覆盖
  - 工具箱只列启用的功能，页脚提示「还有 N 个功能未启用」+ 一键跳到插件页
  - 被移出的功能**不能执行**：`runner.rs` 在宿主侧拦截，返回
    「已从工具箱移出（未启用）—— 到「插件」页重新开启」，而不是眼不见为净
  - 已摆到看板的卡片**保留**（不静默改用户布局），标「已停用」+ 说明文字
  - `toolbox_catalog` 返回全部已声明功能并带 `enabled` 标记，过滤在视图层：
    工具箱要过滤，看板要用停用项的名字与描述
  - 系统工具走同一套开关（置顶窗口、计时器这些同样可以被关掉）
- **没声明 `features` 的插件不再从工具箱消失**：宿主自动补一条动作「打开 XXX」
  （`core::feature::open_plugin_action`：`kind: action` + `host: true`，执行 = 打开该插件窗口）
  - 解决的问题：像「密码生成器」这类只提供独立窗口的插件，装好、授权、打开了，
    工具箱里却什么都没有 —— 因为 `features` 是可选的，没声明就等于「没有可暴露的功能」
  - 补成 `action` 而不是 `module`，因此它能摆到看板上当常驻按钮（▶ 打开插件）
  - 由宿主在清洗**之后**注入；清单里声明 `host` 仍会被剔除（防伪造宿主执行的功能）
- 工具箱视图补上 `plugins-changed` 监听：插件增删 / 授权变化后，停在工具箱页也不会显示过期列表

- **界面字号（设置 → 外观主题）**：小 90% / 中 100% / 大 115%
  - 字号与图标改用 **rem**（基准 = 根字号），设置页调的是根字号 → 只有文字与图标缩放，
    间距 / 圆角 / 卡片尺寸（px）不变，布局骨架不会变形
  - 实测：100% 与改动前逐项一致（正文 13 / 描述 12 / 标签 11 / 行图标 18px）；
    115% 下等比放大到 14.95 / 13.8 / 12.65 / 20.7px，而行距仍是 8px、行内留白仍是 12px
  - 偏好存 `localStorage`（与主题同一套路），主窗口与看板窗口同源共享、靠 `storage` 事件同步；
    **插件窗口不受影响**（`plugin://` 是独立文档，样式由插件提供）
- **字号收口**：清掉全项目 20 处硬编码 `font-size`
  - 新增 `--kt-icon-sm/md/lg/xl`（15 / 18 / 22 / 32px）给 emoji 图标用 —— 此前图标尺寸和
    正文字号混在同一个属性里，改字号容易误伤图标
  - 快速启动面板此前几乎整页硬编码，且含 13.5 / 11.5 / 10.5px 这类**阶梯外**的半像素值，
    现已全部对齐到 `--kt-fs-*` / `--kt-icon-*`
  - 收口后全项目只剩 `code { font-size: 0.9em }` 一个相对值，其余全部走 token

### 变更

- **标题栏图标重做（原来太小）**：品牌标记 15px → 24px 渐变方块 logo，页图标 15px → 18px
  （与导航图标同档），窗口按钮符号 12px 文字 → **20px 线性 SVG**
  - 窗口按钮改用 SVG（`viewBox 16`，描边 1.25）：不再依赖系统字体里 `− □ ❐ ✕` 那几个字符的观感，
    渲染 20px 时描边约 1.55px，与 24px 品牌方块视觉重量相当
  - 主题按钮的 emoji（☀️/🌙/🖥）也换成同款线性图标：实心彩色 emoji 混在一排线性图标里很跳；
    主题名与 emoji 保留在 tooltip 里
  - 四个图标统一到同一个「光学盒子」（viewBox 里都占 3.2–12.8）：此前显示器图标占 12 单位、
    最大化方框占 9 单位，看起来比窗口按钮更重
  - 新增 token `--kt-icon-ctl`（20px，专供标题栏按钮符号），品牌名与 logo 的间距 8 → 12px

- **外壳重新设计：标题栏 + 左侧轨道改用随主题的浅色配色**（此前轨道固定深色 `#0f172a`，
  浅色主题里像嵌了一块黑板）：
  - 三级色阶：外壳（标题栏 + 轨道）→ 二级分类栏 → 内容区，浅色 `#e7ebf2 / #eef1f6 / #f8fafc`，
    深色 `#1e293b / #182136 / #0f172a`，三级都能一眼区分，又都不再「那么深」
  - token 由 `--kt-nav-*` 更名为 `--kt-chrome-*`（轨道与标题栏共用一组，语义也更准）
  - **标题栏**：左边「⚒ Kitova ｜ 当前页图标 + 名称」，右边「主题切换 ｜ 最小化 ｜ 最大化 ｜ ✕」；
    当前页名让标题栏有信息量，主题按钮从轨道底部搬到这里（全局操作放在外壳上更顺手）
  - **当前页标记**：浅色药丸 + 强调色图标 + 左侧 3px 强调条（不依赖单一颜色线索）
  - 轨道不再放品牌标记与版本号（版本在「设置 → 关于」），只留导航，视觉更干净

- **去掉系统标题栏，改为自绘**（`decorations: false` + `App.vue` 里的 36px 标题栏）：
  - 视觉上与左侧深色图标轨道连成一体；可拖动、双击最大化/还原，右上角是最小化 / 最大化 / ✕
  - **✕ 的行为不变**：仍走 `close()`，宿主拦下改成「隐藏到托盘」（程序继续运行）
  - 拖动与双击最大化交给宿主的 `data-tauri-drag-region`（权限 `allow-start-dragging` +
    `core:window:default` 里的 `internal-toggle-maximize`）；三个窗口按钮新增
    `allow-minimize` / `allow-toggle-maximize` / `allow-close` 权限。
    ⚠️ **不要**自己再监听 dblclick，否则会和宿主叠成两次切换
  - 布局改动：`.stage` 原来是 `height: 100vh`，标题栏占了 36px 会导致底部被裁掉
    36px —— 现在 `.app` 是竖向 flex（标题栏 + `.shell`），`.stage` 用 `height: 100%`
  - 代价（Windows）：失去 Win11「悬停最大化按钮出贴靠布局」与系统菜单（右键标题栏 / Alt+Space）；
    好处是自绘的 `Alt+Space` 输入面板热键不再和系统菜单冲突。窗口仍可拖边缘缩放
    （tao 对无装饰窗口用 `WM_NCHITTEST` + DWM 阴影边框实现）

- **全应用的间距节奏统一**（此前密列表是「2px 行距 + 相邻 1px 分隔线」，行与行糊成一片、
  像表格，扫视时找不到行界）：
  - 列表行距 `2px → 8px`，取消相邻分隔线（靠间距分组）；行内上下留白 `8px → 12px`；
    名称与描述之间 `1px → 4px`；骨架屏同步到 68px，换成真实内容时不再「跳一下」
  - 侧栏分类项 `35px → 39px`，分组标题上下留白拉开（`8/4px → 16/8px`）
  - 内容区底部补 24px 内边距（页脚提示不再贴着窗口边缘）
  - 左侧图标轨道：上下留白 12→16px、图标间距 4→8px、底部版本号不再贴边
  - **看板**：卡片单位 `54px → 64px`、卡片间距 `8px → 12px`（`DashboardView` 的
    `UNIT_H`/`GAP` 必须与 CSS 一致，拖拽换位是纯算术）、窗口高度 460→520；
    300px 窄条下名称改为「省略号 + 标签不被挤掉」（此前标签会被 nowrap 连带截断）
  - **快速启动面板**：搜索行留白 14/16→16/18px，列表四周留白 6→10px、项间距 4px，
    名称列定宽 92px（描述列上下对齐，不再随名称长短左右跳）
  - **设置页**：卡片间距 16→24px、卡片内边距 16→20px、块标题下边距 12→16px、
    操作行与内容拉开 20px、状态行 7→9px
  - **市场页**：市场源那一行与副标题拉开，长描述右侧留安全距离
- **工具箱改回卡片网格**（这一版此前刚把它改成紧凑行列表）：
  - 功能是「挑一个来用」的对象，卡片能并列比较（图标 / 名称 / 粒度 / 描述 / 操作），
    也不必为了省一行高度把描述截成半句话
  - 980px 窗口下 3 列（`minmax(200px, 1fr)`），窗口变窄自动降到 2 / 1 列；
    同排卡片等高（描述区 `flex: 1`、按钮贴底），名称过长时「粒度标签」换行而不是截断名称
  - 「已在看板」的卡片：蓝描边 + 浅蓝底 + 右上角勾，扫视时一眼分辨
  - 卡片内**只有按钮可点**，点空白处不触发动作 —— 整行点击试过一版，刻意不做，
    误触的代价高于少点一次的便利
- **未授权插件的功能不再列进工具箱**：此前 `toolbox_catalog` 只排除「清单加载失败」的草稿项，
  装了但没授权的插件，功能照样列在工具箱里 —— 点下去才报「未授权」。
  现在工具箱只列「已授权 **且** 已启用」的（两个闸门：授权管整个插件，「功能」开关管单个功能）
  - 目录仍返回全部已声明功能并带 `authorized` 标记，过滤在视图层：看板需要它的名字
    来给卡片标「待授权」
  - 页脚分别提示「N 个功能未启用」与「N 个功能来自未授权的插件（授权后会自动出现）」，
    避免「装了插件却像没装」的误解
  - 看板卡片的两种失效状态分开标：**待授权**（去插件页授权）/ **已停用**（去插件页重新开启）
- **SDK schema 补上 `features` 字段**：Rust 侧一直在读 `manifest.features`，
  但 schema 里没有声明，照编辑器补全写 `features` 会被标红报「不允许的属性」，
  等于该能力无法被发现。现在 action / widget / module 三类及各自字段都有声明与校验
- **摘掉幽灵权限** `clipboard:watch` / `process`：它们在 `Permission::ALL`、
  SDK schema、设置页中文标签里都有，但**代码里没有任何一处 `require` 校验**——
  声明了什么也不会发生。现在移出 `ALL`（不再广告），仅保留枚举变体用于兼容老授权记录
  （删掉会让整条记录反序列化失败）；`parse_known` 仍认得这两个名字，
  避免老清单被清洗成 `["storage"]` 后误判为「已授权」
- **主窗口布局重构为三段式**：一级 56px 图标轨道（原 224px 带文字侧栏）+
  视图内二级分类栏（196px）+ 内容区，四个页面统一
- **工具箱**：新增分类筛选
  （全部 / 动作 / 组件 / 模块 / 已加入 / 只看系统工具）与空格分词搜索；
  补齐骨架屏加载态，空状态区分「搜索无结果」与「分类为空」
- 「已加入看板」改用左侧强调色条 + 浅色底区分，不再只靠边框变色
- 主题切换补上「跟随系统」档位（`setMode("system")` 此前无 UI 入口）
- **插件 / 市场 / 设置**三页一并改为「左分类 + 右内容」两栏
- 市场页补页头骨架、改用设计令牌（原先满屏硬编码色，深色主题下显示异常），
  `alert()` 换成 toast，市场源折叠为一行、按需展开编辑
- 设置页分类化：全局热键 / 插件目录 / 外观主题 / 关于
- README / ARCHITECTURE 的权限表同步：只列可用权限，并说明未实现权限的处理方式

### 修复

- **点「执行」打开插件时整个界面卡死**：`run_feature` 是**同步命令**，而它有些分支
  要创建窗口（插件 `module`、宿主补的「打开 XXX」动作）。Tauri 的同步命令在主线程执行，
  创建窗口又需要主线程继续跑事件循环 → 自己等自己，界面彻底无响应。
  现在改成 `async` + `spawn_blocking`，与 `plugin_manager::open_plugin` 同一套路
  - 这是**潜伏已久**的问题：插件 `module` 分支一直有它，只是此前没有插件声明过 module，
    直到「打开 XXX」动作开始走同一条路才被踩出来
  - 同一根因也解释了「弹出一个空白插件窗口」：原生窗口已经建出来了，
    但它要等主线程继续跑事件循环才能把 WebView 装进去
  - 新增**主线程守卫**（`plugin_manager::assert_off_main_thread`）：真在主线程上建窗口
    会当场 panic 并说明原因，而不是静默卡死 —— 附 2 个单测
  - `CONTRIBUTING.md` 新增「陷阱：命令里不要直接建窗口」一节，附正反例
- **全屏时列表行不占满宽度**：内容区一直封顶 `--kt-content-max`（1100px），窗口一宽右侧就空出
  一大片（1920 窗口下空 560+px），看起来像没渲染完。现在 `.pane-inner` 改为铺满内容区，
  行 / 卡片网格跟着窗口变宽（实测 1920 → 行宽 1662px、2560 → 2302px、980 → 722px）。
  设置页仍保留 620px 的表单列宽 —— 表单拉伸到 1600px 反而难读
- **置顶 / 隐藏窗口作用错对象**：工具箱按钮在主窗口内点击，那一刻前台窗口是
  Kitova 自己；改为后台轮询记录「最近用过的外部窗口」（按进程 ID 过滤），
  执行时作用于该窗口
- **开发目录 / 系统插件的页面打不开（白屏）**：`plugin://` 一直按「已安装目录 + ID」
  拼路径，而 `KITOVA_PLUGIN_DIR` 里的插件不在那个目录下 → 资源全部 404。
  现在按注册表里的实际 `dir` 解析；路径穿越防护不变（仍是规范化 + 目录前缀校验）
- **看板布局迁移**（v2 → v3）：宿主自带能力的来源标识 `builtin:<key>` 迁移为
  `plugin:system:<key>`（`layout.rs::sanitize`，幂等）。不迁移的话，旧看板上的「计时器」
  与工具箱里那一项对不上，会被显示成「未加入看板」，再点一次就摆出第二份
- README 权限表：`window` 此前标成「宿主侧强制」，但它**没有任何一处 `require` 校验**
  （内置动作由宿主自身执行，插件动作通道未开放），已改为如实标注
- `src/main.ts` 缺文件末尾换行，导致 `format:check` 失败

## [0.2.0-beta.2] - 2026-12-07

### 变更

- **UI 信息层级与提示清理**
  - 快捷面板移除页面级统计、重复扫描/排序标签、重复插件结果状态和例行成功提示
  - 命令面板入口收敛到全局标题栏，删除侧栏与工作台重复入口
  - 工作台搜索改为纯筛选，执行统一回到结果卡片
  - 插件、工具库、插件市场和工作台的页面标题只说明任务，数量统一留在筛选器旁
  - 删除“无描述”“未设置”等重复占位，以及实现过程、开发路径和自动刷新等系统噪音
  - 错误、进度、待处理等影响决策的状态提示保持不变

### 文档

- 在 UI 规范中补充数量归属、状态反馈和低价值提示约束。

## [0.2.0-beta.1] - 2026-11-30

### 新增

- **Windows CI 与发布基础设施**
  - GitHub Actions 在 `windows-latest` 执行完整 `pnpm run check`
  - `master` 要求 `Windows / full check` 通过后才能合并
  - Rust target 与依赖缓存覆盖宿主及所有官方插件 sidecar
- **Tauri Beta 更新链路**
  - 加入 `tauri-plugin-updater` 与 NSIS updater 产物
  - GitHub `release` Environment 保存更新签名密钥
  - 手动触发的 Beta Release 工作流发布版本化 Pre-release
  - 固定 `updater-beta` Release 作为可变更新清单入口
  - 设置页支持检查更新、下载进度、取消下载与安装重启

### 注意

- 当前发布包未配置 Windows Authenticode 证书，Windows 仍可能显示“未知发布者”。
- 更新包本身使用 Tauri 更新签名校验，不能与 Authenticode 混为一谈。
