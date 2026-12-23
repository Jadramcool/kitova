# 本地搜索

Everything SDK 驱动的 Kitova 本地文件搜索工作台，采用 uTools 式单窗口布局：顶部命令栏、左侧分类轨、中央紧凑结果列表、可选预览和底部状态栏。

## 运行要求

- Windows x64。
- 安装完整版 Everything，并启用 IPC。
- Everything 客户端在后台运行。
- Lite 版不支持 SDK/IPC。

插件不创建第二份索引，不修改 Everything 服务、索引目录或排除规则。

## 功能

- 文件名与可选完整路径搜索。
- 文件类型分类：文件夹、Excel、Word、PPT、PDF、图片、视频、音频、压缩文件。
- 结果按修改时间、名称、大小或相关度排序。
- 文本文件与常见图片内嵌预览。
- 打开、资源管理器定位、复制路径。
- 快捷面板通过 `launcherProvider: { "native": true }` 由 `local-search-sidecar.exe` 直接提供实时文件检索，后台常驻仅保留轻量 sidecar 进程（零 WebView 内存占用）；点击文件直接打开，点击“在本地搜索中查看全部结果”按需拉起完整 WebView 窗口。
- Everything 连接诊断和后台客户端启动。

## 开发

```powershell
pnpm exec vue-tsc -p plugin-sdk/market/packages/local-search-src/tsconfig.json --noEmit
cargo test --offline --manifest-path plugin-sdk/market/packages/local-search-src/native/local-search-sidecar/Cargo.toml
pnpm run build:local-search-plugin
```

构建产物会写入 `plugin-sdk/market/packages/local-search-<version>.zip`，并同步更新市场索引。

## 第三方组件

- Everything SDK `Everything64.dll`
- Everything SDK 头文件与 MIT 许可证位于 `native/`