//! 置顶窗口的**外发光覆盖层**。
//!
//! 目标窗口的内部我们改不了，所以「光晕」只能是另开一个窗口画在它**外面**：
//! 一个 32 位 alpha 的分层窗口（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`），
//! 用 `CreateDIBSection` 画好预乘 alpha 的圆角发光，再 `UpdateLayeredWindow` 贴上去。
//!
//! 两种形态，按目标窗口是否铺满屏幕自动选：
//! - **外层**：普通窗口画在自己**外面**——覆盖窗插在目标**正下方**
//!   （`SetWindowPos(glow, target, …)`），只露出窗外那一圈。
//! - **内层**：最大化 / 满屏窗口外面根本没有屏幕，改成沿窗边向内衰减的一圈光带，
//!   覆盖窗压到目标之上。否则置顶一个最大化的浏览器，光晕全在屏幕外，什么都看不见。
//! - **跟随**：`SetWinEventHook` 监听 OBJECT 的 SHOW/HIDE/DESTROY/LOCATIONCHANGE 与
//!   系统的最小化事件，目标一动就重贴；被隐藏或最小化时整层收起，关掉则销毁。
//! - **线程**：Win32 窗口和消息泵必须同线程，所以这里起一个专用线程（`kt-glow`）跑消息循环，
//!   外部只通过 channel + `PostThreadMessage` 投递指令，不碰任何窗口句柄。
//!
//! 不引入 `windows` crate，和 `win32.rs` 一样直接 `extern "system"` 声明所需 API。

#[cfg(windows)]
mod imp {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::os::raw::c_int;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hgdi = *mut c_void;
    type Hinstance = *mut c_void;
    type Hook = *mut c_void;
    type WinEventProc = unsafe extern "system" fn(Hook, u32, Hwnd, i32, i32, u32, u32);

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: c_int,
        y: c_int,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Size {
        cx: c_int,
        cy: c_int,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: c_int,
        top: c_int,
        right: c_int,
        bottom: c_int,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        private: u32,
    }

    #[repr(C)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bit_count: u16,
        compression: u32,
        size_image: u32,
        x_pels_per_meter: i32,
        y_pels_per_meter: i32,
        colors_used: u32,
        colors_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        header: BitmapInfoHeader,
        colors: [u32; 1],
    }

    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cls_extra: c_int,
        wnd_extra: c_int,
        instance: Hinstance,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_small: *mut c_void,
    }

    type Hmonitor = *mut c_void;

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const PM_NOREMOVE: u32 = 0;

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: c_int,
            y: c_int,
            w: c_int,
            h: c_int,
            parent: Hwnd,
            menu: *mut c_void,
            instance: Hinstance,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: c_int) -> i32;
        fn SetWindowPos(
            hwnd: Hwnd,
            insert_after: Hwnd,
            x: c_int,
            y: c_int,
            cx: c_int,
            cy: c_int,
            flags: u32,
        ) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove_msg: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostThreadMessageW(tid: u32, msg: u32, w: usize, l: isize) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            module: Hinstance,
            proc: Option<WinEventProc>,
            pid: u32,
            tid: u32,
            flags: u32,
        ) -> Hook;
        fn UnhookWinEvent(hook: Hook) -> i32;
        fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn IsWindow(hwnd: Hwnd) -> i32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn IsZoomed(hwnd: Hwnd) -> i32;
        fn GetSystemMetrics(index: c_int) -> c_int;
        fn MonitorFromWindow(hwnd: Hwnd, flags: u32) -> Hmonitor;
        fn GetMonitorInfoW(monitor: Hmonitor, info: *mut MonitorInfo) -> i32;
        fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, len: c_int) -> c_int;
        fn GetWindowLongW(hwnd: Hwnd, index: c_int) -> i32;
        fn GetDpiForWindow(hwnd: Hwnd) -> u32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, dc: Hdc) -> i32;
        fn UpdateLayeredWindow(
            hwnd: Hwnd,
            dst: Hdc,
            dst_pos: *const Point,
            size: *const Size,
            src: Hdc,
            src_pos: *const Point,
            color_key: u32,
            blend: *const BlendFunction,
            flags: u32,
        ) -> i32;
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Hdc) -> Hdc;
        fn CreateDIBSection(
            dc: Hdc,
            info: *const BitmapInfo,
            usage: u32,
            bits: *mut *mut c_void,
            section: *mut c_void,
            offset: u32,
        ) -> Hgdi;
        fn SelectObject(dc: Hdc, obj: Hgdi) -> Hgdi;
        fn DeleteObject(obj: Hgdi) -> i32;
        fn DeleteDC(dc: Hdc) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmGetWindowAttribute(hwnd: Hwnd, attr: u32, value: *mut c_void, size: u32) -> i32;
    }

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    const SW_HIDE: c_int = 0;
    const SW_SHOWNOACTIVATE: c_int = 4;

    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    const ULW_ALPHA: u32 = 0x0002;
    const DIB_RGB_COLORS: u32 = 0;

    const OBJID_WINDOW: i32 = 0;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;

    /// 仅订阅光晕跟踪真正需要的 6 个窗口事件，避免被全局光标/提示/滚动事件唤醒：
    /// - `EVENT_OBJECT_DESTROY`..=`EVENT_OBJECT_HIDE` (`0x8001..=0x8003`)
    /// - `EVENT_OBJECT_LOCATIONCHANGE` (`0x800B`)
    /// - `EVENT_SYSTEM_MINIMIZESTART`..=`EVENT_SYSTEM_MINIMIZEEND` (`0x0016..=0x0017`)
    const TRACKED_EVENTS: [(u32, u32); 3] = [(0x8001, 0x8003), (0x800B, 0x800B), (0x0016, 0x0017)];

    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    /// 我们自己的唤醒消息（`WM_APP + 1`）
    const WM_WAKE: u32 = 0x8001;

    /// 同时最多给几个窗口挂光晕：真有人置顶一堆窗口时，超出的先腾掉一个
    const MAX_OVERLAYS: usize = 8;
    /// 光晕厚度（96dpi 下 12px），按目标窗口的 DPI 缩放
    const PAD_DPX: f32 = 14.0;
    /// 圆角半径：Win11 窗口是 8px 圆角，光晕跟着它走才不别扭
    const RADIUS_DPX: f32 = 8.0;
    /// 内层光带的厚度（96dpi 下 10px）
    const INSET_DPX: f32 = 10.0;
    /// 内层光带的峰值不透明度：压在别人窗口的内容上，别太抢
    const INSET_PEAK: f32 = 0.55;
    const GWL_EXSTYLE: c_int = -20;
    const WS_EX_TOPMOST: i32 = 0x0000_0008;
    const SM_CXSCREEN: c_int = 0;
    const SM_CYSCREEN: c_int = 1;
    /// 内层形态靠它压到目标之上（§SetWindowPos§ 的 insert_after 特殊值）
    const HWND_TOPMOST: isize = -1;

    /// 光晕画在窗口外面（普通窗口）还是里面（最大化 / 满屏窗口）
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Mode {
        Outer,
        Inner,
    }

    enum Cmd {
        Show(isize),
        Hide(isize),
        Clear,
    }

    static INIT: OnceLock<Sender<Cmd>> = OnceLock::new();
    static TID: AtomicU32 = AtomicU32::new(0);
    /// 事件回调里攒下的「需要重贴」的目标：回调不能直接碰窗口表
    static DIRTY: Mutex<Vec<isize>> = Mutex::new(Vec::new());
    /// 当前挂着的目标，供事件回调做第一层过滤（绝大多数事件不是我们的目标）
    static TARGETS: Mutex<Vec<isize>> = Mutex::new(Vec::new());

    /// 给 `hwnd` 开 / 关光晕；返回 false 表示没接上（线程起不来等），调用方不该因此报错。
    pub fn set(hwnd: isize, on: bool) -> bool {
        if hwnd == 0 {
            return false;
        }
        wake(if on { Cmd::Show(hwnd) } else { Cmd::Hide(hwnd) })
    }

    /// 退出前收掉所有光晕（覆盖窗随进程消失，这里只求尽快）
    pub fn clear() {
        if INIT.get().is_none() {
            return;
        }
        wake(Cmd::Clear);
    }

    fn wake(cmd: Cmd) -> bool {
        let tx = INIT.get_or_init(start);
        if tx.send(cmd).is_err() {
            return false;
        }
        let tid = TID.load(Ordering::SeqCst);
        if tid == 0 {
            return false;
        }
        // SAFETY: 只是往自己的消息队列里塞一条自定义消息
        unsafe { PostThreadMessageW(tid, WM_WAKE, 0, 0) != 0 }
    }

    fn start() -> Sender<Cmd> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<u32>();
        let spawned = std::thread::Builder::new()
            .name("kt-glow".into())
            .spawn(move || run_loop(rx, ready_tx));
        if spawned.is_err() {
            return tx;
        }
        // 等消息泵支起来再返回，否则第一条指令会落在没人取的空队列里
        if let Ok(tid) = ready_rx.recv_timeout(Duration::from_secs(3)) {
            TID.store(tid, Ordering::SeqCst);
        }
        tx
    }

    fn install_event_hooks() -> Vec<Hook> {
        let mut hooks = Vec::new();
        for (min, max) in TRACKED_EVENTS {
            let hook = unsafe {
                SetWinEventHook(
                    min,
                    max,
                    null_mut(),
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.is_null() {
                hooks.push(hook);
            }
        }
        hooks
    }

    fn remove_event_hooks(hooks: &mut Vec<Hook>) {
        for hook in hooks.drain(..) {
            unsafe {
                UnhookWinEvent(hook);
            }
        }
    }

    fn sync_event_hooks(overlays: &HashMap<isize, Overlay>, hooks: &mut Vec<Hook>) {
        if overlays.is_empty() {
            remove_event_hooks(hooks);
        } else if hooks.is_empty() {
            *hooks = install_event_hooks();
        }
    }

    fn run_loop(rx: Receiver<Cmd>, ready: Sender<u32>) {
        // SAFETY: 整个循环都在 Win32 调用边界内，指针来自本线程栈或系统返回值
        unsafe {
            let class = wide("KitovaGlow");
            let instance = GetModuleHandleW(null());
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                wnd_proc: Some(wnd_proc),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: null_mut(),
                cursor: null_mut(),
                background: null_mut(),
                menu_name: null(),
                class_name: class.as_ptr(),
                icon_small: null_mut(),
            };
            // 重复注册会返回 0（上一轮没退干净的进程），不影响后面建窗
            RegisterClassExW(&wc);

            let mut hooks = Vec::new();
            let mut msg: Msg = std::mem::zeroed();
            // 强制在发送 thread id 前建立消息队列，防止首个 PostThreadMessageW(WM_WAKE) 丢失
            PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);

            let _ = ready.send(GetCurrentThreadId());

            let mut overlays: HashMap<isize, Overlay> = HashMap::new();
            loop {
                let got = GetMessageW(&mut msg, null_mut(), 0, 0);
                if got <= 0 {
                    break; // 0 = WM_QUIT，-1 = 出错，都收工
                }
                if msg.message == WM_WAKE {
                    while let Ok(cmd) = rx.try_recv() {
                        apply(&mut overlays, cmd);
                    }
                    let dirty = std::mem::take(&mut *lock(&DIRTY));
                    for target in dirty {
                        sync_existing(&mut overlays, target);
                    }
                    sync_event_hooks(&overlays, &mut hooks);
                    publish(&overlays);
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            overlays.clear();
            remove_event_hooks(&mut hooks);
        }
    }

    fn apply(overlays: &mut HashMap<isize, Overlay>, cmd: Cmd) {
        match cmd {
            Cmd::Show(target) => sync_or_create(overlays, target),
            // 取消置顶：整层销毁并从 DIRTY 剔除，避免同批 WinEvent 把已隐藏目标复活
            Cmd::Hide(target) => {
                overlays.remove(&target);
                lock(&DIRTY).retain(|&t| t != target);
            }
            Cmd::Clear => {
                overlays.clear();
                lock(&DIRTY).clear();
            }
        }
    }

    /// 设了 `KT_GLOW_TRACE` 就把几何打到 stderr：覆盖层没有别的观测手段。
    fn trace(build: impl FnOnce() -> String) {
        static ON: OnceLock<bool> = OnceLock::new();
        if *ON.get_or_init(|| std::env::var_os("KT_GLOW_TRACE").is_some()) {
            eprintln!("[glow] {}", build());
        }
    }

    fn sync_or_create(overlays: &mut HashMap<isize, Overlay>, target: isize) {
        sync_impl(overlays, target, true);
    }

    fn sync_existing(overlays: &mut HashMap<isize, Overlay>, target: isize) {
        if !overlays.contains_key(&target) {
            return;
        }
        sync_impl(overlays, target, false);
    }

    fn sync_impl(overlays: &mut HashMap<isize, Overlay>, target: isize, create: bool) {
        let window = target as Hwnd;
        // SAFETY: 句柄来自我们自己的调用方，这里逐个 API 复核，不信任缓存
        if unsafe { IsWindow(window) } == 0 {
            overlays.remove(&target);
            return;
        }
        // 隐藏 / 最小化的窗口不该留一圈悬空的光：整层收起，等它回来再贴
        let visible = unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 };
        if !visible {
            if let Some(overlay) = overlays.get(&target) {
                overlay.hide();
            }
            return;
        }
        let Some(frame) = frame_rect(window) else {
            overlays.remove(&target);
            return;
        };
        let scale = dpi_scale(window);
        // 铺满屏幕的窗口外面没地方画，光圈只能收进窗内
        let mode = if fills_screen(window, &frame) {
            Mode::Inner
        } else {
            Mode::Outer
        };
        let pad = match mode {
            Mode::Inner => 0,
            Mode::Outer => (PAD_DPX * scale).round().max(6.0) as c_int,
        };
        let w = frame.right - frame.left + pad * 2;
        let h = frame.bottom - frame.top + pad * 2;
        if w <= 0 || h <= 0 {
            return;
        }
        if !overlays.contains_key(&target) {
            if !create {
                return;
            }
            if overlays.len() >= MAX_OVERLAYS {
                if let Some(dropped) = overlays.keys().next().copied() {
                    overlays.remove(&dropped);
                }
            }
            match Overlay::create() {
                Some(overlay) => {
                    overlays.insert(target, overlay);
                }
                None => return,
            }
        }
        let Some(overlay) = overlays.get_mut(&target) else {
            return;
        };
        trace(|| {
            format!(
                "target={target:#x} mode={} frame=({},{},{},{}) scale={scale} pad={pad} size={w}x{h}",
                match mode {
                    Mode::Inner => "inner",
                    Mode::Outer => "outer",
                },
                frame.left,
                frame.top,
                frame.right,
                frame.bottom
            )
        });
        overlay.paint(Placement {
            x: frame.left - pad,
            y: frame.top - pad,
            w,
            h,
            pad,
            scale,
            mode,
        });
        // 每次都重摆一次 z 序：目标可能被别的窗口顶上来过
        match mode {
            Mode::Inner => overlay.stack_over(),
            Mode::Outer => overlay.stack_under(window),
        }
        overlay.show();
        trace(|| format!("target={target:#x} {}", overlay_state(overlay.window)));
    }

    /// 这个窗口是不是已经铺满整块屏幕（最大化或全屏），外面没地方画光晕了。
    ///
    /// §IsZoomed§ 覆盖常规最大化；无边框满屏的窗口（全屏游戏、自绘标题栏的应用）
    /// 靠四边贴屏判断兜底。
    fn fills_screen(window: Hwnd, frame: &Rect) -> bool {
        const EDGE: c_int = 4;
        // SAFETY: window 已由调用方校验
        unsafe {
            if IsZoomed(window) != 0 {
                return true;
            }
            let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
            if !monitor.is_null() {
                let mut info = MonitorInfo {
                    cb_size: std::mem::size_of::<MonitorInfo>() as u32,
                    rc_monitor: Rect::default(),
                    rc_work: Rect::default(),
                    dw_flags: 0,
                };
                if GetMonitorInfoW(monitor, &mut info) != 0 {
                    let r = info.rc_monitor;
                    return frame.left <= r.left + EDGE
                        && frame.top <= r.top + EDGE
                        && frame.right >= r.right - EDGE
                        && frame.bottom >= r.bottom - EDGE;
                }
            }
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            if sw <= 0 || sh <= 0 {
                return false;
            }
            frame.left <= EDGE
                && frame.top <= EDGE
                && frame.right >= sw - EDGE
                && frame.bottom >= sh - EDGE
        }
    }

    /// 目标窗口的**真实可见边界**。
    ///
    /// `GetWindowRect` 含不可见的缩放边框（Win10 上外侧还有 7~8px 空白），直接用它
    /// 光晕会离窗口浮出十几像素；DWM 的 EXTENDED_FRAME_BOUNDS 才是眼睛看到的那个框。
    fn frame_rect(window: Hwnd) -> Option<Rect> {
        let mut raw = Rect::default();
        // SAFETY: window 已由调用方校验；raw / frame 都是本栈变量
        unsafe {
            if GetWindowRect(window, &mut raw) == 0 || raw.right <= raw.left {
                return None;
            }
            let mut frame = Rect::default();
            let hr = DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                &mut frame as *mut Rect as *mut c_void,
                std::mem::size_of::<Rect>() as u32,
            );
            if hr == 0 && agrees(&frame, &raw) {
                return Some(frame);
            }
        }
        Some(raw)
    }

    /// DWM 的框和 GetWindowRect 报的是不是同一个窗口。
    ///
    /// 进程 DPI 感知级别和窗口对不上时（比如探针没设 per-monitor-v2），DWM 会给出
    /// 一套完全对不上的坐标，照着它画就会把光晕甩到别处去。宁可用粗一点的 GetWindowRect。
    fn agrees(frame: &Rect, raw: &Rect) -> bool {
        const SLACK: c_int = 48;
        frame.right > frame.left
            && frame.bottom > frame.top
            && (frame.left - raw.left).abs() <= SLACK
            && (frame.top - raw.top).abs() <= SLACK
            && (frame.right - raw.right).abs() <= SLACK
            && (frame.bottom - raw.bottom).abs() <= SLACK
    }

    fn dpi_scale(window: Hwnd) -> f32 {
        // SAFETY: window 已由调用方校验
        let dpi = unsafe { GetDpiForWindow(window) };
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }

    /// 覆盖窗自己的状态：trace 打开时用来判断「到底贴上去了没有」。
    ///
    /// 光晕是屏幕上的像素，没有 DOM 可看；出问题时只能靠这几项区分是没画、没显示，
    /// 还是画了但被目标窗口盖住。
    fn overlay_state(window: Hwnd) -> String {
        // SAFETY: 句柄是本线程创建的；只读查询
        unsafe {
            let mut rect = Rect::default();
            GetWindowRect(window, &mut rect);
            let mut class = [0u16; 64];
            let len =
                GetClassNameW(window, class.as_mut_ptr(), class.len() as c_int).max(0) as usize;
            let name = String::from_utf16_lossy(&class[..len.min(class.len())]);
            // 不能用 WindowFromPoint 探 z 序：本窗口带 WS_EX_TRANSPARENT，命中测试会跳过它
            let ex = GetWindowLongW(window, GWL_EXSTYLE);
            format!(
                "overlay={name} rect=({},{},{},{}) visible={} topmost={}",
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                IsWindowVisible(window) != 0,
                ex & WS_EX_TOPMOST != 0,
            )
        }
    }

    fn publish(overlays: &HashMap<isize, Overlay>) {
        let mut targets = lock(&TARGETS);
        targets.clear();
        targets.extend(overlays.keys().copied());
    }

    fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        // 中毒也取回内层：这里都只是句柄清单，没有写了一半的状态
        mutex.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 事件回调：只关心「正挂着光晕的那几个窗口」，其余一律忽略。
    ///
    /// 回调在安装它的线程（也就是 `kt-glow`）上执行，所以往自己的队列里塞消息是安全的。
    unsafe extern "system" fn on_event(
        _hook: Hook,
        _event: u32,
        hwnd: Hwnd,
        id_object: i32,
        _id_child: i32,
        _thread: u32,
        _time: u32,
    ) {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if id_object != OBJID_WINDOW || hwnd.is_null() {
                return;
            }
            let target = hwnd as isize;
            if !lock(&TARGETS).contains(&target) {
                return;
            }
            {
                let mut dirty = lock(&DIRTY);
                if dirty.len() < 64 && !dirty.contains(&target) {
                    dirty.push(target);
                }
            }
            PostThreadMessageW(GetCurrentThreadId(), WM_WAKE, 0, 0);
        }));
    }

    unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        DefWindowProcW(hwnd, msg, w, l)
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// 一次贴图的全部几何参数：覆盖窗左上角、尺寸、四周留白、DPI、形态
    struct Placement {
        x: c_int,
        y: c_int,
        w: c_int,
        h: c_int,
        pad: c_int,
        scale: f32,
        mode: Mode,
    }

    /// 一块贴上去的分层位图（连同它自己的窗口）
    struct Overlay {
        window: Hwnd,
        memory_dc: Hdc,
        bitmap: Hgdi,
        /// 第一次 SelectObject 拿到的原配位图，销毁前要选回去
        stock: Hgdi,
        size: (c_int, c_int),
        /// DPI 缩放取整到 0.01，换显示器时能命中缓存失效
        scale_q: i32,
        /// 当前位图是外层光晕还是内层光带
        mode: Mode,
    }

    impl Overlay {
        fn create() -> Option<Self> {
            let class = wide("KitovaGlow");
            // SAFETY: 创建属于本线程的无边框分层窗；参数都是本栈上的有效值
            unsafe {
                let window = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    class.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null_mut(),
                );
                if window.is_null() {
                    return None;
                }
                let screen = GetDC(null_mut());
                if screen.is_null() {
                    DestroyWindow(window);
                    return None;
                }
                let memory_dc = CreateCompatibleDC(screen);
                ReleaseDC(null_mut(), screen);
                if memory_dc.is_null() {
                    DestroyWindow(window);
                    return None;
                }
                Some(Overlay {
                    window,
                    memory_dc,
                    bitmap: null_mut(),
                    stock: null_mut(),
                    size: (0, 0),
                    scale_q: 0,
                    mode: Mode::Outer,
                })
            }
        }

        fn paint(&mut self, placement: Placement) {
            let Placement {
                x,
                y,
                w,
                h,
                pad,
                scale,
                mode,
            } = placement;
            let scale_q = (scale * 100.0).round() as i32;
            if self.size != (w, h) || self.scale_q != scale_q || self.mode != mode {
                if !self.rebuild(w, h, pad, scale, mode) {
                    return;
                }
                self.size = (w, h);
                self.scale_q = scale_q;
                self.mode = mode;
            }
            // SAFETY: 句柄由本结构持有，位图与 DC 都已就绪
            unsafe {
                let screen = GetDC(null_mut());
                if screen.is_null() {
                    return;
                }
                let size = Size { cx: w, cy: h };
                let dst = Point { x, y };
                let src = Point { x: 0, y: 0 };
                let blend = BlendFunction {
                    blend_op: 0,
                    blend_flags: 0,
                    source_constant_alpha: 255,
                    alpha_format: 1,
                };
                UpdateLayeredWindow(
                    self.window,
                    screen,
                    &dst,
                    &size,
                    self.memory_dc,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                ReleaseDC(null_mut(), screen);
            }
        }

        fn rebuild(&mut self, w: c_int, h: c_int, pad: c_int, scale: f32, mode: Mode) -> bool {
            let pixels = match mode {
                Mode::Outer => {
                    let radius = (RADIUS_DPX * scale).round().max(2.0);
                    build_glow(w, h, pad, radius, scale)
                }
                Mode::Inner => build_ring(w, h, scale),
            };
            let info = BitmapInfo {
                header: BitmapInfoHeader {
                    size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                    width: w,
                    // 负数 = 自上而下，与我们生成的行序一致
                    height: -h,
                    planes: 1,
                    bit_count: 32,
                    compression: 0,
                    size_image: 0,
                    x_pels_per_meter: 0,
                    y_pels_per_meter: 0,
                    colors_used: 0,
                    colors_important: 0,
                },
                colors: [0],
            };
            let mut bits: *mut c_void = null_mut();
            // SAFETY: 本线程调用；info / bits 都是本栈上的有效值
            unsafe {
                let screen = GetDC(null_mut());
                if screen.is_null() {
                    return false;
                }
                let bitmap =
                    CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                ReleaseDC(null_mut(), screen);
                if bitmap.is_null() || bits.is_null() {
                    if !bitmap.is_null() {
                        DeleteObject(bitmap);
                    }
                    return false;
                }
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
                let previous = SelectObject(self.memory_dc, bitmap);
                if previous.is_null() || previous == (-1isize as *mut c_void) {
                    DeleteObject(bitmap);
                    return false;
                }
                if self.stock.is_null() {
                    self.stock = previous;
                }
                if !self.bitmap.is_null() {
                    // 旧位图已经不在 DC 里了，可以安全删除
                    DeleteObject(self.bitmap);
                }
                self.bitmap = bitmap;
            }
            true
        }

        fn stack_under(&self, target: Hwnd) {
            // SAFETY: 两个句柄都有效；只改 z 序，不动几何、不抢焦点
            unsafe {
                SetWindowPos(
                    self.window,
                    target,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }

        /// 压到目标**之上**：铺满屏幕的窗口，光晕只能画在它自己的边上。
        ///
        /// 覆盖窗是点击穿透 + 不激活的，压在上面不影响操作；用 HWND_TOPMOST 是为了
        /// 稳稳落在同样是 topmost 的目标之上。
        fn stack_over(&self) {
            // SAFETY: 句柄有效；只改 z 序，不动几何、不抢焦点
            unsafe {
                SetWindowPos(
                    self.window,
                    HWND_TOPMOST as Hwnd,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }

        fn show(&self) {
            // SAFETY: 句柄有效；SW_SHOWNOACTIVATE 不会抢焦点
            unsafe {
                if IsWindowVisible(self.window) == 0 {
                    ShowWindow(self.window, SW_SHOWNOACTIVATE);
                }
            }
        }

        fn hide(&self) {
            // SAFETY: 同上
            unsafe {
                if IsWindowVisible(self.window) != 0 {
                    ShowWindow(self.window, SW_HIDE);
                }
            }
        }
    }

    impl Drop for Overlay {
        fn drop(&mut self) {
            // SAFETY: 句柄都是本线程创建的；顺序是「关窗 → 还原 DC → 释放位图与 DC」
            unsafe {
                if !self.window.is_null() {
                    DestroyWindow(self.window);
                }
                if !self.stock.is_null() {
                    SelectObject(self.memory_dc, self.stock);
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                if !self.memory_dc.is_null() {
                    DeleteDC(self.memory_dc);
                }
            }
        }
    }

    /// 生成一块预乘 alpha 的圆角外发光（BGRA，自上而下）。
    ///
    /// `w` / `h` 是整张贴图（含四周 `pad` 的发光区），窗口本体占中间那块，
    /// 中间**留全透明**：那部分由目标窗口自己盖住，填色反而会在 Win11 的圆角处糊出来。
    /// 纯函数，可单测（见下方 `glow_is_hollow_and_soft`）。
    fn build_glow(w: c_int, h: c_int, pad: c_int, radius: f32, scale: f32) -> Vec<u8> {
        let (width, height) = (w.max(1) as usize, h.max(1) as usize);
        let mut pixels = vec![0u8; width * height * 4];
        // 与 --kt-accent(#1d6edc) 同色
        let (r, g, b) = (29.0f32, 110.0f32, 220.0f32);
        let pad = pad.max(1) as f32;
        let half_w = (width as f32 - pad * 2.0).max(1.0) / 2.0;
        let half_h = (height as f32 - pad * 2.0).max(1.0) / 2.0;
        let center_x = pad + half_w;
        let center_y = pad + half_h;
        // 紧贴窗边那一道亮线（3px 上下），负责让轮廓清楚
        let core = (3.0 * scale).max(1.5);
        // 内部完全透明的中心矩形可直接跳过，避免缩放时遍历 95%+ 无效像素
        let strip = (pad.ceil() as usize)
            .saturating_add(radius.ceil() as usize)
            .saturating_add(1);
        for y in 0..height {
            let skip_middle = y >= strip && y + strip < height && strip * 2 < width;
            let py = y as f32 + 0.5;
            let mut x = 0usize;
            while x < width {
                if skip_middle && x == strip {
                    x = width - strip;
                    continue;
                }
                let px = x as f32 + 0.5;
                // 圆角矩形的有符号距离场：>0 在窗口外，<=0 在窗口内
                let qx = (px - center_x).abs() - half_w + radius;
                let qy = (py - center_y).abs() - half_h + radius;
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                if d > 0.0 {
                    let t = d / pad;
                    if t < 1.0 {
                        // 外圈：越靠窗越亮，向外平滑衰减；line：贴边的一层亮芯，别做太硬
                        let halo = (1.0 - t).powf(1.9) * 0.62;
                        let line = (1.0 - d / (core * 2.5)).max(0.0).powf(2.0) * 0.42;
                        let alpha = (halo + line).min(0.92);
                        let index = (y * width + x) * 4;
                        pixels[index] = (b * alpha) as u8;
                        pixels[index + 1] = (g * alpha) as u8;
                        pixels[index + 2] = (r * alpha) as u8;
                        pixels[index + 3] = (alpha * 255.0) as u8;
                    }
                }
                x += 1;
            }
        }
        pixels
    }

    /// 生成一条**贴着窗边向内衰减**的光带（预乘 alpha，BGRA，自上而下）。
    ///
    /// 铺满屏幕的窗口没有「外面」，光晕只能压在它自己的边上：整张贴图就是窗口本身，
    /// 中间绝大部分全透明，只有一圈向内渐隐的柔光。不取圆角——最大化窗口本身就是方的。
    fn build_ring(w: c_int, h: c_int, scale: f32) -> Vec<u8> {
        let (width, height) = (w.max(1) as usize, h.max(1) as usize);
        let mut pixels = vec![0u8; width * height * 4];
        // 与 --kt-accent(#1d6edc) 同色
        let (r, g, b) = (29.0f32, 110.0f32, 220.0f32);
        let band = (INSET_DPX * scale).max(4.0);
        // 贴边那一道更亮的芯，让边界清楚
        let core = (2.0 * scale).max(1.0);
        let half_w = width as f32 / 2.0;
        let half_h = height as f32 / 2.0;
        let strip = (band.ceil() as usize).saturating_add(1);
        for y in 0..height {
            let skip_middle = y >= strip && y + strip < height && strip * 2 < width;
            let py = y as f32 + 0.5;
            let mut x = 0usize;
            while x < width {
                if skip_middle && x == strip {
                    x = width - strip;
                    continue;
                }
                let px = x as f32 + 0.5;
                // 距最近一条边框有多远（边框上为 0，往窗内变大）
                let inset = (half_w - (px - half_w).abs()).min(half_h - (py - half_h).abs());
                if inset >= 0.0 && inset < band {
                    let t = inset / band;
                    let glow = (1.0 - t).powf(2.0) * INSET_PEAK;
                    let line = (1.0 - inset / core).max(0.0).powf(2.0) * 0.2;
                    let alpha = (glow + line).min(0.8);
                    let index = (y * width + x) * 4;
                    pixels[index] = (b * alpha) as u8;
                    pixels[index + 1] = (g * alpha) as u8;
                    pixels[index + 2] = (r * alpha) as u8;
                    pixels[index + 3] = (alpha * 255.0) as u8;
                }
                x += 1;
            }
        }
        pixels
    }

    #[cfg(test)]
    mod tests {
        use super::{build_glow, build_ring};

        fn alpha(pixels: &[u8], width: usize, x: usize, y: usize) -> u8 {
            pixels[(y * width + x) * 4 + 3]
        }

        #[test]
        fn ring_hugs_the_border_and_leaves_the_middle_clear() {
            let (w, h) = (200i32, 120i32);
            let pixels = build_ring(w, h, 1.0);
            let width = w as usize;
            let border = alpha(&pixels, width, 0, 60);
            let near = alpha(&pixels, width, 4, 60);
            let fading = alpha(&pixels, width, 9, 60);
            let middle = alpha(&pixels, width, 100, 60);
            assert!(border > 60, "贴着边框那条最亮，实际 {border}");
            assert!(border > near, "应当向内衰减：{border} 与 {near}");
            assert!(near > fading, "应当向内衰减：{near} 与 {fading}");
            assert_eq!(middle, 0, "正中间必须全透明，否则会糊住窗口内容");
        }

        #[test]
        fn glow_is_hollow_and_soft() {
            let pad = 8i32;
            let (inner_w, inner_h) = (40usize, 20usize);
            let w = inner_w as i32 + pad * 2;
            let h = inner_h as i32 + pad * 2;
            let pixels = build_glow(w, h, pad, 8.0, 1.0);
            assert_eq!(
                alpha(&pixels, w as usize, pad as usize + 20, pad as usize + 10),
                0,
                "窗口内部必须全透明"
            );
            assert!(
                alpha(&pixels, w as usize, pad as usize - 1, pad as usize + 10) > 0,
                "贴着窗口的一侧应该有发光"
            );
            assert_eq!(
                alpha(&pixels, w as usize, 0, 0),
                0,
                "远离窗口的角落不该发光"
            );
            assert!(alpha(&pixels, w as usize, pad as usize + 20, pad as usize - 1) > 0);
        }

        #[test]
        fn glow_alpha_falls_off_outwards() {
            let pad = 10i32;
            let w = 30i32 + pad * 2;
            let pixels = build_glow(w, 10 + pad * 2, pad, 8.0, 1.0);
            let mid = 15usize;
            let near = alpha(&pixels, w as usize, pad as usize - 1, mid);
            let far = alpha(&pixels, w as usize, 1, mid);
            assert!(near > far, "越靠窗口越亮：near={near} far={far}");
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn set(_hwnd: isize, _on: bool) -> bool {
        false
    }

    pub fn clear() {}
}

pub use imp::{clear, set};
