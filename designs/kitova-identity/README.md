# Kitova 品牌图形

## 最终方案

采用 [02-modular-k.svg](02-modular-k.svg)：四段模块围绕中心节点组成字母 K。

- 字母 K：保留 Kitova 的最短识别路径。
- 四段模块：对应可安装、可组合的工具与插件。
- 中心青色节点：对应快捷键唤起、工具入坞和执行入口。
- 深钢底板：用于应用图标，强调桌面宿主；透明字标用于标题栏、文档和媒体。

## 资产

- `src/assets/brand/kitova-mark.svg`：透明品牌字标。
- `src/assets/brand/kitova-app.svg`：应用图标母版。
- `src-tauri/icons/icon.ico`：Windows 图标。
- `src-tauri/icons/icon.icns`：macOS 图标。
- `src-tauri/icons/icon.png`、`32x32.png`、`128x128.png`：通用图标。
- `src/assets/plugin-icons/*.svg`：插件与功能的深浅两套 SVG 图标（由 `scripts/generate_plugin_icons.py` 生成）。

重新生成：

```powershell
pnpm run generate:icons
```

## 六个探索方向

| 方案 | 概念 | 结论 |
| --- | --- | --- |
| [01-docked-k.svg](01-docked-k.svg) | 工具停靠式 K | 最易识别，结构稍常规 |
| [02-modular-k.svg](02-modular-k.svg) | 模块化 K | 已采用，兼顾插件生态与小尺寸 |
| [03-chevron-k.svg](03-chevron-k.svg) | 前进式 K | 速度感强，但偏运动品牌 |
| [04-grid-k.svg](04-grid-k.svg) | 网格 K | 工具槽位明确，缩小后偏碎 |
| [05-loop-k.svg](05-loop-k.svg) | 轨道 K | 连接感强，识别成本较高 |
| [06-cutout-k.svg](06-cutout-k.svg) | 负空间 K | 适合应用图标，不适合作为通用字标 |

打开 [index.html](index.html) 查看六套方向、最终图标和 112/48/32/20px 尺寸测试。
