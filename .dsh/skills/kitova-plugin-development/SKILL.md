---
name: kitova-plugin-development
description: 为 Kitova 新建或升级 Web 插件、声明 Feature 或权限、接入快捷面板与原生 sidecar、调试开发目录及制作本地市场包。用于插件端到端开发；纯宿主界面设计不适用。
---

# Kitova 插件开发

先定位交付物：一个可扫描的开发目录、一个可安装的市场包，还是一项需要宿主新增的协议？**已有桥能满足就只改插件**。不要为了让某个插件工作而给 `plugin-*` 放开管理命令，也不要把插件业务写进宿主。

## 选择接入方式

| 用户想做什么                           | 决策                                                                                                                                                                                                                                                                                                                              |
| -------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 发现、启动一个工具                     | 用清单 `features`。`module` 打开界面；`action` 在插件窗口接收动作，并非后台服务。`widget` 没有展示容器。                                                                                                                                                                                                                          |
| 让插件处理面板里粘贴的内容             | 声明 `quick-input:read` 与 `features[].quickInput`，由目标 Feature 一次性取走输入。                                                                                                                                                                                                                                               |
| 让快捷面板在插件窗口关闭时也能实时查询 | 在清单声明 `launcherProvider: { entry: "provider.html" }` 和 `launcher:provide`，provider 页调用 `window.KitovaLauncher.registerProvider({ name, search })`；读[实时结果指南](../../../docs/PLUGIN_LAUNCHER_RESULTS.md)。宿主自动运行不可见 WebView，把非空 query 和 `AbortSignal` 交给插件。不要索取剪贴板权限或监听全局搜索词。 |
| 访问插件自己的原生实现                 | 走 `native_call` 和随包 sidecar，限定方法和参数；不要提供任意命令执行入口。                                                                                                                                                                                                                                                       |

涉及插件页面、窗口外壳、DPI 或键盘操作时，另读 [kitova-module-ui](../kitova-module-ui/SKILL.md)；不要把窗口设计规范应用到宿主主界面。

## 开发与交付

1. **找到源，而不是改包。** 示例在 `plugin-sdk/examples/`，市场插件在 `plugin-sdk/market/packages/<id>-src/`。核对[清单 Schema](../../../plugin-sdk/schema/plugin.schema.json)、[注入的全局类型](../../../plugin-sdk/types/kitova-globals.d.ts)和[手册](../../../docs/PLUGIN_DEVELOPMENT.md)。清单的 Plugin API 版本与插件发布版本是两件事。
2. **列出每个入口要用的能力。** 插件 `permissions` 覆盖各 Feature；从工具库启动还要满足该 Feature 的权限范围。分别测试完整插件和 Feature 启动，特别是新增权限后未重新授权的情况。普通插件不声明 `system` 或 `host` 功能。
3. **先跑通开发目录。** `KITOVA_PLUGIN_DIR` 指向包含插件子目录的根。子目录里必须有可加载的 `plugin.json`、入口与资产；对构建型插件先走它自己的构建步骤。开发根优先于已安装目录，验证 ZIP 前排除同 ID 开发副本。浏览器预览只能验证 UI，不能证明 Tauri 注入、权限或 sidecar 可用。
4. **让失败可见。** 区分旧宿主无桥、权限不足、查询取消、结果已失效、sidecar 不可用。后台 `launcherProvider` 页面不得假设窗口可见或有焦点；它必须能在无界面环境初始化、响应 query 并检查 `AbortSignal`。旧查询不得覆盖新 query；停用、撤权或卸载后不能留下可激活结果。`registerProvider()` 返回的异步注销函数要在页面卸载时调用。测试正常路径、完全不打开插件窗口、快速连续查询、超时、provider 抛错、关闭以及撤权。
5. **交付市场包时**升级 `plugin.json.version`（新权限至少 minor），调用本插件的构建脚本。ZIP 根直接含 `plugin.json`、相对入口、资产和实际声明的 sidecar；核对索引 ID、版本、下载文件名及 ZIP 字节的 SHA-256。不要用同版本覆盖已发布 ZIP。开发源码不等于市场已上架。
6. **验证与报告。** 从 `package.json` 找到对应插件的 `check:*`；运行 `pnpm run check:versions` 和提交门禁 `pnpm run check`。说明测试的是源码、实际 ZIP、还是真机窗口；未跑的不要写成通过。发布前做一次全新安装、授权、从 Feature 启动、升级加权限后重新授权的实测。

## 当需求确实需要扩展宿主

先约定调用方向、调用者、参数、返回值、失败和撤销语义，再改代码。权限须有真实的 `PluginContext::require` 校验点；新增 IPC 同步 `commands.txt`、`generate_handler!`、窗口 capability 与 ACL 测试。数据契约同步宿主类型、SDK、Schema、权限文案和开发文档；用普通插件验证，不靠系统插件免授权路径。插件无需知道的内部读取、激活、管理命令不应进入插件白名单。
