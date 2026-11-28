# TextKit 文本工具

独立插件：`plugin-sdk/market/packages/text-kit-src/`

## 定位

TextKit 处理开发者日常的高频短文本任务。插件不保存输入或转换历史，不联网；剪贴板是唯一外部数据入口和出口。

## 窗口

- Host Chrome 外壳，插件内容不重复绘制标题栏与 Footer
- 默认 1040×720
- 最小 800×560
- 左侧转换导航 + 右侧输入/输出双栏

## 第一版功能

| 分组 | 功能                                             |
| ---- | ------------------------------------------------ |
| 编码 | Base64 编解码、URL 编解码、HTML 转义、SHA-256    |
| 解析 | JWT、URL 参数、Unix 时间戳与日期                 |
| 生成 | UUID v4                                          |
| 命名 | 输入一次生成五种格式，每种格式独立展示并单独复制 |

## 启动器动作

`base64-decode`、`url-decode`、`jwt-decode`、`timestamp-to-date`、`generate-uuid`、`sha256` 作为独立 action 暴露。动作只负责打开对应的转换功能，不读取剪贴板；UUID 会直接生成并写入剪贴板。

## 隐私与权限

- `clipboard:write`：复制转换结果
- 插件不申请 `clipboard:read`，不会读取用户剪贴板
- 输入、输出和转换历史不落盘

## 构建

```powershell
python scripts/build_text_kit_plugin.py
```

脚本会构建 Vue 页面、复制并清洗清单并生成市场 ZIP。当前默认市场上架
JSON 工具、图片工具箱、文件工具箱、API 工作台与 Flutter 调试工作台；需要重新上架时再同步市场索引。
