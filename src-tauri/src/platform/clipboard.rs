//! 剪贴板变更监听。
//!
//! 可启停、回调式的 Windows 剪贴板监听器，供「剪贴板历史」这类上层功能消费：
//! 消息专用窗口（`HWND_MESSAGE`）+ `AddClipboardFormatListener`，独立线程跑消息泵，
//! `WM_CLIPBOARDUPDATE` 到达时读出 `CF_UNICODETEXT` 交给回调。
//!
//! 为什么不轮询：没有变更事件就只能定时读，空转一整天；系统的
//! `WM_CLIPBOARDUPDATE` 只在内容真正变化时来一条。
//!
//! 回调跑在监听线程里，只允许把 [`ClipSample`] 交出去——在里面碰 Tauri / UI 会死锁，
//! 上层要么投递到自己的队列，要么 `run_on_main_thread`。
//!
//! 与 `glow.rs` 一样不引入 `windows` crate，直接 `extern "system"` 声明所需 API。

/// 一次剪贴板变化：文本 + 它的来源进程（显示名）。
///
/// 两个字段一起交出去，是因为「谁复制的」和「复制了什么」必须在**同一次通知**里
/// 取值：先拿文本、再回头去查 owner，owner 可能已经被下一个复制换掉了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipSample {
    /// 剪贴板里的纯文本
    pub text: String,
    /// owner 进程的显示名（去目录、去 `.exe`、保留原始大小写）；取不到为 `None`
    pub source: Option<String>,
}

/// 从全路径里取**进程名**（小写、不含目录、保留 `.exe`）。
///
/// `QueryFullProcessImageNameW` 给的是完整路径，而黑名单是按进程名配的，
/// 所以只留最后一段。反斜杠、正斜杠都当分隔符：用户可能把路径从别处粘过来。
pub fn process_name_of(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let name = trimmed.rsplit(['\\', '/']).next().map_or("", str::trim);
    if name.is_empty() {
        None
    } else {
        Some(name.to_ascii_lowercase())
    }
}

/// 进程名是否命中黑名单。
///
/// 两边都忽略大小写并去掉尾部 `.exe`：用户配 `notepad`，系统给 `Notepad.EXE`，
/// 这两种写法必须是同一个答案。空进程名永不命中（取不到来源时不该被误杀）。
pub fn is_blacklisted(process_name: &str, blacklist: &[String]) -> bool {
    let name = without_exe(process_name.trim());
    if name.is_empty() {
        return false;
    }
    blacklist.iter().any(|entry| {
        let entry = without_exe(entry.trim());
        !entry.is_empty() && entry.eq_ignore_ascii_case(name)
    })
}

/// 从全路径里取**显示用**的进程名：只留最后一段文件名、去掉尾部 `.exe`、
/// **保留原始大小写**（例如 `Code`、`chrome`）。
///
/// 与 [`process_name_of`] 的差别正是大小写：黑名单比对要折叠大小写，而历史列表里
/// 「来自哪个 App」要显示用户认得的写法 —— `Code` 比 `code` 有用得多。
pub fn display_name_of(path: &str) -> Option<String> {
    let trimmed = path.trim();
    let name = trimmed.rsplit(['\\', '/']).next().map_or("", str::trim);
    let name = without_exe(name);
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// 去掉尾部的 `.exe`（大小写不敏感）
fn without_exe(name: &str) -> &str {
    const SUFFIX: &[u8] = b".exe";
    let bytes = name.as_bytes();
    if bytes.len() > SUFFIX.len()
        && bytes[bytes.len() - SUFFIX.len()..].eq_ignore_ascii_case(SUFFIX)
    {
        // `.exe` 是纯 ASCII，砍掉 4 字节后仍落在字符边界上
        &name[..name.len() - SUFFIX.len()]
    } else {
        name
    }
}

#[cfg(windows)]
mod imp {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::Arc;
    use std::sync::Mutex;
    use std::thread::JoinHandle;
    use std::time::Duration;

    use super::{display_name_of, is_blacklisted, ClipSample};

    type Hwnd = *mut c_void;
    type Hinstance = *mut c_void;
    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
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
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
        cls_extra: i32,
        wnd_extra: i32,
        instance: Hinstance,
        icon: *mut c_void,
        cursor: *mut c_void,
        background: *mut c_void,
        menu_name: *const u16,
        class_name: *const u16,
        icon_small: *mut c_void,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: *mut c_void,
            instance: Hinstance,
            param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostThreadMessageW(tid: u32, msg: u32, w: usize, l: isize) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn AddClipboardFormatListener(hwnd: Hwnd) -> i32;
        fn RemoveClipboardFormatListener(hwnd: Hwnd) -> i32;
        fn OpenClipboard(hwnd: Hwnd) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(format: u32) -> Handle;
        fn GetClipboardOwner() -> Hwnd;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
        fn GetClipboardSequenceNumber() -> u32;
        fn GlobalLock(mem: Handle) -> *mut c_void;
        fn GlobalUnlock(mem: Handle) -> i32;
        fn GlobalSize(mem: Handle) -> usize;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(
            process: Handle,
            flags: u32,
            buf: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetLastError() -> u32;
    }

    /// 消息专用窗口的父窗口：只收消息，不上屏
    const HWND_MESSAGE: isize = -3;
    /// 剪贴板内容变化（`AddClipboardFormatListener` 的投递）
    const WM_CLIPBOARDUPDATE: u32 = 0x031d;
    const WM_QUIT: u32 = 0x0012;
    const CF_UNICODETEXT: u32 = 13;
    /// `PROCESS_QUERY_LIMITED_INFORMATION`：只要进程路径，权限最低的那档
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    const WINDOW_CLASS: &str = "KitovaClipboard";
    /// `QueryFullProcessImageNameW` 的输出缓冲（UTF-16 码元）
    const MAX_IMAGE_UNITS: usize = 4096;
    /// 与 `store::clipboard::MAX_TEXT_BYTES` 保持一致，避免超长文本在去重状态常驻大内存或截断后失配
    const MAX_DEDUPE_TEXT_BYTES: usize = 100 * 1024;
    /// 剪贴板被别的进程占着时的抢锁次数与间隔
    const OPEN_ATTEMPTS: u32 = 5;
    const OPEN_RETRY: Duration = Duration::from_millis(10);

    // 回调与黑名单只存在于监听线程：`wnd_proc` 里不必再查表
    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    struct State {
        blacklist: Vec<String>,
        dedupe: Arc<Mutex<Dedupe>>,
        on_text: Box<dyn FnMut(ClipSample) + Send>,
    }

    /// 判断「这条通知算不算一次新复制」的状态。
    ///
    /// Windows 对**内容没改**也会再发 `WM_CLIPBOARDUPDATE`（迟延渲染的所有者被我们读了
    /// 一次、所有者进程退出，都会重刷一遍）。只按队首去重的话，用户删掉刚复制的那条之后，
    /// 紧跟着的重复通知会把它原样写回历史。
    ///
    /// 这里同时记剪贴板序列号和文本：序列号认得出「同一个剪贴板版本又通知了一次」，
    /// 文本兜住「序列号涨了但内容一模一样」的重刷。监听线程和删除命令共享同一份，
    /// 所以用户删掉某条后可以只为**那段文本**解除去重（见 `forget_text`）。
    #[derive(Default)]
    struct Dedupe {
        /// 上次入库时剪贴板的版本号（`GetClipboardSequenceNumber`）
        last_seq: Option<u32>,
        /// 上次入库文本（按存储上限截断后）的 `(字节长度, SHA-256)` 指纹
        last_fingerprint: Option<(usize, [u8; 32])>,
    }

    fn text_fingerprint(text: &str) -> (usize, [u8; 32]) {
        use sha2::{Digest as _, Sha256};
        let mut end = text.len().min(MAX_DEDUPE_TEXT_BYTES);
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        let slice = &text[..end];
        let digest: [u8; 32] = Sha256::digest(slice.as_bytes()).into();
        (slice.len(), digest)
    }

    impl Dedupe {
        /// 记下这次准备入库的内容，返回它是否算一次新复制。
        ///
        /// 黑名单命中在调用之前就返回了，被拦下的内容不会污染这里的去重状态。
        fn accept(&mut self, seq: u32, text: &str) -> bool {
            if self.last_seq == Some(seq) {
                return false;
            }
            let fp = text_fingerprint(text);
            if self.last_fingerprint == Some(fp) {
                return false;
            }
            self.last_seq = Some(seq);
            self.last_fingerprint = Some(fp);
            true
        }

        /// 用户删掉了这段文本：允许他再复制一模一样的内容时重新入库。
        ///
        /// **只清文本、不清序列号**——刚删掉的那条，同一个剪贴板版本的重复通知照样要被丢掉，
        /// 否则删一次又被写回来。删的是别的条目时这里什么都不做。
        fn forget_text(&mut self, text: &str) {
            let fp = text_fingerprint(text);
            if self.last_fingerprint == Some(fp) {
                self.last_fingerprint = None;
            }
        }
    }

    /// 去重状态的锁只在内部短暂持有：调用方（删除命令）此时可能正握着服务的锁，
    /// 而监听线程拿到这把锁后会在**放开它之后**才回调上层，所以两把锁不会反向嵌套。
    ///
    /// 锁里 panic 过也不能让剪贴板从此失效（坏数据的后果最多是「多记一条」）。
    fn dedupe_guard(dedupe: &Mutex<Dedupe>) -> std::sync::MutexGuard<'_, Dedupe> {
        match dedupe.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 剪贴板监听器。`stop()` 或 `Drop` 都会让监听线程退出并等它结束。
    pub struct ClipboardWatcher {
        thread_id: u32,
        handle: Option<JoinHandle<()>>,
        dedupe: Arc<Mutex<Dedupe>>,
    }

    impl ClipboardWatcher {
        /// 开始监听。`blacklist` 里的进程名（带不带 `.exe` 都行、大小写不敏感）
        /// 产生的文本不会交给 `on_text`。
        ///
        /// 返回 `Err` 表示窗口/监听注册失败，此时不会有线程残留。
        pub fn start<F>(blacklist: Vec<String>, on_text: F) -> Result<Self, String>
        where
            F: FnMut(ClipSample) + Send + 'static,
        {
            let (ready, ready_rx) = mpsc::channel::<Result<(), String>>();
            let thread_id = Arc::new(AtomicU32::new(0));
            let worker_id = Arc::clone(&thread_id);
            // 去重状态归宿主所有、监听线程用同一份：用户删掉某条历史时要能通知到那边
            let dedupe = Arc::new(Mutex::new(Dedupe::default()));
            let worker_dedupe = Arc::clone(&dedupe);
            let handle = std::thread::Builder::new()
                .name("kt-clipboard".into())
                .spawn(move || run(blacklist, on_text, worker_dedupe, worker_id, ready))
                .map_err(|e| format!("启动剪贴板监听线程失败：{e}"))?;
            // 线程无论成败都会先报一次结果，所以这里不会无限等下去
            match ready_rx.recv() {
                Ok(Ok(())) => Ok(Self {
                    thread_id: thread_id.load(Ordering::SeqCst),
                    handle: Some(handle),
                    dedupe,
                }),
                Ok(Err(reason)) => {
                    let _ = handle.join();
                    Err(reason)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err("剪贴板监听线程在初始化时退出".into())
                }
            }
        }

        /// 停止监听并等线程收尾（窗口销毁、监听注销都在那个线程上完成）。
        pub fn stop(mut self) {
            self.shutdown();
        }

        /// 用户删掉了这段文本：让他再复制一模一样的内容时重新入库。
        ///
        /// 只对「刚入库的就是这段」生效，删别的条目不会把去重状态搅乱。
        pub fn forget_text(&self, text: &str) {
            dedupe_guard(&self.dedupe).forget_text(text);
        }

        fn shutdown(&mut self) {
            let Some(handle) = self.handle.take() else {
                return;
            };
            if self.thread_id != 0 {
                // SAFETY: 只是往监听线程的消息队列投一条 WM_QUIT，让它自己跳出消息泵
                unsafe {
                    PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
                }
            }
            let _ = handle.join();
        }
    }

    impl Drop for ClipboardWatcher {
        fn drop(&mut self) {
            // 忘了调 stop 也不留僵尸线程
            self.shutdown();
        }
    }

    /// 线程入口：建消息窗 → 挂监听 → 跑消息泵 → 收尾。
    fn run<F>(
        blacklist: Vec<String>,
        on_text: F,
        dedupe: Arc<Mutex<Dedupe>>,
        thread_id: Arc<AtomicU32>,
        ready: Sender<Result<(), String>>,
    ) where
        F: FnMut(ClipSample) + Send + 'static,
    {
        // SAFETY: 只读本线程自己的 id
        thread_id.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let window = match create_window() {
            Ok(window) => window,
            Err(reason) => {
                let _ = ready.send(Err(reason));
                return;
            }
        };
        if ready.send(Ok(())).is_err() {
            // 启动方已经不在了，别让窗口留在没人管的状态
            teardown(window);
            return;
        }
        STATE.with(|slot| {
            *slot.borrow_mut() = Some(State {
                blacklist,
                dedupe,
                on_text: Box::new(on_text),
            });
        });
        message_loop();
        STATE.with(|slot| slot.borrow_mut().take());
        teardown(window);
    }

    fn teardown(window: Hwnd) {
        // SAFETY: 窗口是本线程建的，Win32 也只允许创建它的线程销毁它
        unsafe {
            RemoveClipboardFormatListener(window);
            DestroyWindow(window);
        }
    }

    fn create_window() -> Result<Hwnd, String> {
        let class = wide(WINDOW_CLASS);
        // SAFETY: 类名与实例句柄都是本函数栈上的有效值；建出来的是本线程的消息专用窗
        unsafe {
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
            // 重复注册返回 0（ERROR_CLASS_ALREADY_EXISTS）：进程里起第二个监听器时正常
            RegisterClassExW(&wc);
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE as Hwnd,
                null_mut(),
                instance,
                null_mut(),
            );
            if window.is_null() {
                return Err(format!("创建剪贴板消息窗口失败（{}）", last_error()));
            }
            if AddClipboardFormatListener(window) == 0 {
                let code = last_error();
                DestroyWindow(window);
                return Err(format!("注册剪贴板监听失败（{code}）"));
            }
            Ok(window)
        }
    }

    fn message_loop() {
        // SAFETY: Msg 全是标量与指针，全零是它合法的初始状态
        let mut msg: Msg = unsafe { std::mem::zeroed() };
        loop {
            // SAFETY: msg 是本栈上的缓冲区，由 GetMessageW 填充；0 = WM_QUIT，-1 = 出错
            let got = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
            if got <= 0 {
                break;
            }
            // SAFETY: msg 已由 GetMessageW 填好，这两个调用只读它
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        if msg == WM_CLIPBOARDUPDATE {
            on_clipboard_update(hwnd);
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }

    fn on_clipboard_update(window: Hwnd) {
        // 先检查来源进程黑名单，避免将密码管理器明文读入堆内存后再丢弃
        let source = source_process_name();
        let blocked = STATE.with(|slot| {
            let Ok(slot) = slot.try_borrow() else {
                return false;
            };
            let Some(state) = slot.as_ref() else {
                return false;
            };
            match source.as_deref() {
                Some(name) => is_blacklisted(name, &state.blacklist),
                None => false,
            }
        });
        if blocked {
            return;
        }

        let Some(text) = read_clipboard_text(window) else {
            return;
        };
        // 取**读之后**的序列号：我们这次读取本身就可能让迟延渲染的所有者重刷一遍
        // （序列号因此推进），而随后那些重复通知带的就是推进后的同一个号。
        // SAFETY: 纯查询，没有前置条件
        let seq = unsafe { GetClipboardSequenceNumber() };
        // 纯空白（编辑器里敲个回车也会触发更新）不值得占历史
        if text.trim().is_empty() {
            return;
        }
        STATE.with(|slot| {
            let mut slot = match slot.try_borrow_mut() {
                Ok(slot) => slot,
                Err(_) => return,
            };
            let Some(state) = slot.as_mut() else {
                return;
            };
            // 同一次复制的重复通知不是新的一次复制。锁在这里放开——下面的回调要拿服务的锁
            let accepted = dedupe_guard(&state.dedupe).accept(seq, &text);
            if !accepted {
                return;
            }
            let on_text = &mut state.on_text;
            // 用户回调 panic 不许穿过 FFI 边界，否则整个进程跟着崩
            let _ = catch_unwind(AssertUnwindSafe(|| on_text(ClipSample { text, source })));
        });
    }

    /// 读剪贴板里的纯文本（不是文本 / 读不到 → None）。
    ///
    /// 打开成功后**所有**路径都会 `CloseClipboard`，否则整台机器的剪贴板就锁死了。
    fn read_clipboard_text(window: Hwnd) -> Option<String> {
        // 刚收到通知时内容的所有者可能还没放手，短暂抢几次锁，不无休止地等
        let opened = (0..OPEN_ATTEMPTS).any(|attempt| {
            if attempt > 0 {
                std::thread::sleep(OPEN_RETRY);
            }
            // SAFETY: window 是本线程的消息专用窗；OpenClipboard 只登记占用
            unsafe { OpenClipboard(window) != 0 }
        });
        if !opened {
            return None;
        }
        let text = clipboard_text();
        // SAFETY: 上面刚 Open 成功，必须配一次 Close；它不解引用我们的任何指针
        unsafe {
            CloseClipboard();
        }
        text
    }

    fn clipboard_text() -> Option<String> {
        // SAFETY: 调用方保证剪贴板已打开；GetClipboardData 的句柄归系统所有，
        // 这里只 GlobalLock / GlobalSize / GlobalUnlock，不释放它
        unsafe {
            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return None;
            }
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let text = decode_text(ptr, GlobalSize(handle));
            // GlobalUnlock 的返回值没有信息量（计数归零成功也返回 FALSE），故意不看
            let _ = GlobalUnlock(handle);
            text
        }
    }

    /// 按 NUL 截断解码 UTF-16。`bytes` 来自 `GlobalSize`，超出它的字一律不读。
    fn decode_text(ptr: *const u16, bytes: usize) -> Option<String> {
        let units = bytes / std::mem::size_of::<u16>();
        let mut len = 0usize;
        while len < units {
            // SAFETY: len 严格小于 units，取的是 GlobalSize 报出的范围内
            if unsafe { *ptr.add(len) } == 0 {
                break;
            }
            len += 1;
        }
        if len == 0 {
            return None;
        }
        // SAFETY: 同上，len 不超过 units；这段内存在 unlock 之前一直有效
        let units = unsafe { std::slice::from_raw_parts(ptr, len) };
        Some(String::from_utf16_lossy(units))
    }

    /// 剪贴板当前内容的来源进程**显示名**（取不到 → None）。
    fn source_process_name() -> Option<String> {
        // SAFETY: 句柄成对收尾 —— OpenProcess 成功才 CloseHandle；窗口句柄只是借用
        unsafe {
            let owner = GetClipboardOwner();
            if owner.is_null() {
                return None;
            }
            let mut pid: u32 = 0;
            if GetWindowThreadProcessId(owner, &mut pid) == 0 || pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let name = image_name(process);
            CloseHandle(process);
            name
        }
    }

    /// `process` 必须是有效进程句柄，关句柄由调用方负责。
    fn image_name(process: Handle) -> Option<String> {
        let mut buf = [0u16; MAX_IMAGE_UNITS];
        let mut len = buf.len() as u32;
        // SAFETY: buf 是本栈数组且长度如实传入；QueryFullProcessImageNameW 只往里写
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) };
        if ok == 0 || len == 0 {
            return None;
        }
        let len = (len as usize).min(buf.len());
        let path = String::from_utf16_lossy(&buf[..len]);
        display_name_of(&path)
    }

    /// 最近一次 Win32 错误码：只用于把失败原因说清楚
    fn last_error() -> u32 {
        // SAFETY: 无参数查询本线程的最后错误码
        unsafe { GetLastError() }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[cfg(test)]
    mod dedupe {
        use super::Dedupe;

        #[test]
        fn same_sequence_is_not_a_new_copy() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(214, "同一段文本"));
            // 同一个剪贴板版本又通知了一次：用户没有再复制
            assert!(!dedupe.accept(214, "同一段文本"));
        }

        #[test]
        fn same_text_after_sequence_bump_is_not_a_new_copy() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(205, "同一段文本"));
            // 迟延渲染重刷会推进序列号，但内容没变，仍然不是新的一次复制
            assert!(!dedupe.accept(214, "同一段文本"));
        }

        #[test]
        fn text_differing_from_last_is_a_new_copy() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(205, "第一段"));
            assert!(dedupe.accept(224, "第二段"));
            // 隔了一条再回到旧内容 = 用户又复制了一次，照常入库（复制回填就靠这条）
            assert!(dedupe.accept(233, "第一段"));
        }

        #[test]
        fn forgotten_text_can_be_copied_again() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(214, "被删掉的那条"));
            dedupe.forget_text("被删掉的那条");
            // 用户删掉后又复制了一模一样的内容：这是新的一次复制，得重新入库
            assert!(dedupe.accept(224, "被删掉的那条"));
        }

        #[test]
        fn forgetting_keeps_repeats_of_that_version_away() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(224, "被删掉的那条"));
            dedupe.forget_text("被删掉的那条");
            // 删除动作本身不产生新的剪贴板版本：随后赶到的重复通知不许把那条写回来
            assert!(!dedupe.accept(224, "被删掉的那条"));
        }

        #[test]
        fn truncated_forget_text_clears_oversized_entry() {
            let mut dedupe = Dedupe::default();
            let oversized = "a".repeat(super::MAX_DEDUPE_TEXT_BYTES + 256);
            assert!(dedupe.accept(10, &oversized));
            let truncated = &oversized[..super::MAX_DEDUPE_TEXT_BYTES];
            dedupe.forget_text(truncated);
            assert!(dedupe.accept(11, &oversized));
        }

        #[test]
        fn forgetting_other_text_changes_nothing() {
            let mut dedupe = Dedupe::default();
            assert!(dedupe.accept(224, "留着的那条"));
            dedupe.forget_text("别的条目");
            assert!(!dedupe.accept(224, "留着的那条"));
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// 非 Windows 平台没有 Win32 剪贴板监听：`start` 一律失败，上层按「不可用」处理。
    pub struct ClipboardWatcher;

    impl ClipboardWatcher {
        pub fn start<F>(_blacklist: Vec<String>, _on_text: F) -> Result<Self, String>
        where
            F: FnMut(super::ClipSample) + Send + 'static,
        {
            Err("当前平台暂未实现剪贴板监听".into())
        }

        pub fn stop(self) {}

        pub fn forget_text(&self, _text: &str) {}
    }
}

pub use imp::ClipboardWatcher;

#[cfg(test)]
mod tests {
    use super::{display_name_of, is_blacklisted, process_name_of};

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn blacklist_ignores_case() {
        let blacklist = list(&["notepad.exe"]);
        assert!(is_blacklisted("Notepad.EXE", &blacklist));
        assert!(is_blacklisted("NOTEPAD", &blacklist));
        assert!(!is_blacklisted("NotepadX", &blacklist));
    }

    #[test]
    fn blacklist_tolerates_missing_exe_suffix() {
        assert!(is_blacklisted("notepad.exe", &list(&["notepad"])));
        assert!(is_blacklisted("notepad", &list(&["notepad.exe"])));
        // 少一个点就是另一个名字，不能被当成同一项
        assert!(!is_blacklisted("notepad", &list(&["notepadexe"])));
    }

    #[test]
    fn blacklist_empty_list_matches_nothing() {
        assert!(!is_blacklisted("notepad.exe", &[]));
    }

    #[test]
    fn blacklist_blank_process_name_never_matches() {
        let blacklist = list(&["notepad", "chrome"]);
        assert!(!is_blacklisted("", &blacklist));
        assert!(!is_blacklisted("   ", &blacklist));
    }

    #[test]
    fn blacklist_skips_blank_entries() {
        let blacklist = list(&["", "  ", ".exe", "notepad"]);
        // 空白项既不能变成「命中一切」，也不能让整张表失效
        assert!(is_blacklisted("notepad", &blacklist));
        assert!(!is_blacklisted("chrome", &blacklist));
    }

    #[test]
    fn blacklist_trims_entry_whitespace() {
        let blacklist = list(&["  Notepad.EXE  "]);
        assert!(is_blacklisted("notepad.exe", &blacklist));
    }

    #[test]
    fn process_name_takes_last_segment_of_backslash_path() {
        assert_eq!(
            process_name_of("C:\\Program Files\\Notepad++\\notepad++.exe").as_deref(),
            Some("notepad++.exe")
        );
    }

    #[test]
    fn process_name_takes_last_segment_of_forward_slash_path() {
        assert_eq!(
            process_name_of("C:/Windows/System32/cmd.exe").as_deref(),
            Some("cmd.exe")
        );
        // 混用分隔符也得取对
        assert_eq!(
            process_name_of("C:/Windows\\explorer.exe").as_deref(),
            Some("explorer.exe")
        );
    }

    #[test]
    fn process_name_of_bare_name_is_lowercased() {
        assert_eq!(
            process_name_of("Notepad.EXE").as_deref(),
            Some("notepad.exe")
        );
        assert_eq!(
            process_name_of("  NOTEPAD.EXE  ").as_deref(),
            Some("notepad.exe")
        );
    }

    #[test]
    fn process_name_of_empty_or_directory_only_yields_none() {
        assert_eq!(process_name_of(""), None);
        assert_eq!(process_name_of("   "), None);
        assert_eq!(process_name_of("C:\\Windows\\"), None);
        assert_eq!(process_name_of("/"), None);
    }

    /// 起停一次不挂死、不留线程：窗口创建、监听注册、WM_QUIT、join 这条链路。
    ///
    /// 只验证生命周期，不碰剪贴板内容 —— 回调那一段要靠真机操作验证。
    #[cfg(windows)]
    #[test]
    fn watcher_starts_and_stops() {
        use crate::platform::clipboard::ClipboardWatcher;

        // 连起两次：窗口类重复注册、消息泵反复进出都得正常
        for _ in 0..2 {
            match ClipboardWatcher::start(Vec::new(), |_text| {}) {
                Ok(watcher) => watcher.stop(),
                Err(reason) => panic!("剪贴板监听器起不来：{reason}"),
            }
        }
    }

    #[test]
    fn process_name_keeps_dots_inside_the_name() {
        // 只在最后一个分隔符处分段，名字里的点原样保留
        assert_eq!(
            process_name_of("D:\\tools\\my.app.v2.exe").as_deref(),
            Some("my.app.v2.exe")
        );
    }

    // ---------- 显示名（历史列表的「来自哪个 App」） ----------

    #[test]
    fn display_name_keeps_case_and_drops_directory_and_exe() {
        assert_eq!(
            display_name_of("C:\\Program Files\\Microsoft VS Code\\Code.exe").as_deref(),
            Some("Code"),
            "大小写是显示信息，不能被折叠"
        );
        assert_eq!(
            display_name_of("C:/Windows/System32/cmd.EXE").as_deref(),
            Some("cmd"),
            ".exe 后缀大小写不敏感地去掉"
        );
        assert_eq!(
            display_name_of("D:\\tools\\chrome").as_deref(),
            Some("chrome"),
            "本来就没有 .exe 的进程名原样保留"
        );
        assert_eq!(
            display_name_of("Notepad.EXE").as_deref(),
            Some("Notepad"),
            "裸文件名也要处理，不能只在带目录时生效"
        );
        assert_eq!(
            display_name_of("D:\\tools\\my.app.v2.exe").as_deref(),
            Some("my.app.v2"),
            "名字内部的点不能误删"
        );
        assert_eq!(
            display_name_of("  D:\\tools\\weird.exe  ").as_deref(),
            Some("weird"),
            "两端空白先清掉"
        );
    }

    #[test]
    fn display_name_of_empty_or_directory_only_yields_none() {
        assert_eq!(display_name_of(""), None);
        assert_eq!(display_name_of("   "), None);
        assert_eq!(display_name_of("C:\\Windows\\"), None);
        assert_eq!(display_name_of("/"), None);
    }

    #[test]
    fn blacklist_matches_display_name_too() {
        // 平台层现在把去掉 .exe 的显示名交给黑名单；.exe 可省、大小写不敏感这两条
        // 必须仍然成立，否则「已配置的黑名单升级后悄悄失效」
        assert!(is_blacklisted("Code", &list(&["code.exe"])));
        assert!(is_blacklisted("chrome", &list(&["CHROME"])));
        assert!(!is_blacklisted("Code", &list(&["vim"])));
    }
}
