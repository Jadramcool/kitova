# Kitova 公共 UI v2

第一轮视觉设计稿，基于当前 Kitova 主窗口和二维码独立工具窗重新建立公共界面语言。

## 设计结论

- Direction：`framed-sheet`，seed `2137813244`
- 布局：钢灰色 L 形窗口外壳，白色工作纸面，纸面向右、向下留 8px
- 字体：Segoe UI Variable Text；Cascadia Mono 只用于快捷键、版本和标识
- 颜色：中性钢灰承担结构，`#1b6c80` 氧化蓝只用于选中、焦点与主任务
- 组件：统一按钮、字段、状态、工具行、列表详情、空态、提示与二维码预览台
- 屏幕：默认窗口 `980 × 660`，最小窗口 `780 × 540`；二维码窗口默认 `1080 × 720`，最小 `900 × 600`

## 设计判断

产品不是“后台看数据”，而是一张随时取用工具的桌面工作台。主窗口的首要问题：

> 我现在能运行什么，下一步在哪里？

因此工作台首屏把搜索、快捷运行和最近使用放在最高层级；“总览数据”和装饰性指标被删除。

插件页的首要问题：

> 哪些插件在工作，它们提供了什么，会访问什么？

列表与详情同屏，插件状态、已提供工具和权限范围沿着同一条阅读路径排列。

二维码页的首要问题：

> 当前二维码是否已经可以导出？

沿用现有页面的关键逻辑：编辑在左、实时结果在右，主任务只围绕“预览并导出”展开。二维码矩阵是主角，保持黑白和高对比，不被主题色污染。

## 与现有实现的映射

这些设计稿只用于视觉评审，没有改动当前 Vue 业务代码。下一轮落地时建议按以下顺序：

1. 将本稿颜色、字号、间距、圆角写入 `src/styles/tokens.css`，保留主题、字号、密度三项用户偏好。
2. 将标题栏、左右工作区和工具纸面抽成公共 shell，主窗口与插件窗口共用同一套窗口控件和身份区。
3. 将 `.btn`、输入框、`.tag`、`.empty`、列表行映射到本稿的按钮、字段、状态、空态和工具行。
4. 工作台先用行式工具清单替换当前重量过高的卡片网格；常用工具保留独立快速入口。
5. 插件页采用列表 + 详情检查器，保留现有插件目录、授权与启停状态。
6. 二维码窗口沿用左侧表单、右侧预览与固定导出条，逐项迁移现有生成、识别和历史逻辑。
7. 最后补齐深色主题、紧凑密度、空态、加载、错误和焦点态。

## 文件

- `workbench.html`：主窗口工作台
- `plugins.html`：插件管理（列表 + 详情）
- `qrcode.html`：二维码独立工具窗
- `components.html`：公共组件和工具行基线
- `settings-preview.html`：直接挂载真实 `App.vue`；默认预览工作台，加
  `?page=settings` 预览外观主题页
- `clipboard-preview.html`：直接挂载真实 `ClipboardView.vue`，注入固定剪贴板样例；
  支持 `theme` / `scale` / `density` 与 `state=empty|error`
- `qrcode-live-preview.html`：直接挂载二维码插件真实 Vue 组件，并用模拟 sidecar
  矩阵呈现生成页；支持 `theme=light|dark`
- `system-info-preview.html`：直接挂载系统信息真实组件，注入 CPU / GPU / 电池 /
  网络 / 多显示器 / 内存进程 / 磁盘样例，用于 P1 布局与窄窗口检查；
  加 `?memory=processes` 可直接预览内存 Top 3，加 `?theme=dark` 可检查深色主题，
  加 `?battery=discharging` 可检查电池设备直接报告的放电速度
- `system-info-layout-options.html`：CPU / 内存区域三个布局方案；使用
  `?v=a|b|c` 切换双卡仪表、紧凑资源带与非对称主次布局
- `assets/ui.css`：本轮静态原型样式
- `assets/qr-sample.png`：可扫描的真实示例二维码，内容为“Kitova · 二维码生成器 · 全部在本地完成”
- `exports/settings-appearance-light.png`：主题页浅色、中号字、舒适密度
- `exports/settings-appearance-dark.png`：主题页深色、大号字、紧凑密度
- `exports/workbench-sidebar-collapsed.png`：工作台侧栏折叠状态
- `exports/clipboard-light.png`：剪贴板历史默认窗口浅色
- `exports/clipboard-dark.png`：剪贴板历史默认窗口深色
- `exports/clipboard-min.png`：剪贴板历史最小窗口
- `exports/clipboard-compact-detail.png`：窄宽度下列表切换到详情
- `exports/qrcode-live-light.png`：二维码插件真实组件浅色
- `exports/qrcode-live-dark.png`：二维码插件真实组件深色
- `exports/qrcode-live-min.png`：二维码插件最小窗口
- `exports/json-tool-light.png`：JSON 工具真实编辑页
- `exports/json-tool-dark.png`：JSON 工具真实深色编辑页
- `exports/json-tool-diff.png`：JSON 工具结构比对结果
- `exports/system-info-layout-a.png`：CPU / 内存双卡仪表方案
- `exports/system-info-layout-b.png`：CPU / 内存紧凑资源带方案
- `exports/system-info-layout-c.png`：CPU / 内存非对称主次方案
- `exports/system-info-layout-c-final.png`：最终 C 方案真实组件概况
- `exports/system-info-layout-c-top3.png`：最终 C 方案内存 Top 3 视图
- `exports/system-info-layout-c-min.png`：最终 C 方案最小窗口概况
- `exports/system-info-layout-c-top3-min.png`：最终 C 方案最小窗口 Top 3 视图
- `exports/system-info-layout-c-larger-font.png`：最终 C 方案放大字号后的默认窗口
- `exports/system-info-layout-c-larger-font-min.png`：放大字号后的最小窗口检查
- `exports/system-info-battery-card.png`：设备详情移除后的独立电池卡片
- `exports/system-info-battery-card-min.png`：最小窗口首屏检查
- `exports/system-info-battery-card-narrow-full.png`：窄窗口下电池卡片 2 × 2 指标布局
- `exports/system-info-battery-card-dark.png`：独立电池卡片深色主题检查
- `exports/system-info-battery-direct-rate.png`：电池设备接口直接报告的放电速度
- `exports/`：其余默认尺寸、最小尺寸和总览设计图

## 检查记录

静态原型在 980 / 1080 / 1440 宽度下通过 App 规则测量：所有页面 `0 FAIL / 0 WARN`。二维码页允许 `no-data-hue`，因为码面必须保持用户选择的黑白色并可被机器读取，不能为了界面配色改变数据颜色。

`lint.mjs` 仅保留 monospace 使用提示：快捷键、版本、尺寸和模块坐标属于产品 ID / 技术值，与 App 规则允许的第二字体职责一致。

示例内容：

- 快捷工具、最近使用、插件更新时间和二维码内容是评审样例，正式落地时应替换为运行时的真实数据。
- 二维码图由真实编码生成，并已用本地解码器验证可读。
