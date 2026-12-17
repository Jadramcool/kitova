//! Win32 最小封装。
//!
//! 目前用到三类能力：
//! - 光标位置（预留：贴边 / 悬浮面板定位）
//! - 最近一个**外部**前台窗口的记录（工具箱的置顶 / 隐藏作用于它）
//! - 窗口的置顶 / 隐藏 / 唤回（工具箱 `run_feature` 的内置 action）
//!
//! 不引入 `windows` crate，直接 `extern "system"` 声明所需 API，保持依赖干净。

/// 一个外部窗口的**稳定身份**。
///
/// `HWND` 会被系统回收复用：窗口关掉之后，同一个句柄号可能分配给别的窗口。
/// 只凭句柄去「唤回」有可能把无关窗口显示出来，所以还要记住它的所有者。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowId {
    pub hwnd: isize,
    pub pid: u32,
    pub tid: u32,
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::raw::c_int;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::WindowId;

    type Hwnd = *mut c_void;
    type Hook = *mut c_void;
    type WinEventProc = unsafe extern "system" fn(Hook, u32, Hwnd, i32, i32, u32, u32);

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: c_int,
        y: c_int,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }

    extern "system" {
        fn GetCursorPos(lp_point: *mut Point) -> c_int;
        fn GetForegroundWindow() -> Hwnd;
        fn IsWindow(hwnd: Hwnd) -> c_int;
        fn IsWindowVisible(hwnd: Hwnd) -> c_int;
        fn IsIconic(hwnd: Hwnd) -> c_int;
        fn ShowWindow(hwnd: Hwnd, cmd_show: c_int) -> c_int;
        fn SetForegroundWindow(hwnd: Hwnd) -> c_int;
        fn SetWindowPos(
            hwnd: Hwnd,
            hwnd_insert_after: Hwnd,
            x: c_int,
            y: c_int,
            cx: c_int,
            cy: c_int,
            flags: u32,
        ) -> c_int;
        /// 取 32 位窗口样式。`WS_EX_TOPMOST` 不在高 32 位，故 32 位版本足够。
        fn GetWindowLongW(hwnd: Hwnd, index: c_int) -> i32;
        fn GetWindowTextW(hwnd: Hwnd, text: *mut u16, max_count: c_int) -> c_int;
        fn GetClassNameW(hwnd: Hwnd, name: *mut u16, max_count: c_int) -> c_int;
        fn GetWindowThreadProcessId(hwnd: Hwnd, process_id: *mut u32) -> u32;
        fn GetCurrentProcessId() -> u32;
        fn GetCurrentThreadId() -> u32;
        #[allow(clashing_extern_declarations)]
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> c_int;
        #[allow(clashing_extern_declarations)]
        fn TranslateMessage(msg: *const Msg) -> c_int;
        #[allow(clashing_extern_declarations)]
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostThreadMessageW(tid: u32, msg: u32, w: usize, l: isize) -> c_int;
        fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            module: *mut c_void,
            proc: Option<WinEventProc>,
            pid: u32,
            tid: u32,
            flags: u32,
        ) -> Hook;
        fn UnhookWinEvent(hook: Hook) -> c_int;
    }

    const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;
    const WM_QUIT: u32 = 0x0012;

    const SW_HIDE: c_int = 0;
    const SW_SHOW: c_int = 5;
    const SW_RESTORE: c_int = 9;

    const GWL_EXSTYLE: c_int = -20;
    const WS_EX_TOPMOST: i32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: i32 = 0x0000_0080;

    const HWND_TOPMOST: isize = -1;
    const HWND_NOTOPMOST: isize = -2;

    // SetWindowPos 标志：只改 z 序，不动几何
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;

    /// shell 自绘的窗口（桌面 / 任务栏）。置顶或隐藏它们只会把桌面搞乱，
    /// 它们不该被当成「用户的应用窗口」。
    const SHELL_CLASSES: [&str; 4] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ];

    /// 目标窗口的保鲜期：超过这个时间没有新的外部前台窗口，就当记录过期。
    ///
    /// 否则用户一小时前点过的记事本仍会被当成「当前目标」，
    /// 点「置顶」作用在一个早就忘了的窗口上。
    const FOREIGN_TTL_MS: u64 = 90_000;

    /// 置顶描边用的强调色，与应用主题的 `--kt-accent`(#1d6edc) 同色。
    /// DWM 要的是 COLORREF（0x00BBGGRR），字节顺序与 RGB 相反。
    const HIGHLIGHT_COLOR: u32 = 0x00dc_6e1d;
    /// `DWMWA_BORDER_COLOR`：Win11 21H2(22000) 起可用。老系统上调用会失败，
    /// 不是错误路径，只是没有装饰。
    const DWMWA_BORDER_COLOR: u32 = 34;
    /// 把边框颜色还给系统默认（否则窗口会一直挂着我们设的色）
    const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: Hwnd,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    /// 被描过边的窗口。DWM 属性写在目标窗口上，进程退出不会自动清，
    /// 退出时要照着这张表逐个还原。
    static HIGHLIGHTED: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    /// 最近一个**不属于本进程**的前台窗口（见 [`start_foreground_watch`]）
    static LAST_FOREIGN: Mutex<Option<(isize, u64)>> = Mutex::new(None);
    static WATCH_TID: AtomicU32 = AtomicU32::new(0);

    fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }

    /// 当前鼠标位置（物理像素，相对虚拟屏幕左上角）
    pub fn cursor_pos() -> Result<(i32, i32), String> {
        let mut p = Point::default();
        // SAFETY: 传入的是本函数栈上的有效指针
        let ok = unsafe { GetCursorPos(&mut p) };
        if ok == 0 {
            Err("GetCursorPos 调用失败".into())
        } else {
            Ok((p.x, p.y))
        }
    }

    /// 最近一个不属于本进程的前台窗口句柄（已过期或已失效时返回 None）。
    ///
    /// 为什么需要它：工具箱的「置顶窗口」按钮是在主窗口里点的，
    /// 点击瞬间前台窗口就是 Kitova 自己，直接取前台会操作错对象。
    pub fn foreign_foreground() -> Option<isize> {
        let (h, at) = (*LAST_FOREIGN.lock().unwrap_or_else(|e| e.into_inner()))?;
        if !is_window(h) || at == 0 || now_ms().saturating_sub(at) > FOREIGN_TTL_MS {
            return None;
        }
        Some(h)
    }

    fn record_foreground(hwnd: isize, own: u32) {
        if hwnd == 0 {
            return;
        }
        let mut pid: u32 = 0;
        // SAFETY: 传入本函数栈上的有效指针
        unsafe { GetWindowThreadProcessId(hwnd as Hwnd, &mut pid) };
        if pid == 0 || pid == own {
            return;
        }
        if is_shell_surface(hwnd) {
            return;
        }
        if !matches!(window_title(hwnd), Some(t) if !t.trim().is_empty()) {
            return;
        }
        // SAFETY: hwnd 来自 GetForegroundWindow / SetWinEventHook
        let ex = unsafe { GetWindowLongW(hwnd as Hwnd, GWL_EXSTYLE) };
        if ex & WS_EX_TOOLWINDOW != 0 {
            return;
        }
        *LAST_FOREIGN.lock().unwrap_or_else(|e| e.into_inner()) = Some((hwnd, now_ms()));
    }

    unsafe extern "system" fn on_foreground_event(
        _hook: Hook,
        _event: u32,
        hwnd: Hwnd,
        _id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let own = GetCurrentProcessId();
            record_foreground(hwnd as isize, own);
        }));
    }

    /// 启动前台窗口事件监听（事件驱动，空闲零唤醒）。
    pub fn start_foreground_watch() {
        let _ = std::thread::Builder::new()
            .name("kt-foreground-watch".into())
            .spawn(|| {
                if crate::shutdown::is_shutting_down() {
                    return;
                }
                // SAFETY: 本线程安装 OUTOFCONTEXT hook 并运行标准 GetMessageW 循环
                unsafe {
                    WATCH_TID.store(GetCurrentThreadId(), Ordering::Release);
                    let own = GetCurrentProcessId();
                    record_foreground(GetForegroundWindow() as isize, own);
                    let hook = SetWinEventHook(
                        EVENT_SYSTEM_FOREGROUND,
                        EVENT_SYSTEM_FOREGROUND,
                        std::ptr::null_mut(),
                        Some(on_foreground_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    );
                    if !hook.is_null() {
                        let mut msg: Msg = std::mem::zeroed();
                        while !crate::shutdown::is_shutting_down()
                            && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0
                        {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                        UnhookWinEvent(hook);
                    }
                    WATCH_TID.store(0, Ordering::Release);
                }
            });
    }

    /// 窗口类名（用来识别桌面 / 任务栏这类 shell 窗口）
    fn class_name(hwnd: isize) -> Option<String> {
        if hwnd == 0 {
            return None;
        }
        let mut buf = [0u16; 128];
        // SAFETY: buf 是本函数栈上的定长数组，容量如实传入
        let len = unsafe { GetClassNameW(hwnd as Hwnd, buf.as_mut_ptr(), buf.len() as c_int) };
        if len <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    /// 是否是桌面 / 任务栏这类 shell 窗口
    pub fn is_shell_surface(hwnd: isize) -> bool {
        matches!(class_name(hwnd), Some(name) if SHELL_CLASSES.iter().any(|c| *c == name))
    }

    /// 窗口标题（给用户反馈「对哪个窗口做了什么」；取不到时返回 None）
    pub fn window_title(hwnd: isize) -> Option<String> {
        if hwnd == 0 {
            return None;
        }
        let mut buf = [0u16; 256];
        // SAFETY: buf 是本函数栈上的定长数组，容量如实传入
        let len = unsafe { GetWindowTextW(hwnd as Hwnd, buf.as_mut_ptr(), buf.len() as c_int) };
        if len <= 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }

    /// 句柄是否指向仍然有效的窗口
    pub fn is_window(hwnd: isize) -> bool {
        hwnd != 0 && unsafe { IsWindow(hwnd as Hwnd) } != 0
    }

    /// 取窗口的稳定身份（句柄 + 所有者进程 / 线程）
    pub fn window_id(hwnd: isize) -> Option<WindowId> {
        if !is_window(hwnd) {
            return None;
        }
        let mut pid: u32 = 0;
        // SAFETY: 传入本函数栈上的有效指针；hwnd 已通过 IsWindow 校验
        let tid = unsafe { GetWindowThreadProcessId(hwnd as Hwnd, &mut pid) };
        if pid == 0 {
            return None;
        }
        Some(WindowId { hwnd, pid, tid })
    }

    /// 这条身份是否仍指向**同一个**窗口（句柄没被系统回收给别的窗口）
    pub fn is_alive(id: &WindowId) -> bool {
        matches!(window_id(id.hwnd), Some(now) if now.pid == id.pid && now.tid == id.tid)
    }

    /// 切换置顶状态；返回切换后的状态（true = 已置顶）
    pub fn toggle_topmost(hwnd: isize) -> Result<bool, String> {
        if !is_window(hwnd) {
            return Err("窗口已失效".into());
        }
        let h = hwnd as Hwnd;
        // SAFETY: h 已通过 IsWindow 校验
        let ex = unsafe { GetWindowLongW(h, GWL_EXSTYLE) };
        let was_topmost = ex & WS_EX_TOPMOST != 0;
        let insert_after = if was_topmost {
            HWND_NOTOPMOST
        } else {
            HWND_TOPMOST
        };
        // SAFETY: 同上；只改 z 序，几何保持不变
        let ok =
            unsafe { SetWindowPos(h, insert_after as Hwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        if ok == 0 {
            Err("SetWindowPos 调用失败（目标窗口可能以更高的权限运行）".into())
        } else {
            Ok(!was_topmost)
        }
    }

    /// 置顶时给窗口加一圈强调色描边（Windows 11 21H2+）。
    ///
    /// DWM 的 `DWMWA_BORDER_COLOR` 只改系统本来就画的那 1px 边框的**颜色**，
    /// 不加厚度、不动几何；跟随移动 / 缩放 / 跨显示器 DPI 全由 DWM 负责。
    /// 这是最省的一层强调：不建窗口、不渲染、不碰目标窗口的样式。
    ///
    /// 老版本 Windows 上这个属性不被识别（返回 E_INVALIDARG），此时返回 `false`，
    /// 调用方当「没有视觉装饰」处理即可，**不要因此报错**。
    fn set_border_color(hwnd: isize, on: bool) -> bool {
        if !is_window(hwnd) {
            return false;
        }
        let color = if on {
            HIGHLIGHT_COLOR
        } else {
            DWMWA_COLOR_DEFAULT
        };
        // SAFETY: hwnd 已通过 IsWindow 校验；DWM 只从这点读 4 字节
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd as Hwnd,
                DWMWA_BORDER_COLOR,
                &color as *const u32 as *const c_void,
                4,
            )
        };
        if hr != 0 {
            return false;
        }
        let mut kept = highlighted();
        kept.retain(|h| *h != hwnd);
        if on {
            kept.push(hwnd);
        }
        true
    }

    /// 置顶窗口的视觉强调 = DWM 描边（Win11）+ 自绘外发光（所有版本）。
    ///
    /// 描边只改系统那 1px 边框的颜色，在浅色窗口上几乎看不出来，所以主效果是
    /// [`crate::platform::glow`] 那圈覆盖层光晕。两者互不依赖：任一条失败都不影响置顶本身。
    pub fn set_topmost_highlight(hwnd: isize, on: bool) -> bool {
        let border = set_border_color(hwnd, on);
        let glow = crate::platform::glow::set(hwnd, on);
        border || glow
    }

    /// 进程退出前把仍在的描边还原成系统默认色。
    ///
    /// DWM 属性写在**目标窗口**上，不会随 Kitova 退出而消失：不还原的话，
    /// 用户关掉 Kitova 之后那个窗口会一直挂着一条蓝色描边。
    pub fn clear_highlights() {
        let tid = WATCH_TID.swap(0, Ordering::AcqRel);
        if tid != 0 {
            // SAFETY: WATCH_TID 由 start_foreground_watch 登记，用于退出消息循环
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
        // 覆盖层会随进程消失，这里只求尽快收掉，不留一帧悬空的光
        crate::platform::glow::clear();
        let list = std::mem::take(&mut *highlighted());
        for hwnd in list {
            if !is_window(hwnd) {
                continue;
            }
            let color = DWMWA_COLOR_DEFAULT;
            // SAFETY: hwnd 已通过 IsWindow 校验；同上只读 4 字节
            unsafe {
                DwmSetWindowAttribute(
                    hwnd as Hwnd,
                    DWMWA_BORDER_COLOR,
                    &color as *const u32 as *const c_void,
                    4,
                );
            }
        }
    }

    fn highlighted() -> std::sync::MutexGuard<'static, Vec<isize>> {
        // 中毒（持锁线程 panic）时取回内层：这里只是一张句柄清单，没有半截状态
        HIGHLIGHTED.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 隐藏窗口。
    ///
    /// 必须**看结果**而不是看返回值：`ShowWindow` 的返回值是「调用前是否可见」，
    /// 与调用是否成功无关；对提权进程的窗口，UIPI 会静默拒绝。
    /// 只报成功不看结果，就会出现「提示已隐藏，窗口还在屏幕上」。
    pub fn hide_window(hwnd: isize) -> Result<(), String> {
        if !is_window(hwnd) {
            return Err("窗口已失效".into());
        }
        let h = hwnd as Hwnd;
        // SAFETY: h 已通过 IsWindow 校验
        unsafe { ShowWindow(h, SW_HIDE) };
        // SAFETY: 同上
        if unsafe { IsWindowVisible(h) } != 0 {
            return Err(
                "隐藏被拒绝 —— 目标窗口可能以更高的权限运行（试试用管理员身份启动 Kitova）".into(),
            );
        }
        Ok(())
    }

    /// 显示（唤回）窗口：最小化过的先还原，再带到前台。
    pub fn show_window(hwnd: isize) -> Result<(), String> {
        if !is_window(hwnd) {
            return Err("窗口已失效".into());
        }
        let h = hwnd as Hwnd;
        // SAFETY: hwnd 已通过 IsWindow 校验
        let cmd = if unsafe { IsIconic(h) } != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        // SAFETY: 同上
        unsafe { ShowWindow(h, cmd) };
        // SAFETY: 同上
        if unsafe { IsWindowVisible(h) } == 0 {
            return Err(
                "唤回失败 —— 目标窗口可能以更高的权限运行（试试用管理员身份启动 Kitova）".into(),
            );
        }
        // 只 ShowWindow 的话窗口可能还压在别的窗口下面，用户会以为没唤回来
        // SAFETY: 同上
        unsafe { SetForegroundWindow(h) };
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WindowId;

    pub fn cursor_pos() -> Result<(i32, i32), String> {
        Err("当前平台暂未实现光标位置查询".into())
    }

    pub fn foreign_foreground() -> Option<isize> {
        None
    }

    pub fn start_foreground_watch() {}

    pub fn is_shell_surface(_hwnd: isize) -> bool {
        false
    }

    pub fn window_title(_hwnd: isize) -> Option<String> {
        None
    }

    pub fn is_window(_hwnd: isize) -> bool {
        false
    }

    pub fn window_id(_hwnd: isize) -> Option<WindowId> {
        None
    }

    pub fn is_alive(_id: &WindowId) -> bool {
        false
    }

    pub fn toggle_topmost(_hwnd: isize) -> Result<bool, String> {
        Err("当前平台暂未实现窗口置顶".into())
    }

    pub fn set_topmost_highlight(_hwnd: isize, _on: bool) -> bool {
        false
    }

    pub fn clear_highlights() {}

    pub fn hide_window(_hwnd: isize) -> Result<(), String> {
        Err("当前平台暂未实现窗口隐藏".into())
    }

    pub fn show_window(_hwnd: isize) -> Result<(), String> {
        Err("当前平台暂未实现窗口唤回".into())
    }
}

pub use imp::{
    clear_highlights, cursor_pos, foreign_foreground, hide_window, is_alive, is_shell_surface,
    is_window, set_topmost_highlight, show_window, start_foreground_watch, toggle_topmost,
    window_id, window_title,
};
