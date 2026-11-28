# TextKit 文本工具

Kitova 的独立文本处理插件，所有转换都在本地 WebView 内完成。
当前版本：`1.0.0`。

## 功能

- Base64 编码 / 解码
- URL 编码 / 解码
- HTML 转义 / 反转义
- SHA-256
- JWT Header / Payload 解析
- URL 与查询参数解析
- Unix 时间戳与日期互转
- UUID v4
- 命名转换：输入一次，同时生成 camelCase / PascalCase / snake_case / kebab-case /
  CONSTANT_CASE；每种格式独立成框并单独复制

## 启动器动作

插件声明了以下 `action`，可在全局启动器中直接搜索：

- Base64 解码
- URL 解码
- JWT 解析
- 时间戳转日期
- 生成 UUID
- SHA-256

动作只负责打开对应的转换功能，不会读取剪贴板。普通转换由用户手动输入或粘贴；
UUID 会直接生成并写入剪贴板。

## 隐私

- 不保存输入、输出或历史
- 不联网
- 只申请 `clipboard:write`，不申请读取剪贴板

## 构建

```powershell
python scripts/build_text_kit_plugin.py
```

产物输出到 `src` 同级的 `dist/`，并生成 `plugin-sdk/market/packages/text-kit-<version>.zip`。
