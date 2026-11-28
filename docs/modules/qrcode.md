# 二维码模块

> 独立市场插件 `qrcode` + Rust native sidecar；生成、识别、历史、样式与 PNG/SVG 导出都在本地完成。
>
> 插件源码：[`plugin-sdk/market/packages/qrcode-src/`](../../plugin-sdk/market/packages/qrcode-src/)
> 当前默认市场上架 JSON 工具、图片工具箱、文件工具箱、API 工作台与 Flutter 调试工作台；二维码包可通过构建脚本按需生成。
> 共享算法：`plugin-sdk/market/packages/qrcode-src/native/qr-core/`
> UI 样式规范：[qrcode-ui.md](qrcode-ui.md)

## 1. 当前形态

```text
Kitova Host Shell（1080×720，宿主标题栏 / 页签 / 窗口控制 / Footer）
        │ iframe
        ▼
二维码插件内容（Vue，仅业务界面）
        │ native_call
        ▼
宿主 sidecar 管理（按需启动、窗口销毁回收、180s 对话框超时）
        │ JSON-RPC 2.0 over stdio
        ▼
qr-sidecar.exe  ──►  qrcode-src/native/qr-core（encode / decode / history）
```

插件清单：`id = qrcode`，`kind = module`，窗口 **1080×720**，最小 **900×600**，
`decorations: false`、`chrome: "host"`、`resizable: true`；关闭窗口销毁 WebView，
草稿写 localStorage。页签、状态徽标、置顶/最小化/最大化/关闭和快捷键 Footer 由宿主 Shell 提供，
插件通过 `window.KitovaChrome` 提交状态。

权限：`native`、`storage`、`clipboard:write`。宿主只保留 `native_call` 能力桥，
不再有 `qr_*` 命令或 `qrcode` capability。

## 2. 功能

- **生成**：文本 / 网址 / WiFi / 名片 vCard / 邮件 / 短信 / 电话 / 地理位置 8 类内容。
- **样式**：容错 L/M/Q/H（自动或强制）、尺寸 512/1024/2048/4096、前景/背景色、
  码点（方块/圆角/圆点）、码眼（方形/圆角）、边距、Logo。
- **导出**：PNG 与自带样式的 SVG；SVG 不依赖外部资源，可直接打印。
- **识别**：文件选择、拖拽、粘贴截图；支持单图多码、结果解析、安全提示、复制与打开链接。
- **历史**：生成/识别记录（最多 200 条，60 秒同内容去重，单条文本 8KB 截断）。
- **离线**：不发起网络请求；只有用户点「打开链接」才交给系统浏览器。

## 3. 编码与识别

- 生成引擎：`qrcode 0.14`；矩阵由 sidecar 返回，前端只负责样式渲染。
- 识别引擎：`rqrr 0.10.1`；解码前按需灰度/缩放/旋转/反色尝试。
- 输入限制：单文件 ≤20MB、≤50MP；支持 PNG/JPG/WebP/BMP/GIF；HEIC 需先转 JPG。
- 自动容错：在不升版本的前提下优先更高容错；超容量给出可操作错误，不保留旧码。

## 4. Sidecar 接口

`native_call` 方法：

| 方法                            | 作用                                    |
| ------------------------------- | --------------------------------------- |
| `encode`                        | 生成二维码矩阵与版本/容错信息           |
| `decode_path` / `decode_bytes`  | 从路径或 base64 图片识别                |
| `pick_images`                   | 原生多选图片，返回绝对路径（180s 超时） |
| `save_image`                    | 原生保存 PNG/SVG（180s 超时）           |
| `history_list/add/remove/clear` | 历史读写                                |
| `open_url` / `reveal_path`      | 打开链接 / 在资源管理器中定位           |
| `ping`                          | 健康检查                                |

普通方法 5s 超时；`pick_images` / `save_image` 为 180s。sidecar 由宿主按插件身份启动，
窗口销毁或宿主退出时回收。

## 5. 历史与落盘

- 主路径：`%APPDATA%\app.kitova.desktop\qrcode-history.json`。
- 主路径不可写时依次回退：`%TEMP%\kitova-qrcode-history.json`、
  `%TEMP%\Low\kitova-qrcode-history.json`；后者用于低完整性进程。
- 多个副本同时存在时按最近修改时间读取，确保“删除 / 清空成功”不会被旧主文件覆盖。
- 开发/测试可用 `KITOVA_QR_HISTORY_PATH` 覆盖。
- 历史文件损坏时先备份为 `.corrupt-*`，再返回空历史，不阻塞模块打开。

## 6. 构建与安装

```bash
pnpm run build:qrcode-plugin
```

脚本会编译 sidecar、构建 Vue 包、放入 `plugin.json` / `native/qr-sidecar.exe`，
生成 `plugin-sdk/market/packages/qrcode-1.0.0.zip`。需要重新上架时再同步市场索引。

开发调试可运行 `pnpm run tauri dev`，在「插件」页安装/授权后从工具箱打开。

## 7. 当前限制

- 相机扫码未实现；当前用截图或图片识别。
- 插件内容仍运行在独立的 `http://plugin.localhost` 源中，不继承宿主主窗口手动选择的
  主题、字号、密度；插件跟随系统主题。Host Shell 使用宿主设计令牌。
- 市场包更新后需要重新安装/授权；sidecar 不做代码签名。
- 历史为明文本地文件，不向其它插件开放。
