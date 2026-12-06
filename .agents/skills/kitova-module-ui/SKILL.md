---
name: kitova-module-ui
description: "Kitova 插件 UI 设计与实现规范。新增、修改、重构或评审任何 Kitova 插件页面、独立插件窗口、module 插件、plugin.json 窗口配置、插件主题、表单、预览区、状态和快捷键时必须使用；触发词包括插件 UI、插件窗口、独立窗口、plugin://、plugin.json、decorations、插件主题、插件页面、模块插件、市场插件、高 DPI、DPI 缩放、2K、4K、字体太小、多分辨率。不要把它当作宿主主应用页面规范。"
---

# Kitova 插件 UI 规范

## 目的

这份 skill 只回答一件事：怎样为 Kitova 设计一个**属于 Kitova、但独立运行的插件 UI**。

插件是宿主分配的 `plugin://` WebView 窗口，不是主应用里的 Vue 路由页。它需要共享 Kitova 的视觉语言，但**不能复制主应用的 48px 顶栏、224px 侧栏、白色工作纸面或一级导航**。

非视觉的契约、开发目录、市场包和主程序能力接入走同级 [kitova-plugin-development](../kitova-plugin-development/SKILL.md)。本 skill 只负责插件窗口呈现；不要把插件页组件搬进宿主快捷面板。

## 适用范围

适用：

- `module` 类型插件及其完整独立窗口；
- 声明 `window.chrome = "host"`、由宿主提供标题栏与 Footer 的插件；
- 通过 `window.chrome = "custom"` / `decorations: false` 自绘标题栏的插件；
- `plugin-sdk/market/packages/*-src/`、系统插件和开发目录里的插件 UI；
- 插件里的表单、预览、结果、历史、空态、错误态、底部快捷键栏；
- 插件清单中与窗口尺寸、图标和功能入口相关的 UI 决策。

不适用：

- Kitova 主应用的工作台、工具库、插件管理页、市场页和设置页；
- 宿主公共 `App.vue` 外壳的重构；
- 只做执行、没有界面的 `action` 插件。

## 权威顺序

1. `plugin-sdk/README.md` 与 `plugin-sdk/schema/plugin.schema.json`：插件能力和清单事实；
2. `src/styles/tokens.css` 与 `src/styles/base.css`：可复用的视觉令牌和组件；
3. 已有的同类插件源码，优先参考 `plugin-sdk/market/packages/qrcode-src/`；
4. 当前插件文件：保留真实业务、权限、存储、sidecar 和键盘操作。

插件与宿主不是同一份 CSS 运行时。仓库内构建的 Vue 插件可导入 `@host/styles/tokens.css` 与 `@host/styles/base.css`；纯 HTML 插件必须在插件包内携带自己的样式，不能假设宿主会把 `base.css` 注入页面。

## 先判断插件形态

### action

没有插件 UI。不要为了“动作插件”新增窗口或大块页面；结果通过宿主提示、通知或下一次用户操作体现。

### module

这是本 skill 的主要对象。它拥有完整窗口界面，适合输入、预览、编辑、历史和多步骤工作流。

### widget

当前宿主看板已经移除，`widget` 没有稳定承载物。不要基于已删除的看板桥设计新 UI；需要常驻界面的能力应改为 `module`。

## 插件窗口外壳

### 原生标题栏

默认 `chrome: "native"`。此时不要在页面顶部再造一条“假标题栏”，直接从插件页头或内容开始。

### 宿主标题栏（推荐给完整工具）

需要稳定品牌、页签、窗控和 Footer 时，在 `plugin.json` 声明：

```json
{
  "window": {
    "width": 1080,
    "height": 720,
    "minWidth": 900,
    "minHeight": 600,
    "decorations": false,
    "chrome": "host",
    "resizable": true
  }
}
```

宿主 Shell 负责：

- 插件名称、版本和状态徽标；
- 2–5 个一级页签；
- 置顶、最小化、最大化 / 还原、关闭；
- 底部状态和快捷键提示；
- iframe 尺寸与窗口生命周期。

插件内容只渲染业务界面，通过 `window.KitovaChrome` 同步状态：

```js
window.KitovaChrome?.setState({
  title: "JSON 工具",
  badge: "仅本地处理",
  tabs: [
    { id: "edit", label: "编辑" },
    { id: "diff", label: "比对" },
  ],
  activeTab: "edit",
  footerItems: [{ keys: ["Ctrl", "Enter"], label: "格式化" }],
  footerStatus: "已就绪",
  footerTone: "ok",
});

window.KitovaChrome?.onTab((id) => {
  // 切换插件内部视图
});
```

关闭前需要保存时调用统一桥 `window.KitovaWindow?.close()`；需要阻止关闭时仍使用
`window.KitovaChrome?.onBeforeClose(() => busy ? false : true)`，不要在 Host iframe 内直接注册 Tauri `onCloseRequested`。
Host 内容页不得再绘制第二条标题栏或 Footer，也不要把全局快捷键重复画在页内。
参考实现：`plugin-sdk/market/packages/qrcode-src/`、
`plugin-sdk/market/packages/json-formatter-src/`。

### 自绘标题栏

只有需要完全控制窗口外壳时才使用 `chrome: "custom"`：

```json
{
  "window": {
    "width": 1080,
    "height": 720,
    "minWidth": 900,
    "minHeight": 600,
    "decorations": false,
    "chrome": "custom",
    "resizable": true
  }
}
```

自绘标题栏遵循旧版二维码插件的模式：

- 固定 36px 高，背景/文字/边框使用 `--kt-chrome-*`；
- 左侧放插件身份图标与标题，中部按需放 2–5 个一级 tab，右侧放置顶、最小化、最大化/还原、关闭；
- 所有窗控统一调用 `window.KitovaWindow`：`close()`、`minimize()`、`toggleMaximize()`、`setAlwaysOnTop()`；不要使用浏览器 `window.close()`；
- 只有 2–5 个同等层级的模式才放标题栏 tab；更多设置应进入页面工具栏或内容；
- 标题、空白和间隔区可设置 `data-tauri-drag-region`，按钮、tab 和输入控件不可拖拽；
- 窗控使用线性 SVG，`fill: none`、`stroke: currentColor`，每个按钮有 `aria-label`；
- 关闭按钮悬停使用 Windows 习惯的 `--kt-chrome-close-hover`；
- 最大化状态要从真实窗口同步，不能只翻转本地图标。

### 内容与底栏

推荐骨架：

```text
窗口根节点 100vh，flex column，overflow hidden
├─ 原生标题栏 / 自绘标题栏（仅 native/custom）
├─ 可选草稿/警告条
├─ 主内容 flex:1; min-height:0
└─ 可选底部快捷键/状态栏
```

- 主内容区承担页面滚动；窗口整体不滚动；
- 底部状态栏只在需要展示快捷键、同步状态、引擎信息或进度时出现；
- 底栏用 `.kbd-bar` 的视觉语言，内容可换行但不得遮住主操作；
- `body` 设置 `overflow: hidden`，避免无边框窗口边缘露出滚动条或底色缝隙。

## 插件页面结构

一个插件窗口首先回答一个工作问题，例如：

- 我正在编辑什么？
- 生成/转换结果是否已经可用？
- 下一步是预览、复制、导出还是重试？

常见结构：

| 任务              | 推荐结构                               |
| ----------------- | -------------------------------------- |
| 编辑器 + 实时结果 | 左侧编辑/参数，右侧预览/结果；各自滚动 |
| 导入 + 解析结果   | 左侧文件/拖拽区，右侧结果列表或详情    |
| 生成器            | 上方参数和主操作，下方预览与导出       |
| 历史/管理         | 顶部搜索与筛选，列表/详情同屏或可展开  |

布局由插件业务决定，不要求所有插件使用同一分栏。只要求主次清楚：一个主工作区，一个辅助预览/结果区，并且页面动作只有一个视觉主操作。

## 视觉语言

插件应像 Kitova 里的一个工具窗口，而不是独立品牌的网页后台。

- 外壳使用冷中性钢灰，内容使用纯中性面板；
- 氧化蓝 `--kt-accent` 只用于主操作、当前 tab、焦点和必要状态；
- 不使用大标题 hero、营销插画、装饰性渐变、玻璃拟态和无意义统计卡；
- 插件品牌色可以出现在图标或内容预览中，但按钮、边框、焦点和状态仍优先使用 Kitova 语义令牌；
- 内容型数据保持自身颜色，尤其是二维码、图片、代码高亮和图表。

### 颜色

优先使用：

| 用途             | 令牌                                                                     |
| ---------------- | ------------------------------------------------------------------------ |
| 窗口底色         | `--kt-bg`                                                                |
| 面板/卡片        | `--kt-surface`、`--kt-surface-2`、`--kt-surface-hover`                   |
| 边框             | `--kt-border`、`--kt-border-strong`                                      |
| 文字             | `--kt-text`、`--kt-text-dim`、`--kt-text-muted`                          |
| 外壳             | `--kt-chrome-bg`、`--kt-chrome-border`、`--kt-chrome-fg`                 |
| 主操作/选中/焦点 | `--kt-accent`、`--kt-accent-soft`、`--kt-accent-fg`                      |
| 状态             | `--kt-success`、`--kt-warning`、`--kt-danger`、`--kt-running` 及 `-soft` |

纯 HTML 插件没有导入宿主 CSS 时，应在插件自己的 CSS 中定义同等语义的变量，并保持浅/深两套值。不要在组件规则里散落 `#fff`、`rgb(...)` 或只适合一个主题的硬编码颜色。

### 字体与密度

- 界面字体优先 Segoe UI Variable Text / Segoe UI / Microsoft YaHei UI；
- 技术值、载荷、版本和日志使用 Cascadia Mono / Consolas；
- 字号集中在 `--kt-fs-xs` 到 `--kt-fs-lg`；独立窗口页标题可用 `--kt-fs-2xl`，不使用网页式 32–48px 标题；
- 正文、输入值、按钮和可操作标签不得低于 `--kt-fs-sm`；
- 辅助元数据不得低于 `--kt-fs-xs`；禁止为了塞内容写 6–10px 的正文；
- 固定像素字号只允许用于画布、图片水印等**内容型渲染**，不得用于 UI 文本；
- 间距走 4px 栅格；圆角优先 6 / 8 / 12 / 16px 令牌；
- 数字进度、字符数、尺寸与耗时使用 `tabular-nums`。

### 多分辨率、DPI 与缩放

这是所有插件页面的强制规范。目标是：**1080p、2K、4K 以及 100% / 125% / 150% Windows
缩放下，保持相同的字号层级、控件关系和视觉密度。** 不是把整个界面简单等比放大。

#### 先区分四件事

| 概念           | 说明                              | 用途                     |
| -------------- | --------------------------------- | ------------------------ |
| 物理像素       | 显示器真实像素，如 3840×2160      | 判断 2K / 4K 舒适档位    |
| 逻辑像素 / DIP | 系统 DPI 缩放后的应用坐标         | 窗口尺寸、布局、点击区域 |
| 窗口宽度       | 当前 WebView 可用宽度             | 响应式断点、列数、折叠   |
| 字号倍率       | 在系统 DPI 之上额外调整文字舒适度 | 2K / 4K 字体增强         |

必须遵守：

- **布局看窗口宽度**
- **字号看物理分辨率**
- **系统 DPI 交给 Windows / WebView**
- **图标与图片使用矢量或倍图**

不能按插件窗口宽度判断“2K / 4K”。同一个 1220px 插件窗口可能出现在 1080p、2K 或 4K 屏幕上。

#### 推荐的三层处理

1. **系统 DPI 层**
   - 使用逻辑像素和布局系统，不按物理像素写坐标
   - 不关闭 Per-Monitor DPI Awareness
   - 窗口拖动到不同 DPI 显示器后必须重新计算

2. **布局响应层**
   - 三栏、两栏、单栏按插件窗口宽度切换
   - 面板内部独立滚动，窗口整体不滚动
   - 始终声明并验证 `minWidth` / `minHeight`
   - 不把整个页面写死成固定像素坐标

3. **字号舒适层**
   - 使用 `initDisplayScale()` 估算物理宽度
   - 只放大字号、图标、行高和必要的控件高度
   - 不做整页 `zoom` 或 `transform: scale()`

#### 强制初始化

仓库内 Vue 插件必须在 `createApp(...).mount(...)` 前调用：

```ts
import { initDisplayScale } from "@host/lib/displayScale";

initDisplayScale();
createApp(App).mount("#app");
```

`initDisplayScale()` 会使用 `screen.width × devicePixelRatio` 估算物理宽度，并写入：

- `--kt-screen-scale`
- `data-screen-scale="standard | high | ultra"`
- `data-screen-scale-value`

默认舒适档位：

| 物理宽度    | 倍率 | 说明                 |
| ----------- | ---: | -------------------- |
| < 2200px    | 1.00 | 1080p / 2K 高缩放    |
| 2200–3199px | 1.12 | 2K 100% / 4K 150% 等 |
| >= 3200px   | 1.25 | 4K 100% / 4K 125% 等 |

这些阈值是视觉基线，不是布局断点；调整前必须在完整验证矩阵下截图对比。

纯 HTML 插件不能导入宿主模块时，复制同等逻辑：

```js
const physicalWidth = screen.width * devicePixelRatio;
const scale = physicalWidth >= 3200 ? 1.25 : physicalWidth >= 2200 ? 1.12 : 1;
document.documentElement.style.setProperty("--kt-screen-scale", String(scale));
```

```css
html {
  font-size: calc(16px * var(--kt-screen-scale, 1));
}
```

#### 字号与控件尺度

- UI 文本必须使用 `--kt-fs-*`、`--kt-icon-*` 或 rem，不写 6–10px 固定字号；
- 正文、输入值、按钮和可操作标签不得低于 `--kt-fs-sm`；
- 辅助元数据不得低于 `--kt-fs-xs`；
- 页标题使用 `--kt-fs-lg` / `--kt-fs-xl`，不要用网页式 32–48px Hero 标题；
- 允许固定 px 的例外：Canvas 水印、图片内容、代码画布等**非 UI 内容渲染**；
- 字号放大后同步检查按钮高度、输入框高度、行高和图标；
- 控件触控/点击区域不得因密度变化低于约 28px；
- 需要梯度缩放时，优先使用 `calc(Npx * var(--kt-screen-scale))`，不要复制多套组件。

#### 布局断点

断点依据**窗口或容器宽度**，而不是屏幕物理宽度。典型桌面工具可使用：

```text
< 900px       单栏 / 折叠辅助面板
900–1199px    两栏，主操作保持可见
1200–1599px   标准三栏
>= 1600px     增加留白或辅助信息，不无限拉宽正文
```

必须做到：

- 双栏变单栏时，主操作、导入按钮和导出入口不能消失；
- 表格/列表列多时优先内部横向滚动或减少次要列，不能裁掉关键字段；
- 最小窗口下允许面板滚动，不允许整页横向滚动；
- 高分辨率下不要滥用更多列，避免信息跨度过大；
- 同一组件在不同窗口宽度下保持原有信息优先级。

#### 图标与图片

- UI 图标优先使用 SVG、Segoe Fluent Icons / MDL2 Assets 或 `--kt-icon-*`；
- 不使用单一低分辨率位图作为界面图标；
- 内容图片使用 `image-set()`、`srcset` 或原始分辨率；
- Canvas 输出与 UI 字号缩放解耦，不能把屏幕倍率写进图片内容；
- 主题、滤镜和缩放不得污染图片、二维码、代码高亮等业务内容。

#### 多显示器与变化响应

- 监听窗口 `resize`、屏幕方向变化和 DPI 变化；
- 窗口移动到另一块显示器后重新计算字号档位；
- 不缓存旧屏幕倍率；
- 不依赖主显示器分辨率；
- 截图验证时同时记录：屏幕物理尺寸、Windows 缩放、窗口逻辑尺寸和 `devicePixelRatio`。

#### 禁止事项

- 禁止用整页 `zoom` 解决字号；
- 禁止用 `transform: scale()` 缩放整个应用；
- 禁止按 1920×1080 写死坐标；
- 禁止按插件窗口宽度冒充屏幕分辨率；
- 禁止用 6–10px 字号塞更多内容；
- 禁止只测 1080p 100%；
- 禁止只调整字体却忽略行高、图标和控件高度；
- 禁止只在 4K 上变大、1080p 上又回到不可读的小字。

#### 验证矩阵

至少验证以下组合：

| 分辨率    | Windows 缩放 | 检查重点                          |
| --------- | -----------: | --------------------------------- |
| 1920×1080 |         100% | 基线字号、最小窗口、三栏/两栏切换 |
| 2560×1440 |         100% | 2K 倍率、面板密度、表格列         |
| 2560×1440 |         125% | 逻辑窗口变化后的布局              |
| 3840×2160 |         100% | 4K 倍率、按钮高度、文字是否过大   |
| 3840×2160 |         150% | 逻辑窗口约 2560px、混合 DPI 场景  |

每个组合都要检查：

- 默认尺寸与最小尺寸；
- 浅色与深色主题；
- 无文字裁切、控件重叠、整页横向滚动；
- 字号层级一致，次要信息仍明显弱于主信息；
- 用户主操作在最小窗口下仍可达；
- 截图对比时保持同一信息密度和视觉节奏。

### 图标

- 功能图标使用 Segoe Fluent Icons / Segoe MDL2 Assets 的码位或线性 SVG；
- 不使用 emoji 作为主要功能图标；
- 图标颜色用 `currentColor`，尺寸走 `--kt-icon-*`；
- 只显示图标的按钮必须有 `aria-label` 和 `title`。

## 组件语言

优先复制当前二维码插件的成熟模式，而不是新造整套控件。

### 按钮

- 一个区域只露出一个视觉主操作，使用深色实心或氧化蓝实心；
- 次要动作使用 `.btn.ghost` 或 `.btn.subtle-primary`；
- 危险动作使用 danger 语义，并需要确认或可撤销路径；
- 禁用态说明原因，不提供点击后必然报错的按钮。

### 输入与表单

- 标签在字段上方，辅助说明在字段下方；
- 输入、文本域、下拉框和滑杆的边框、焦点环和错误态统一；
- 校验错误紧贴字段，不能只在页面顶部弹 toast；
- 输入会实时影响预览时，明确显示“自动更新”或“已保存”；
- 破坏性清空使用行内确认，避免浏览器原生 `confirm`。

### 预览与结果

- 预览区是中性舞台，用 surface、边框和间距衬托内容；
- 结果状态区分空、加载、成功、失败；
- 技术错误先给用户能理解的下一步，详细堆栈放进可折叠“技术细节”；
- 复制/导出后同时给按钮附近反馈与可回看的页面状态。

### 列表与卡片

- 高密度管理使用行式列表，少量选择/比较使用卡片；
- 整张卡已经负责打开或执行时，不再放重复的“打开”按钮；
- 卡内存在真实独立操作时，按钮需要 `stopPropagation`，并保持键盘顺序；
- 当前选中用浅底、文字/图标变化或强调线表达，不用左侧竖条代替选中状态。

## 主题初始化

插件内容不继承宿主主窗口的手动主题选择。`host` / `custom` 或需要自定义配色的插件
仍必须主动解析原生窗口主题；Host Shell 本身使用宿主设计令牌。

仓库内 Vue 插件采用以下顺序：

1. 调用 `getCurrentWindow().theme()`；
2. 没有结果时回退到 `prefers-color-scheme`；
3. 监听 `onThemeChanged` 和媒体查询变化；
4. 同步设置 `document.documentElement.dataset.theme` 与 `style.colorScheme`。

参考实现：`plugin-sdk/market/packages/qrcode-src/src/main.ts`。

不要在插件里读取或修改宿主主窗口的 `localStorage` 来猜主题；两者不同源。视觉验收至少覆盖浅色和深色，确保边框、焦点、禁用和错误状态都可读。

## 状态语义

每个异步区域都必须设计四种状态：

1. **空态**：解释为什么为空，并提供选择文件、输入内容、生成或重试；
2. **处理中**：骨架、进度或明确文案，不闪成空白；
3. **成功**：结果留在页面上，并说明能否复制、导出或继续处理；
4. **错误**：原因 + 下一步动作，技术细节按需展开。

其他状态：

- 警告使用 warning-soft，说明风险、影响范围和恢复方式；
- 危险使用 danger-soft，只用于删除、覆盖和不可恢复操作；
- 禁用同时给出原因，不把 disabled 当作唯一说明；
- 颜色不是唯一信号，状态标签必须带文字；
- toast 只用于轻量反馈，不能替代页面内的持久状态。

## 权限与能力反馈

插件 UI 不能管理宿主权限，也不能提供“自我授权”按钮。

- 只声明业务真正需要的能力；多声明只会增加用户授权成本；
- 插件窗口只能调用宿主白名单中的能力桥，例如 `storage_*`、`clipboard_*`、`quick_input_take`、`launcher_register_provider` / `launcher_query_response`、`notify`、`native_call`；具体以 `src-tauri/capabilities/plugin.json` 为准；
- 调用失败时区分“未声明”“未授权”“原生进程失败”“用户取消”等不同原因；
- 权限错误应说明用户需要到宿主的插件管理页处理，不要承诺在当前窗口内修复；
- 原生调用处理 loading 与超时，不要在没有反馈的情况下冻结界面；
- 任何会读取或写剪贴板、发起通知、写本机文件的操作，在界面中应有一句话的数据去向说明。

## 隐私与破坏性操作

- 历史、草稿和偏好默认存本地；若未加密，界面要明确提示，尤其是密码、WiFi 等敏感数据；
- 清空历史、覆盖草稿、删除安装包等操作要有明确目标与恢复边界；
- 联网能力受 CSP 与能力模型约束，不要在 UI 里暗示插件可自由上传数据；
- 生成结果和图片预览不得被主题滤镜、半透明遮罩或混合模式污染；
- 草稿保存失败时保留当前页面内容，并显示可关闭的 warning 条，不能静默丢弃。

## 响应式与窗口尺寸

窗口尺寸来自 `plugin.json.window`，不是浏览器视口的偶然结果。

- 默认窗口仅用于简单插件：520×460，有系统标题栏；
- 多栏工作台显式声明宽高和最小尺寸；
- 当前二维码插件使用默认 1080×720、最小 900×600；
- `minWidth` / `minHeight` 必须与真实 UI 的最小可用尺寸一致，不能为了“能缩小”随意设得过低；
- 主布局在最小尺寸下不裁切、不重叠、不出现整页横向滚动；
- 窄宽度下双栏可改为上下布局，但底部主操作和导出路径不能消失；
- 多栏面板各自滚动，整窗只保留标题栏和可选的固定底部状态。

## 无障碍与键盘

- 所有交互元素有可见 `:focus-visible`；
- 标题栏 tab 使用 `role="tablist"`、`aria-selected` 和清晰焦点；
- 图标窗控与图标操作有可访问名称；
- 键盘快捷键必须画在界面上，例如底部 `.kbd-bar`；
- 常见快捷键：`Ctrl+1/2/3` 切 tab、`Ctrl+S` 主保存、`Ctrl+Shift+C` 复制、`Esc` 关闭或取消；
- 对话框管理初始焦点、焦点返回与 `Esc`；
- 动态结果通过 `aria-live` 播报；
- 文本对比度达到 WCAG AA，支持 `prefers-reduced-motion`。

## 插件清单与 UI 一致性

实现 UI 时同步检查 `plugin.json`：

- `name` 与窗口标题一致，名称不超过 32 字符；
- 有界面的功能使用 `kind: "module"` 并提供 `entry`；
- 声明 `chrome: "host"` 时，页面没有重复标题栏，并正确提交 `KitovaChrome` 状态；
- 声明 `chrome: "custom"` 或旧清单 `decorations: false` 时，页面实现完整标题栏与窗控；
- `width` / `height` / `minWidth` / `minHeight` 与真实布局一致；
- 功能的 `icon` 使用 Fluent Icons / MDL2 共有码位，不使用 emoji；
- `features[].permissions` 是插件 `permissions` 的子集；
- 新增权限后提示用户需要重新授权；
- 升级时保留本地草稿与历史的数据兼容路径。

## 实施流程

1. 判断 `action` / `module` / `widget`，UI 工作只落在 `module`。
2. 找到插件目录、`plugin.json` 和现有入口，不要只改一个孤立的 HTML 文件。
3. 优先选择 `native` 或 `host`；只有完全控制外壳时才用 `custom`，并一次补齐拖动与四个窗控。
4. 选择业务布局，明确主任务、辅助预览和唯一主操作。
5. 建立主题、令牌、按钮、字段、panel、empty 和底部快捷键语言。
6. 接入真实能力桥：storage、clipboard、notification、native；补齐空/加载/错误/禁用。
7. 在默认尺寸与最小尺寸截图检查，并在 2K/4K 模拟屏幕下验证 `initDisplayScale()`；再测浅色/深色、焦点和长文本。
8. 构建并打包插件；若插件在市场中，同步更新版本、清单和包内容。

## 常见错误

- 把插件做成主应用的精简版，重复添加一级侧栏或 48px 顶栏；
- 声明 `chrome: "host"` 却仍自绘标题栏 / Footer，或没有提交 `KitovaChrome` 状态；
- 声明 `chrome: "custom"` 却没有完整实现拖动、置顶、最小化、最大化和关闭，或没有使用 `window.KitovaWindow`；
- 在系统标题栏已经存在时再画一条假标题栏；
- 把插件当作宿主路由，尝试调用权限管理、市场安装或配置命令；
- 只声明 `storage` 却调用剪贴板，导致点击后才报错；
- 用 emoji 当功能图标，或图标码位只存在于一代 Windows 字体；
- 在纯 HTML 插件里假设 `@host/styles/base.css` 已被注入；
- 只适配白色主题，深色下边框、禁用态和错误态不可读；
- 只写 `min-width` 而忽略最小高度、内部滚动与主操作可达性；
- 整卡已能打开还放重复按钮，或整卡可点但键盘无法触发；
- 结果失败只弹 toast，页面仍保留旧数据或空白；
- 清空、覆盖、删除没有确认、恢复路径或风险说明；
- 给二维码、图片、代码高亮加主题滤镜；
- 只改源码不更新 `plugin.json` 的窗口尺寸、权限或功能图标；
- 只改开发目录不重新打包，市场安装的版本仍是旧 UI。

## 交付报告

```text
插件：<id> / <name>
形态：module / action（仅说明无 UI）
入口：plugin-sdk/... 或 <插件目录>
窗口：decorations；默认尺寸；最小尺寸
外壳：原生标题栏 / Host 标题栏 / 自绘标题栏
页面结构：主工作区 / 辅助区 / 底栏
能力：storage / clipboard / notification / native
规范检查：主题、状态、空态、错误、焦点、快捷键
清单同步：plugin.json 已更新 / 无需更新
验证：默认尺寸 / 最小尺寸 / 浅色 / 深色 / build
未覆盖：...
```

## 验收清单

- [ ] 这是插件 UI，没有复制主应用侧栏或白色工作纸面；
- [ ] `action` 没被强行加入界面，`module` 有明确 `entry`；
- [ ] `chrome: "host"` 时没有重复外壳，页签、状态与 Footer 已通过 `KitovaChrome` 同步；
- [ ] `chrome: "custom"` / 旧清单 `decorations: false` 时存在完整自绘标题栏和窗控；
- [ ] 拖动区与按钮/tab 分离，窗控都有可访问名称；
- [ ] 主内容区独立滚动，整窗没有纵向或横向页面滚动；
- [ ] 在清单声明的默认尺寸和最小尺寸下不裁切、不重叠；
- [ ] 已调用 `initDisplayScale()`，2K/4K 下文字与图标不会仍按 1080p 尺寸显示；
- [ ] UI 文本没有 6–10px 固定字号，正文/按钮/输入不低于 `--kt-fs-sm`；
- [ ] 一个区域只有一个视觉主操作，次要动作层级清楚；
- [ ] 颜色、字体、间距、圆角、阴影有统一语义来源；
- [ ] 纯 HTML 插件自带样式，不依赖宿主 CSS 注入；
- [ ] 插件主动解析原生窗口主题，浅色/深色均可读；
- [ ] 空态、处理中、成功、错误和禁用都有明确下一步；
- [ ] 权限错误、原生 sidecar 超时和用户取消有不同反馈；
- [ ] 整卡可执行时没有重复“打开/运行”按钮；
- [ ] 内容型数据没有被主题色、滤镜或遮罩污染；
- [ ] 键盘焦点可见，快捷键画在界面上；
- [ ] 隐私、清空历史和覆盖数据有明确风险说明；
- [ ] 在 1920×1080、2560×1440、3840×2160 及 125%/150% 缩放下保持统一字号层级；
- [ ] `plugin.json` 的名称、图标、窗口、权限、features 与 UI 一致；
- [ ] 开发目录、构建产物和市场安装包使用同一版 UI。
