# API 工作台

独立插件：`plugin-sdk/market/packages/api-workbench-src/`

## 定位

本地 HTTP 调试工作台。WebView 不直接获得任意网络权限，所有请求由插件自己的 Rust sidecar 发出。请求、响应体与环境变量不写入系统日志。

## 窗口

- Host Chrome 外壳
- 默认 1220 × 780
- 最小 940 × 640
- 左侧请求库 + 右侧请求 / 响应工作区

## 请求能力

- GET / POST / PUT / PATCH / DELETE / HEAD / OPTIONS
- Query 参数、请求头
- 请求体：JSON、纯文本、application/x-www-form-urlencoded、无
- 1–120 秒超时
- 可选跟随重定向，最多 10 跳
- 环境变量 `{{variable}}` 可用于 URL、参数、请求头和请求体
- cURL 导入与导出

## 响应能力

- 状态码、耗时、响应体大小
- JSON 格式化、原始文本、响应头三种视图
- 二进制响应以 Base64 返回
- 8 MB 默认响应上限，超过时明确标记截断
- 一键复制当前响应视图

## 请求库

- 保存当前请求与另存为
- 最近 50 次发送历史，记录状态和耗时
- 环境变量管理，可创建多个环境
- 请求与历史保存在插件级 `storage` 中

## 权限与安全

- `native`：sidecar 发送 HTTP(S) 请求
- `storage`：保存请求、历史与环境变量
- `clipboard:write`：复制 cURL 或响应
- 只允许 `http://` / `https://`
- 请求超时与响应体积均有限制
- 请求、历史和环境变量使用 Kitova 插件存储落盘；Windows 下由宿主使用当前用户 DPAPI 加密

## 构建

```powershell
python scripts/build_api_workbench_plugin.py
```

构建脚本会编译 release sidecar、构建 Vue 页面、生成 ZIP，并更新市场索引与 SHA-256。
