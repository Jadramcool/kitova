# RFC：插件主题与皮肤同步规范（`window.themeSync`）

- 状态：已实现（宿主 + `flutter-packager` 示范插件已完成对接）
- 更新日期：2026-12-20
- 关联模块：`plugin-sdk/schema/plugin.schema.json`、`src/composables/useTheme.ts`、`src/PluginHostView.vue`、`src-tauri/src/core/plugin.rs`、`src-tauri/src/plugin_window.rs`、`src-tauri/src/plugin_manager.rs`

## 1. 背景与目标

Kitova 宿主目前已经具备完整的主题与皮肤能力（浅色 / 深色 / 跟随系统、内置 `default` / `acrylic` / `liquid-glass` 皮肤、用户导入的自定义 JSON `--kt-*` 主题、独立窗口背景与不透明度），但插件内容页运行在独立 WebView 或 `http://plugin.localhost` iframe 中，与主窗口不同源、`localStorage` 不共享，因此目前存在两个缺口：

1. **只同步了深浅色，未同步皮肤与 `--kt-*` 设计令牌**：主程序切到亚克力、液态玻璃或自定义 JSON 主题时，只改变了主窗口和 `chrome: "host"` 的外壳（标题栏 / Footer），插件内容页完全拿不到皮肤状态和令牌。
2. **缺少显式的采用策略声明**：开发者目前只能靠“是否监听 `kitova:theme`”隐式决定要不要跟随宿主深浅色，无法声明“完全跟随宿主 UI”“仅跟随深浅色”或“完全自管主题”。

本规范的目标：

- 允许插件开发者在 `plugin.json` 中显式声明是否以及如何采用主程序主题；
- 在零额外权限、零 CSS 注入风险的前提下，把宿主深浅色、皮肤与白名单 `--kt-*` 令牌同步到 Vue 插件与纯 HTML 插件；
- 对现有插件 **100% 向后兼容**，不会因为主程序切换半透明皮肤而破坏未适配插件的可读性或内容画布。

非目标：

- 不要求插件放弃自身的局部主题开关或品牌色；
- 不把主程序 `localStorage` 直接暴露给插件；
- 不对二维码画布、图片预览、代码高亮等**内容型数据**施加皮肤滤镜或半透明遮罩。

## 2. 现状盘点

| 层级           | 当前已实现                                                                                                                                                                    | 缺失点                                         |
| -------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------- |
| 启动传参       | URL query 带 `?kt_theme=light\|dark`（`src-tauri/src/plugin_window.rs`、`src/PluginHostView.vue`）                                                                            | 未携带 `skin` / 自定义令牌，首帧若需皮肤会闪烁 |
| 运行时事件     | `set_host_theme` 调用 `win.set_theme(...)` 并派发 `kitova:theme`（`{ detail: { theme } }`）；`CHROME_BRIDGE_JS` 会向 iframe 转发（`src-tauri/src/plugin_manager.rs`）         | 未同步 `skin`、`skinId`、`tokens`、`policy`    |
| 主程序主题状态 | `src/composables/useTheme.ts` 已管理 `mode`、`isDark`、`skin`、`customThemes`、`standaloneBackdrop`、`standaloneOpacity`，并有 `safeTokenValue` 与 `/^--kt-[a-z0-9-]+$/` 校验 | 未将皮肤快照推送到 Rust 宿主                   |
| 插件清单       | `plugin.schema.json` `window` 中已有 `width`/`height`/`minWidth`/`minHeight`/`decorations`/`chrome`/`resizable`                                                               | 缺少主题同步策略字段                           |

## 3. 清单声明：`window.themeSync`

在 `plugin-sdk/schema/plugin.schema.json` 的 `window` 对象中新增可选字段 `themeSync`（对应 Rust `PluginWindowConfig` 与 `ResolvedPluginWindow`）：

```json
{
  "window": {
    "chrome": "host",
    "themeSync": "follow-host"
  }
}
```

### 3.1 策略枚举

| 值                          | 宿主行为                                                                                                                                                   | 适用场景                                                                          |
| --------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| `"mode-only"`（**默认值**） | 仅同步 `light` / `dark`（原生窗口主题、`?kt_theme=`、`kitova:theme` 中的 `theme` 字段），**不下发**宿主 `skin` / `--kt-*` `tokens`，不自动修改插件 `:root` | 向后兼容现有全部插件；以及二维码、图片编辑、取色器等需要严格中性底色的工具        |
| `"follow-host"`             | 同步深浅色 + `skin` + 经白名单校验的计算后 `--kt-*` 令牌，并由宿主桥在首帧前 / 变更时自动写入 `document.documentElement`                                   | 希望与主程序视觉融为一体的工作台型插件（如 `flutter-packager`、搜索、监控类工具） |
| `"custom"`                  | 宿主**不**自动注入任何 CSS 变量或 `data-theme` / `data-skin` 属性；仍保留只读 `window.KitovaTheme.get()` / `onChange()` 供插件按需参考                     | 拥有强独立品牌色或自带主题切换系统的插件                                          |

### 3.2 校验规则

- 缺省或非法值：缺省按 `"mode-only"` 处理；清单校验（Schema / `core/plugin.rs`）拒绝未知枚举值。
- 与 `chrome` 正交：`native`、`host`、`custom` 三种窗口外壳均可独立选择 `themeSync`。
- **优先级规则**：`plugin.json` 的 `window.themeSync` 决定**宿主侧是否下发/自动应用**；插件内部仍可随时提供“跟随宿主 / 浅色 / 深色 / 自定义”用户开关覆盖自身渲染。

## 4. 运行时同步协议

### 4.1 快照数据结构

```ts
export type PluginThemeSyncPolicy = "mode-only" | "follow-host" | "custom";
export type ResolvedThemeMode = "light" | "dark";
export type HostSkinName = "default" | "acrylic" | "liquid-glass" | "custom";

export interface HostThemeSnapshot {
  /** 深浅色（兼容既有字段） */
  theme: ResolvedThemeMode;
  /** 当前皮肤名 */
  skin: HostSkinName;
  /** 自定义 JSON 主题 ID，仅 skin === "custom" 时存在 */
  skinId?: string;
  /** 当前生效的 --kt-* CSS 变量（仅 policy === "follow-host" 或主动查询时提供） */
  tokens?: Record<string, string>;
  /** 本插件清单声明的策略 */
  policy: PluginThemeSyncPolicy;
  /** 独立窗口背景开关与不透明度（可选，见 §9 开放决策） */
  backdrop?: boolean;
  opacity?: number;
}
```

### 4.2 初始加载与防闪烁

- **URL 查询参数**（保留既有 `kt_theme`，追加可选 `kt_skin`）：
  - `mode-only` / `custom`：`?kt_theme=dark`
  - `follow-host`：`?kt_theme=dark&kt_skin=liquid-glass`（自定义主题时为 `kt_skin=custom`）
- **首帧注入（仅 `follow-host`）**：
  - 在 `chrome: "host"` 的 iframe 中，由 `CHROME_BRIDGE_JS` 在收到宿主初始握手（或页面脚本执行前通过宿主注入快照）立即应用 `dataset.theme`、`dataset.skin`、`dataset.skinId` 与白名单 `tokens`；
  - 在 `chrome: "native"` / `"custom"` 的独立 WebView 窗口中，通过窗口初始化脚本（`initialization_script`）写入当前宿主快照并调用同一套 `apply` 逻辑。
  - **关键约束**：`follow-host` 在重新应用新快照前必须移除**上一次由宿主写入的** `--kt-*` 变量集合（同 `useTheme.ts` 中的 `appliedCustomTokens`），避免从自定义主题切回 `default` 时残留旧变量。

### 4.3 运行时事件：`kitova:theme`（向后兼容）

扩展既有 `window.dispatchEvent(new CustomEvent("kitova:theme", { detail }))` 的 `detail`：

- 既有插件只读取 `event.detail.theme`（`"light" | "dark"`），**完全兼容**；
- `mode-only` 插件收到的 `detail` 包含 `{ theme, policy: "mode-only" }`（不附带 `tokens`）；
- `follow-host` 插件收到完整 `HostThemeSnapshot`，且宿主桥先自动应用到 `document.documentElement`，再派发 `kitova:theme`；
- `custom` 插件收到完整只读 `HostThemeSnapshot`（不含自动应用动作），仅当插件主动监听时生效。

### 4.4 统一只读桥：`window.KitovaTheme`

宿主桥向所有插件页面注入轻量的只读对象 `window.KitovaTheme`：

```ts
interface KitovaThemeBridge {
  /** 返回当前宿主主题快照的只读副本（不含宿主内部私有状态） */
  get(): HostThemeSnapshot;
  /** 订阅宿主主题变更，返回取消订阅函数 */
  onChange(handler: (snapshot: HostThemeSnapshot) => void): () => void;
  /** 手动将当前宿主 theme / skin / tokens 应用到目标元素（默认 document.documentElement） */
  apply(target?: HTMLElement): void;
  /** 移除由宿主桥应用到目标元素上的 data-* 与 --kt-* 覆盖 */
  clear(target?: HTMLElement): void;
}
```

典型使用方式：

1. **零代码接入（推荐）**：`plugin.json` 设置 `"window": { "themeSync": "follow-host" }`，页面所有 UI 使用 `--kt-*` 变量即可。
2. **局部跟随 + 用户可切换**：声明 `"themeSync": "custom"`（或 `"follow-host"`），在插件设置中提供“跟随宿主 / 浅色 / 深色”选项：
   - 选“跟随宿主”时调用 `KitovaTheme.apply()` 并在 `onChange` 中同步；
   - 选“固定浅色/深色”时调用 `KitovaTheme.clear()` 后写入插件自己的 `data-theme`。
3. **纯 HTML 插件**：无需引入 `@host/styles/skins.css`，因为宿主直接下发计算后的 `--kt-*` tokens，只要组件样式引用 `var(--kt-bg)`、`var(--kt-surface)`、`var(--kt-text)`、`var(--kt-border)`、`var(--kt-accent)` 即可实时换肤。

### 4.5 为什么下发计算后的 `tokens` 而不是只传 `skin` 名称

- 纯 HTML 插件（如 `json-formatter`、`scene-switcher`）没有打包 `@host/styles/skins.css`；
- 自定义 JSON 主题只存在于宿主 `localStorage`，插件无法跨源读取；
- 直接由宿主下发计算后且已通过白名单校验的 `--kt-*` 变量集合，**Vue 插件与纯 HTML 插件行为完全一致**，且无需额外网络请求或文件映射。

## 5. 不同外壳与材质透明处理

| 外壳类型                   | 深浅色                           | 皮肤 tokens           | 亚克力 / 液态玻璃背景透明                                                                                              |
| -------------------------- | -------------------------------- | --------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| `chrome: "host"`（iframe） | 宿主外壳 + iframe 同步           | 下发至 iframe `:root` | 插件根节点需背景跟随 `var(--kt-bg)` 或在透明皮肤下使用 `transparent`，以透出宿主外壳材质；外壳仍保持统一的边框与标题栏 |
| `chrome: "native"`         | `win.set_theme` + `kitova:theme` | 下发至窗口 `:root`    | 受系统标题栏和 `standaloneBackdrop` 约束，仅保证颜色令牌一致，不强行透明化非透明窗口                                   |
| `chrome: "custom"`         | `win.set_theme` + `kitova:theme` | 下发至窗口 `:root`    | 自绘标题栏使用 `--kt-chrome-*`，背景透明度由宿主窗口材质设置与插件 CSS 共同决定                                        |

## 6. 安全与权限边界

1. **无需新增权限**：主题颜色与皮肤属于只读外观偏好，不包含用户隐私数据，不在 `permissions` 中新增条目，不增加授权弹窗成本。
2. **令牌白名单校验**（在宿主前端与 Rust 端均需约束）：
   - 键名必须匹配 `/^--kt-[a-z0-9-]+$/`；
   - 值必须通过现有 `safeTokenValue` 规则：非空字符串、长度上限 `200`、禁止 `;` `{` `}` `<` `>`、`url(`、`expression(`、`@import`；
   - 限制单次下发的令牌总数上限（如 `256` 项）与序列化总大小上限（如 `32 KB`），防止异常自定义主题拖垮 IPC 或注入超大字符串。
3. **只读隔离**：`window.KitovaTheme` 只读，插件不能反向修改主程序主题或读写其他插件主题状态。
4. **内容型数据隔离**：延续 `kitova-module-ui` 规范——二维码、图片预览、代码高亮、图表等业务内容不得受主题滤镜、半透明背景或混合模式污染。

## 7. 宿主与插件实施清单（后续落地阶段）

1. **清单与类型**
   - `plugin-sdk/schema/plugin.schema.json`：`window` 增加 `themeSync`（`"mode-only" | "follow-host" | "custom"`，默认 `"mode-only"`）。
   - `src-tauri/src/core/plugin.rs`：新增 `PluginThemeSync` 枚举与字段解析，补单元测试。
2. **宿主主题状态上报**
   - 建议将 `set_host_theme` 保留以兼容既有调用，或新增 `set_host_appearance` 命令并同步 `src-tauri/commands.txt`、`generate_handler!`、capability 文件与 ACL 测试（按仓库规则执行）。
   - `src/composables/useTheme.ts`：在 `apply()`、`applySkin()`、自定义主题变更以及 `standaloneBackdrop` / `standaloneOpacity` 变更时提取当前生效的 `--kt-*` tokens 快照并上报宿主。
3. **宿主广播与桥注入**
   - `src-tauri/src/plugin_window.rs`：将 `HOST_THEME_DARK: AtomicBool` 升级为 `Mutex<HostThemeState>` 缓存完整快照；建窗时按插件 `themeSync` 生成初始 query 与 `initialization_script`；变更时向所有已打开插件窗口分发对应裁剪后的 `HostThemeSnapshot`。
   - `src-tauri/src/plugin_manager.rs`（`CHROME_BRIDGE_JS`）：注入 `window.KitovaTheme`，支持 `follow-host` 自动 apply/clear，并兼容旧 `kitova:theme` 监听。
   - `src/PluginHostView.vue`：同步将当前外壳 `skin` 与 `tokens` 通过 `postMessage`（`source: "kitova-host"`, `type: "theme"`）转发给已就绪 iframe（复用现有 `queuedPluginEvents` 队列避免竞态）。
4. **示范插件验证**
   - 选取 `flutter-packager` 作为首个声明 `"themeSync": "follow-host"` 的示范插件，移除其 `src/main.ts` 中多余的手写主题同步胶水逻辑（或保留兜底），验证实时切换效果。
5. **文档同步**
   - 落地后同步更新 `.agents/skills/kitova-module-ui/SKILL.md` 和 `docs/PLUGIN_DEVELOPMENT.md` 的主题章节。

## 8. 验收矩阵

| 场景                                            | `themeSync: "mode-only"` | `themeSync: "follow-host"`                 | `themeSync: "custom"`  |
| ----------------------------------------------- | ------------------------ | ------------------------------------------ | ---------------------- |
| 初始打开（浅色 / 深色）                         | 同步 `theme`             | 同步 `theme` + `skin` + `tokens`，无闪烁   | 不自动修改 `:root`     |
| 运行时切换浅 ↔ 深                               | 派发 `kitova:theme`      | 自动切换并派发事件                         | 仅派发事件，由插件决定 |
| 运行时切到 `acrylic` / `liquid-glass`           | 不改变插件皮肤与底色     | 自动应用对应 `--kt-*` 令牌                 | 仅派发事件             |
| 运行时切换自定义 JSON 主题再切回 `default`      | 无影响                   | 先应用新令牌，切回时清除旧自定义变量无残留 | 仅派发事件             |
| 异常自定义 token（含 `url(` / `;`）             | 不下发                   | 被宿主白名单丢弃                           | 不下发                 |
| 纯 HTML 插件（未引 `@host/styles`）             | 仅 `theme`               | 仅靠下发的 `--kt-*` 令牌即可正常换肤       | 由插件自管             |
| 分辨率与缩放（1080p / 2K / 4K, 100%/125%/150%） | 布局与对比度正常         | 布局与对比度正常，内容区无污染             | 正常                   |

## 9. 已拍板决策

1. **透明背景参数随快照下发**：`HostThemeSnapshot` 包含 `backdrop` 与 `opacity`（`35–100`），`follow-host` 同步写入 `data-standalone-backdrop` 与 `--kt-standalone-opacity`。
2. **全量 `--kt-*` 令牌下发**：宿主采集 `document.documentElement` 当前生效的全量 `--kt-*` 变量（含 `tokens.css`、`skins.css` 与自定义 JSON 主题），经键名 `/^--kt-[a-z0-9-]+$/` 与值安全白名单（单值上限 `512` 字符、数量上限 `256` 项、总大小上限 `64 KB`）校验后完整下发。
3. **1:1 完整视觉跟随**：主程序是什么深浅色、皮肤、自定义主题和透明度，声明 `"themeSync": "follow-host"` 的插件就完整同步为同一套视觉状态。`flutter-packager` 已作为首个示范插件完成升级。
