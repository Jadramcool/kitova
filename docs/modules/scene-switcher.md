# 场景切换插件

源码：`plugin-sdk/market/packages/scene-switcher-src/`

## 形态

- 插件 ID：`scene-switcher`
- 类型：`module`（管理界面）+ `action`（无头执行）
- 外壳：`chrome: host`
- 默认窗口：1180 × 800，最小 960 × 640
- 权限：`storage`、`native`、`notification`、`dynamic-features:register`
- 后台入口：`dynamicFeatures.entry = background.html`
- 无头动作：`run-scene`（`headless: true`，`entry = action.html`）

## 功能

1. **场景管理**：新建 / 编辑 / 删除场景；每个场景包含按顺序启动的应用与需要关闭的进程。
2. **从运行中进程添加**：调用 sidecar 列出当前进程，过滤后一键加入启动 / 关闭列表；系统关键进程与宿主进程不可选择。
3. **一键切换**：先关闭目标进程（先发送 `WM_CLOSE` 等待宽限，用户显式勾选“超时强制结束”才终止），再按顺序启动应用；已在运行的程序跳过；启动支持延迟、参数和工作目录。
4. **撤回恢复**：记录本次关闭进程的路径与参数，可一键重新启动。
5. **动态入口**：后台页与主界面都会把场景注册为动态条目，直接出现在工具箱、命令面板与快捷面板；执行走无头动作。

## 原生 sidecar

`native/scene-sidecar` 的 JSON-RPC 方法：

| 方法                      | 作用                                        |
| ------------------------- | ------------------------------------------- |
| `scene_list_processes`    | 列出进程（PID / 名称 / 路径 / 是否受保护）  |
| `scene_execute_plan`      | 执行关闭 + 启动计划并返回逐项结果与可恢复项 |
| `scene_restore_processes` | 重新启动上次关闭的进程                      |

## 安全边界

- 硬编码保护列表：`system`、`smss.exe`、`csrss.exe`、`lsass.exe`、`winlogon.exe`、`dwm.exe`、`svchost.exe`、`explorer.exe`、`kitova.exe`、sidecar 自身与父进程。
- 关闭按规范化可执行文件路径匹配；不提供任意命令执行接口。
- 启动目标通过短命启动助手创建，目标进程的父进程是已退出的助手，宿主回收 sidecar 时 `taskkill /T` 不会误杀用户软件。
- 场景配置保存在插件私有存储（宿主 DPAPI 加密）。
