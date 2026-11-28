# API 工作台

独立插件：`plugin-sdk/market/packages/api-workbench-src/`

## 定位

本地 HTTP 调试工作台。请求由插件自己的 Rust sidecar 发出，WebView 不获得任意网络权限；URL、请求头、参数、请求体与响应均不写入日志。

## 窗口

- Host Chrome 外壳
- 默认 1220 × 780
- 最小 940 × 640
- 左侧请求库 + 右侧请求/响应工作区
- 2K / 4K 自动字号增强

## 功能

- GET / POST / PUT / PATCH / DELETE / HEAD / OPTIONS
- Query 参数、请求头、JSON / 文本 / 表单请求体
- 环境变量与 `{{variable}}` 插值
- 请求保存、另存为、最近 50 次发送历史
- 响应状态、耗时、大小、响应头、JSON 格式化与复制
- 超时、非法 URL、非 HTTP(S) 协议和网络错误的可操作提示
- cURL 导入与导出
- 跟随 Kitova 宿主浅色 / 深色主题
- 8 MB 响应体上限，超限明确截断
- 1–120 秒请求超时，可关闭重定向跟随

## 启动器动作

- `new-request`
- `import-curl`

## 权限与安全

- `native`：sidecar 发送 HTTP(S) 请求
- `storage`：保存请求、历史与环境变量
- `clipboard:write`：复制 cURL / 响应
- 只允许 HTTP / HTTPS；禁止 file、ftp 等 scheme
- 请求、历史和环境变量保存在 Kitova 插件存储；Windows 下由宿主使用当前用户 DPAPI 加密
- 不自动上传请求内容到任何第三方服务

## 构建

```powershell
python scripts/build_api_workbench_plugin.py
```
