# 网络工具箱

网络工具箱是独立市场插件，负责本机网络策略的集中控制和诊断。

## 入口与形态

- 插件 ID：`network-toolbox`
- 形态：`module`
- 源码：`plugin-sdk/market/packages/network-toolbox-src/`
- 外壳：Host Chrome；默认 `1160 × 760`，最小 `900 × 620`
- 权限：`storage`、`native`

## 页面结构

| 页面       | 作用                                                               |
| ---------- | ------------------------------------------------------------------ |
| 控制台     | 当前主连接、实时上下行、断网开关、全机上行限速、全部恢复与最近操作 |
| 适配器     | 活动接口列表、IPv4 / IPv6、网关、DNS、链路速率与累计流量           |
| 诊断与 DNS | 网关 / 互联网 / DNS 体检，按适配器应用公共 DNS 或恢复自动获取      |
| 测速       | 下载 / 上传双模式；下载支持清华镜像、Cloudflare 与自定义直链       |

## 原生能力

`native/network-sidecar` 通过 JSON-RPC over stdio 暴露以下方法：

- `network_snapshot`：用 IP Helper 原生 API 读取活动适配器和流量计数。
- `refresh_control_state`：读取本插件创建的防火墙规则与 QoS 策略状态。
- `test_connectivity`：短时网关、TCP 与 DNS 探测。
- `speed_test_start` / `speed_test_poll` / `speed_test_cancel`：后台执行有界下载或上传测速，前端轮询实时进度。
- `set_internet_block`：启用 / 关闭防火墙阻断规则。
- `set_throttle`：启用 / 关闭 QoS 上行限速。
- `reset_network_controls`：移除全部插件策略。
- `set_dns`：设置或恢复指定适配器的 DNS。

所有修改系统网络状态的调用都由 sidecar 启动一次带 UAC 的自身副本执行；宿主本身不要求管理员运行。操作参数只接受布尔值、受限数值和已解析的 DNS 地址，避免把前端字符串拼进系统命令。

## 明确限制

- Windows QoS 的 throttle action 约束发送方向，因此界面统一标注为“全机上行限速”；下载方向不能由 NetQos 原生策略直接限速。
- 断网使用 Windows 防火墙 Block 规则，不关闭网卡；若第三方安全软件接管防火墙，结果可能不同。
- QoS 策略使用 `ActiveStore`，重启后失效；防火墙规则会保留，启动时会重新检测真实状态。
- 网络体检需要联网目标可达；在断网状态下检测失败属于预期结果。
- 测速时长支持 10 / 20 / 30 秒，默认 30 秒。下载流量上限分别为 1 GiB / 2 GiB / 4 GiB；上传流量上限分别为 256 MiB / 512 MiB / 1 GiB。
- 下载支持 1 / 4 / 8 线程与分段 `Range` 请求；多线程用于判断高带宽线路的总吞吐上限。上传固定单连接。
- 测速期间每 100 ms 采样。最近 5 秒速度用于实时反馈，最终结果取最后 10–15 秒平均；圆环和时间进度只表示测试时长。
- 上传测速使用 Cloudflare `__up` 测试节点；发送内容由内存生成，不读取本地文件，但会计入用户的真实上传流量。
