# 脚本运行

> 用独立窗口编辑并执行 Python、Node.js、PowerShell 三类脚本。代码以当前 Windows
> 用户权限在本机运行，窗口只做编辑、运行状态和结果展示。

## 入口与窗口

- 系统插件功能：`plugin:system:script-runner`（`module` / `host`）。
- 默认全局热键：`Ctrl+Alt+R`；也可从工具箱卡片或设置页改键。
- 窗口 label：`script-runner`；1000×720，最小 760×560，无边框、关闭即释放 WebView。
- 前端路由：`index.html#/script-runner`；实现：`src/ScriptRunnerView.vue`。

## 运行时

- 打开窗口时并发探测 PATH 中的命令：
  - Python：优先 `python`，回退到 Windows 启动器 `py -3`；
  - Node.js：`node`；
  - PowerShell：优先 Windows PowerShell `powershell.exe`，回退到 PowerShell 7 `pwsh.exe`。
- 每个语言显示可用状态与版本；运行时缺失时禁用运行按钮并给出安装提示。

## 执行

- 三种语言分别把代码写入临时目录下的 `main.py` / `main.js` / `main.ps1`。
- Python 注入 `PYTHONUTF8=1` 与 `PYTHONIOENCODING=utf-8`；PowerShell 脚本写 UTF-8 BOM，
  并自动设置控制台输出为 UTF-8。
- 子进程以 `CREATE_NO_WINDOW` 启动，不弹出控制台窗口；stdin 立即关闭，不等待交互输入。
- 默认超时 30 秒，可在 15 / 30 / 60 / 120 秒之间选择；宿主最终夹取到 5 秒–5 分钟。
- 可手动停止；Windows 使用 `taskkill /T /F` 回收脚本派生的进程树。
- Windows 用户关闭窗口后脚本继续运行，重新打开可查看结果；退出 Kitova 时统一回收脚本进程。

## 输出与边界

- stdout / stderr 分栏显示；各保留最多 256 KiB，超出后标记截断但继续排空管道，避免子进程卡死。
- 结果包含退出码、耗时、超时 / 手动停止状态和不完整输出提示。
- 编辑器草稿、语言选择与超时设置只存本窗口 `localStorage`。
- 不提供环境变量、工作目录或参数编辑；脚本在独立临时目录中运行，完成后清理。
- 这是本机代码执行能力，不向 web 插件开放；只应运行可信脚本。

## 代码位置

- 宿主：`src-tauri/src/script_runner.rs`、`src-tauri/src/process/mod.rs`
- 前端：`src/ScriptRunnerView.vue`、`src/lib/scriptRunner.ts`
- 类型 / API：`src/types/scriptRunner.ts`、`src/api/index.ts`
- 功能声明：`src-tauri/system-plugin/plugin.json`、`src-tauri/src/toolbox/run.rs`
