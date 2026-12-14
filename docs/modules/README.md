# 功能模块文档

每个功能模块一页，独立描述行为、边界、代码位置和已知限制；跨模块的架构约定见
[`../ARCHITECTURE.md`](../ARCHITECTURE.md)，当前状态与待办见 [`../DEVELOPMENT.md`](../DEVELOPMENT.md)。

| 模块               | 文档                                         | 说明                                                 |
| ------------------ | -------------------------------------------- | ---------------------------------------------------- |
| 工作台             | [workbench.md](workbench.md)                 | 快捷运行、最近使用、全部工具与隐藏窗口唤回           |
| 插件系统           | [plugin-system.md](plugin-system.md)         | 插件清单、窗口、权限 / ACL、启停与原生 sidecar       |
| 插件市场           | [plugin-market.md](plugin-market.md)         | 当前本地开发市场、维护流程与后续发布规划             |
| 剪贴板历史         | [clipboard-history.md](clipboard-history.md) | 监听、类型识别、固定、全文预览、独立窗口             |
| 速记               | [quick-note.md](quick-note.md)               | 全局热键、文字 / 贴图 / Windows 本机语音输入         |
| 计时器             | [timer.md](timer.md)                         | 番茄钟、倒计时、秒表与 Windows 到期通知              |
| 脚本运行           | [script-runner.md](script-runner.md)         | Python / Node.js / PowerShell 编辑、执行与输出       |
| 系统信息           | [system-info.md](system-info.md)             | CPU / GPU / 网络 / 显示 / 磁盘采样与独立窗口         |
| 工具箱与系统工具   | [toolbox.md](toolbox.md)                     | 输入面板、功能模型、8 个宿主功能                     |
| 二维码             | [qrcode.md](qrcode.md)                       | 独立市场插件、插件自有 `qr-core`、生成/识别/历史     |
| 二维码 UI 规范     | [qrcode-ui.md](qrcode-ui.md)                 | 视觉令牌、组件语言、状态语义；布局由模块自定         |
| JSON 工具 UI       | [json-formatter-ui.md](json-formatter-ui.md) | 独立窗口、编辑/比对双视图、主题与无障碍              |
| 文本工具           | [text-kit.md](text-kit.md)                   | 独立市场插件、本地编码/解析/生成/命名转换            |
| 图片工具箱         | [image-toolkit.md](image-toolkit.md)         | 独立市场插件、批量压缩/转换/缩放/裁剪/水印           |
| 文件工具箱         | [file-toolkit.md](file-toolkit.md)           | 独立市场插件、重命名/哈希/重复文件、原生 sidecar     |
| 网络工具箱         | [network-toolbox.md](network-toolbox.md)     | 独立市场插件、一键断网、上行限速与网络诊断           |
| 系统与 AI 监控     | [sys-ai-monitor.md](sys-ai-monitor.md)       | 独立市场插件、资源采样、AI 配额与局域网手机视图      |
| 场景切换           | [scene-switcher.md](scene-switcher.md)       | 独立市场插件、一键切换工作/游戏场景与撤回恢复        |
| API 工作台         | [api-workbench.md](api-workbench.md)         | 独立市场插件、HTTP 请求、环境变量、历史与 cURL       |
| 本地搜索           | [local-search.md](local-search.md)           | Everything 文件名搜索、打开 / 定位与快捷面板实时结果 |
| Flutter 调试工作台 | [flutter-packager.md](flutter-packager.md)   | 项目、设备、DAP 会话、热重载、调试、构建、测试与打包 |
