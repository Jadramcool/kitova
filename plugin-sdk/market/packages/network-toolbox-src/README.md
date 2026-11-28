# 网络工具箱

Kitova 独立 `module` 插件，用于快速控制 Windows 网络状态。

## 功能

- **一键断网**：通过 Windows 防火墙创建入站 / 出站阻断规则，再点一次即可恢复。
- **全机上行限速**：通过 `New-NetQosPolicy -Default -ThrottleRateActionBitsPerSecond` 设置全机 QoS 上行上限。
- **全部恢复**：一次移除本插件创建的防火墙规则与 QoS 策略。
- **网络概览**：原生 IP Helper 采样活动适配器、IP、网关、DNS、链路速率与实时流量。
- **网络测速**：支持下载和上传双模式、10 / 20 / 30 秒时长（默认 30 秒），下载可选 1 / 4 / 8 线程。界面同时显示最近 5 秒速度、全程平均、最后 10–15 秒稳定速度和 MB/s。
- **网络体检**：检查默认网关、互联网 TCP 可达性与 DNS 解析。
- **DNS 助手**：按适配器切换自动 DNS 或公共 DNS 预设。

## 系统边界

- 防火墙、QoS 与 DNS 修改需要管理员权限，首次执行会弹出 Windows UAC。
- Windows QoS 的原生限速动作作用于本机发送流量；下载流量不会被直接整形，只能通过 TCP 行为间接受到影响。
- 断网依赖 Windows 防火墙服务。若系统防火墙被第三方安全软件接管，规则可能不会按预期生效。
- QoS 策略存放在 `ActiveStore`，重启后不会保留；防火墙规则会保留，插件启动后可通过系统状态检测识别。

## 开发与打包

```powershell
pnpm run check:network-plugin
pnpm run build:network-toolbox-plugin
```

构建脚本会编译 `native/network-sidecar`，打包 `dist` 与 sidecar，并更新本地市场索引与 SHA-256。