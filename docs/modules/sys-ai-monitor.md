# 系统与 AI 监控插件

源码：plugin-sdk/market/packages/sys-ai-monitor-src/

## 形态

- 插件 ID：sys-ai-monitor
- 类型：module
- 外壳：chrome host
- 默认窗口：1280 × 820
- 最小窗口：920 × 640
- 权限：storage、native、clipboard:write

## 页面

1. 实时监控：CPU、GPU、内存、网络、磁盘和三个 AI 服务摘要。
2. AI 服务：DeepSeek、OpenCode Go、Antigravity 连接配置与测试。
3. 手机访问：按需启动局域网 HTTP 服务，显示二维码和带令牌 URL；手机端自动使用横屏固定单屏展示全部内容；竖屏视口通过 CSS 自动旋转为横屏版式，无需用户切换系统方向。页面默认使用沉浸式布局，只保留核心指标、状态点和额度图形。页面顶部提供“一键全屏”，进入后隐藏浏览器地址栏并尝试锁定横屏。页面默认启用 OLED 保护：纯黑背景、每 45 秒微移像素、无操作 1/4 分钟分档调暗。

## 原生 sidecar

JSON-RPC 方法：

| 方法               | 作用                             |
| ------------------ | -------------------------------- |
| configure          | 更新服务配置，仅驻留内存         |
| monitor_snapshot   | 读取本机资源快照                 |
| ai_snapshot        | 返回缓存或刷新 AI 服务状态       |
| antigravity_detect | 查找 agy 并读取版本              |
| lan_start          | 启动手机 HTTP 服务并生成访问令牌 |
| lan_status         | 返回运行状态、二维码和请求统计   |
| lan_stop           | 停止监听并让旧令牌失效           |

硬件采样器使用独立线程持有 Windows GPU/PDH 句柄，避免跨线程移动系统采样对象。手机 HTTP 线程只向该采样器发请求。

## AI 数据边界

- DeepSeek 只读取官方余额接口；没有公开的“本月已消费”接口，因此不伪造消费数据。月度预算用于计算“余额 / 月预算”覆盖比例。
- OpenCode Go 直接使用官方 usage 接口的三档限额。
- Antigravity 通过官方 agy usage --json 解析模型组、剩余百分比和重置时间；JSON 结构变化时尝试解析文本输出，仍失败则显示明确错误。

## 局域网安全

- 默认不监听端口。
- 监听 0.0.0.0，仅用于同一局域网设备访问。
- 每次启动生成 18 字节随机令牌；根 HTML 校验后下发短期 HttpOnly Cookie，供 CSS/JS 静态资源复用，/api/snapshot 继续校验令牌。
- 手机 API 不包含 API Key、插件配置、访问令牌或原始 CLI 输出。
- HTTP 响应带 Cache-Control: no-store、nosniff、no-referrer 和 CSP。
- 插件 sidecar 生命周期与插件窗口一致，关闭窗口即停止共享。
