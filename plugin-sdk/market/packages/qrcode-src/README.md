# 二维码插件（Vue + Rust sidecar）

这是 Kitova 的**独立二维码插件**源码，不再属于宿主内置模块。

窗口主题跟随原生窗口/系统主题（`getCurrentWindow().theme()` + `onThemeChanged`）；
宿主主窗口里手动切换的主题、界面字号、界面密度只存在主窗口同源 localStorage，
插件窗口是 `plugin://` 独立源，无法继承（与宿主 `useFontScale` / `useDensity` 的注释一致）。

## 构建

```bash
# 仓库根目录
pnpm run build:qrcode-plugin
```

脚本会：

1. `cargo build --release --offline` 编译 `native/qr-sidecar`；
2. Vite 把 `src/` 打包到 `dist/`（使用插件自己的 `src/components/qr` / `src/lib/qr`，仅视觉样式复用 `@host/styles`）；
3. 把 `plugin.json` 与 `native/qr-sidecar.exe` 放进 `dist/`；
4. 如需重新上架，再打成 `plugin-sdk/market/packages/qrcode-1.0.0.zip` 并更新市场索引。

## 开发调试

```bash
# 先构建一次，或直接把 dist 复制到一个只含 qrcode 的目录
KITOVA_PLUGIN_DIR="<仓库>/target/qrcode-dev" pnpm run tauri dev
```

`target/qrcode-dev/qrcode/` 的内容应与 `dist/` 一致（`plugin.json` / `index.html` /
`assets/` / `native/qr-sidecar.exe`）。宿主按 `plugin.json` 的 `window` 配置打开 1080×720
Host Chrome 窗口：标题栏、页签、置顶/最小化/最大化/关闭和 Footer 由宿主提供，
插件页只渲染二维码内容，并通过 `window.KitovaChrome` 同步页签、状态和关闭请求。

## 结构

```
src/
├─ QrPluginView.vue   # 插件内容视图：API 走插件 adapter，Chrome 状态走 KitovaChrome
├─ api.ts             # native_call 适配器（encode/decode/history/save/pick/open/reveal）
├─ useHostEvents.ts   # 打开插件窗口时消费宿主事件
└─ useToast.ts
index.html
vite.config.ts        # @host 仅用于共享视觉样式；base "./"
tsconfig.json         # 插件独立 typecheck
plugin.json           # id=qrcode，window，native，features
native/qr-core/       # encode / decode / history（插件自有 crate）
native/qr-sidecar/    # Rust sidecar：JSON-RPC over stdio
```

## sidecar 方法

`ping`、`encode`、`decode_bytes`、`decode_path`、`pick_images`、`save_image`、
`history_list`、`history_add`、`history_remove`、`history_clear`、`open_url`、`reveal_path`。

- 普通方法 5 秒超时；`save_image` / `pick_images` 由宿主放宽到 180 秒。
- 历史默认写 `%APPDATA%\app.kitova.desktop\qrcode-history.json`（与旧宿主版本兼容）；
  不可写时回退到 `%TEMP%\kitova-qrcode-history.json`。
- 输入图片 ≤20MB / ≤50MP；保存 PNG ≤32MB、SVG ≤5MB，并拒绝脚本/外部引用的 SVG。
