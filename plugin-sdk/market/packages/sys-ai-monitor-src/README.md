# 系统与 AI 监控

独立 module 插件，包含桌面监控台和同网段手机只读视图。

## 数据来源

- CPU / GPU / 内存 / 网络 / 磁盘：随包原生 sidecar（sysinfo）本机采样。
- DeepSeek：GET https://api.deepseek.com/user/balance，Bearer API Key。
- OpenCode Go：GET https://opencode.ai/inference/go/v1/usage，Bearer Console API Key，返回 rolling / weekly / monthly 三档已用百分比。
- Antigravity：调用本机官方 CLI 的只读命令 agy usage --json；需要 Antigravity CLI v1.5.22+ 且已登录。

## 隐私与安全

- API Key 通过 Kitova storage 权限保存。Windows 上宿主用当前用户 DPAPI 加密落盘。
- Key 只在插件 WebView 与随包 sidecar 内存之间传递，不写入日志，也不进入手机接口。
- 手机访问默认关闭。开启后每次生成新的随机令牌；根页面校验后下发短期 HttpOnly Cookie，供 CSS/JS 静态资源复用，API 继续校验令牌。
- 手机端自动使用横屏固定单屏：左侧 2×2 资源卡，右侧 3 条 AI 服务卡；竖屏视口会把整页自动旋转为横屏版式，无需用户切换系统方向。
- 手机端默认使用沉浸式布局，只保留核心指标、状态点和额度图形。
- 手机端顶部提供“一键全屏”，隐藏浏览器地址栏并尝试锁定横屏。
- 手机端默认启用 OLED 保护：纯黑背景、像素周期位移、无操作自动分档调暗，触摸后恢复亮度。
- 手机端只能读取资源摘要、余额/配额摘要和连接统计。
- 关闭插件窗口或宿主退出时，原生 sidecar 与局域网监听一并停止。

## 构建

    pnpm run check:sys-ai-plugin
    pnpm run build:sys-ai-plugin

市场包输出到 plugin-sdk/market/packages/sys-ai-monitor-1.4.0.zip，并同步本地 index.json 的 SHA-256。
