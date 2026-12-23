# 系统与 AI 监控

独立 module 插件，包含桌面监控台和同网段手机只读视图。

## 数据来源

- CPU / GPU / 内存 / 网络 / 磁盘 / 后台软件占用：随包原生 sidecar（sysinfo）本机采样，进程按软件名聚合。
- 天气：sidecar 后台按城市或 IP 自动定位缓存获取（Open-Meteo），不经前端直连外网。
- 正在播放音乐：Windows SMTC 会话实时读取歌名、歌手、来源应用与进度。
- DeepSeek：GET https://api.deepseek.com/user/balance，Bearer API Key。
- OpenCode Go：GET https://opencode.ai/inference/go/v1/usage，Bearer Console API Key，返回 rolling / weekly / monthly 三档已用百分比。
- Antigravity：调用本机官方 CLI 的只读命令 agy usage --json；需要 Antigravity CLI v1.5.22+ 且已登录。

## 隐私与安全

- API Key 通过 Kitova storage 权限保存。Windows 上宿主用当前用户 DPAPI 加密落盘。
- Key 只在插件 WebView 与随包 sidecar 内存之间传递，不写入日志，也不进入手机接口。
- 手机访问默认关闭。开启后生成随机令牌（可选加密记住令牌以便重启免扫码，支持随时一键重置）；根页面校验后下发短期 HttpOnly Cookie，供 CSS/JS 静态资源复用，API 继续校验令牌。
- 支持后台保活与随 Kitova 启动：开启手机访问后关闭桌面窗口，原生 sidecar 可在后台持续提供手机访问；在「后台运行与自启」开启后，Kitova 启动时直接无窗口拉起 sidecar。
- 手机端采用固定单屏全屏横屏布局：左上大时钟+天气+正在播放音乐，左下 4 列硬件状态槽，右上 AI 额度，右下后台进程 CPU/内存占用（支持双列/单卡切换）；竖屏视口自动 90° 旋转兜底。
- 手机端默认去常驻顶栏，轻点屏幕呼出浮层控制条（全屏、布局、防烧屏强度），并启用 Wake Lock 防息屏。
- 手机端默认启用 OLED 防烧屏保护：纯黑 `#000000` 背景、30 秒 16 点像素位移、无操作分档自动调暗（标准 / 强效），触摸后立即恢复亮度。
- 手机端只能读取资源摘要、进程榜、天气、正在播放媒体和额度摘要。
- 在插件页停止访问、资源监控页快捷关闭或退出 Kitova 宿主时，原生 sidecar 与局域网监听一并停止。

## 构建

    pnpm run check:sys-ai-plugin
    pnpm run build:sys-ai-plugin

市场包输出到 plugin-sdk/market/packages/sys-ai-monitor-1.6.0.zip，并同步本地 index.json 的 SHA-256。
