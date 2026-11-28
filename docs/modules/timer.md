# 计时器

> 番茄钟、倒计时与秒表共用独立窗口。倒计时类功能的到期判断位于宿主后台线程，
> 即使计时器窗口隐藏或宿主重启后恢复，也能按时发送 Windows 通知。

## 入口与窗口

- 系统插件功能：`plugin:system:timer`（`module` / `host`）。
- 默认全局热键：`Ctrl+Alt+T`；也可从工具箱卡片或设置页改键。
- 窗口 label：`timer`；860×620，最小 640×480，无边框、关闭即释放 WebView。
- 前端路由：`index.html#/timer`；实现：`src/TimerView.vue`。

## 三种模式

### 番茄钟

- 默认 25 分钟专注、5 分钟短休息、15 分钟长休息；每 4 轮专注进入长休息。
- 可调整三种时长与长休间隔；支持自动接续下一阶段。
- 时间结束后更新轮次，并发送「专注结束 / 休息结束」通知；手动跳过不会增加完成轮次。

### 倒计时

- 支持时 / 分 / 秒输入、1 / 5 / 10 / 25 / 45 分钟预设，最长 24 小时。
- 暂停后保留剩余时间，继续时从剩余时间重新登记宿主计划。
- 完成后显示结束时刻，清除宿主计划。

### 秒表

- 开始 / 暂停 / 重置与分段计次；计次只在秒表运行时可用。
- 秒表完全在窗口前端计时，不需要系统提醒或磁盘状态。

## 提醒实现

- `timer_schedule` 将 `kind / duration / totalDuration / dueAt / title / body / notify`
  原子写入 `timer-schedule.json`，并用 `Condvar` 唤醒后台线程。
- 后台线程取最近到期时间，最多睡 5 秒后复核；到点后调用
  `tauri-plugin-notification` 发送 Windows 通知，再广播 `timer://finished`。
- 关闭计时器窗口会释放 WebView，后台线程继续运行；宿主重启时读取未到期计划继续等待，
  已过期计划立即补发通知。
- 通知开关只影响当前及后续计划；运行中切换会重新登记计划，不丢失剩余时间。

## 代码位置

- 宿主：`src-tauri/src/timer.rs`、`src-tauri/src/bus.rs`
- 前端：`src/TimerView.vue`、`src/lib/timer.ts`
- 类型 / API：`src/types/timer.ts`、`src/api/index.ts`
- 功能声明：`src-tauri/system-plugin/plugin.json`、`src-tauri/src/toolbox/run.rs`
