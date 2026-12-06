# Kitova 文档

## 功能模块

一个模块一页，独立维护；完整索引见 [modules/README.md](modules/README.md)。

- 宿主核心
  - [工作台](modules/workbench.md)
  - [插件系统](modules/plugin-system.md)
  - [插件市场（本地开发）](modules/plugin-market.md)
  - [工具箱与系统工具](modules/toolbox.md)
  - [设置页 UI](modules/settings-ui.md)
- 宿主工具
  - [剪贴板历史](modules/clipboard-history.md)
  - [速记](modules/quick-note.md)
  - [计时器](modules/timer.md)
  - [脚本运行](modules/script-runner.md)
  - [系统信息](modules/system-info.md)
- 市场插件
  - [二维码](modules/qrcode.md)
  - [文本工具](modules/text-kit.md)
  - [图片工具箱](modules/image-toolkit.md)
  - [文件工具箱](modules/file-toolkit.md)
  - [网络工具箱](modules/network-toolbox.md)
  - [API 工作台](modules/api-workbench.md)
  - [Flutter 调试工作台](modules/flutter-packager.md)
- UI 与实现规范
  - [二维码 UI 样式规范](modules/qrcode-ui.md)
  - [JSON 工具 UI](modules/json-formatter-ui.md)

模块索引：[modules/README.md](modules/README.md)

## 开发文档

- [插件开发手册](PLUGIN_DEVELOPMENT.md) · [快捷面板实时结果 provider](PLUGIN_LAUNCHER_RESULTS.md) · [仓库内插件开发 skill](../.agents/skills/kitova-plugin-development/SKILL.md)
- [开发状态与待办](DEVELOPMENT.md)
- [发布与更新](RELEASE.md)
- [架构设计](ARCHITECTURE.md)
- [UI 规范](UI.md)
- [快速上手](GETTING_STARTED.md)
- [贡献指南](../CONTRIBUTING.md)

## 约定

- `docs/` 只放当前有效的功能文档和开发文档。
- 调研、评审、验收快照等过程材料不放 `docs/`；需要留档时移入根目录
  `_archive/`（已加入 `.gitignore`）。
- 功能行为变化时先改对应模块文档；跨模块约束改 `ARCHITECTURE.md` / `UI.md`。
- 里程碑、版本状态和验收缺口统一维护在 `DEVELOPMENT.md`。
