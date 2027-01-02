//! Windows 窗口置前辅助：新启动的 mpv 窗口主动提到最前。
//!
//! 背景：在网页里点播放后，真正拉起 mpv 的是后台服务进程，而不是前台窗口；
//! Windows 的前台锁定（foreground lock）会阻止后台进程把新窗口抢到前台，
//! 于是 mpv 窗口经常出现在浏览器或其它窗口下面。Go 版用 `winfocus_windows.go` 处理，
//! Rust 版迁移时曾把这块简化掉（只起进程、不管窗口），这里按同样思路用 user32 FFI 补回：
//! Alt 键解锁 + TOPMOST/NOTOPMOST 顶 Z 序 + 附加到当前前台窗口线程的输入队列后
//! SetForegroundWindow + SwitchToThisWindow 兜底；窗口慢启动时轻量重试。
//!
//! 不引入额外 crate：直接对 user32 / kernel32 做 Win32 FFI。

#![allow(non_snake_case)]

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::thread;
use std::time::{Duration, Instant};

type HWND = *mut c_void;
type BOOL = i32;

const GW_OWNER: u32 = 4;
const SW_SHOWNORMAL: i32 = 1;
const SW_SHOW: i32 = 5;
const SW_RESTORE: i32 = 9;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_SHOWWINDOW: u32 = 0x0040;
const VK_MENU: u8 = 0x12;
const KEYEVENTF_KEYUP: u32 = 0x0002;

const HWND_TOPMOST: HWND = -1isize as HWND;
const HWND_NOTOPMOST: HWND = -2isize as HWND;

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

type EnumWindowsProc = unsafe extern "system" fn(HWND, isize) -> BOOL;

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(lp_enum_func: Option<EnumWindowsProc>, l_param: isize) -> BOOL;
    fn IsWindowVisible(hwnd: HWND) -> BOOL;
    fn IsIconic(hwnd: HWND) -> BOOL;
    fn GetWindowThreadProcessId(hwnd: HWND, lpdw_process_id: *mut u32) -> u32;
    fn GetWindow(hwnd: HWND, u_cmd: u32) -> HWND;
    fn GetWindowRect(hwnd: HWND, lp_rect: *mut RECT) -> BOOL;
    fn ShowWindow(hwnd: HWND, n_cmd_show: i32) -> BOOL;
    fn SetWindowPos(
        hwnd: HWND,
        hwnd_insert_after: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        u_flags: u32,
    ) -> BOOL;
    fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    fn BringWindowToTop(hwnd: HWND) -> BOOL;
    fn GetForegroundWindow() -> HWND;
    fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: BOOL) -> BOOL;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra_info: usize);
    fn SetActiveWindow(hwnd: HWND) -> HWND;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn SwitchToThisWindow(hwnd: HWND, f_alt_tab: BOOL);
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

// EnumWindows 回调不能带上下文参数，用线程局部状态传递「目标 PID / 结果列表」。
thread_local! {
    static ENUM_PID: Cell<u32> = const { Cell::new(0) };
    static ENUM_HWNDS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn enum_proc(hwnd: HWND, _l_param: isize) -> BOOL {
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid != ENUM_PID.with(|c| c.get()) {
        return 1;
    }
    if !GetWindow(hwnd, GW_OWNER).is_null() {
        return 1; // 跳过子窗口 / 弹层，只留主窗口
    }
    ENUM_HWNDS.with(|v| v.borrow_mut().push(hwnd as usize));
    1
}

/// 枚举指定进程当前所有可见的顶层主窗口。
fn windows_of_pid(pid: u32) -> Vec<HWND> {
    ENUM_PID.with(|c| c.set(pid));
    ENUM_HWNDS.with(|v| v.borrow_mut().clear());
    unsafe {
        EnumWindows(Some(enum_proc), 0);
    }
    ENUM_HWNDS.with(|v| v.borrow().iter().map(|&h| h as HWND).collect())
}

/// 多个窗口时取面积最大的那个作为主窗口（mpv 偶尔会有隐藏/辅助小窗）。
fn pick_main_window(hwnds: &[HWND]) -> HWND {
    let mut best: HWND = std::ptr::null_mut();
    let mut best_area: i64 = -1;
    for &h in hwnds {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let mut area: i64 = 0;
        if unsafe { GetWindowRect(h, &mut r) } != 0 {
            let w = (r.right - r.left) as i64;
            let hh = (r.bottom - r.top) as i64;
            if w > 0 && hh > 0 {
                area = w * hh;
            }
        }
        if area > best_area {
            best = h;
            best_area = area;
        }
    }
    best
}

fn foreground_pid() -> u32 {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return 0;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid
    }
}

/// 把 hwnd 顶到最前并尝试取得前台焦点（同 Go 版 makeForeground 的步骤）。
fn make_foreground(hwnd: HWND, pid: u32) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    unsafe {
        // 1) 若最小化先还原，再正常显示
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        ShowWindow(hwnd, SW_SHOW);
        ShowWindow(hwnd, SW_SHOWNORMAL);

        // 2) 模拟一次 Alt 键，解除 Windows 的前台锁定
        keybd_event(VK_MENU, 0, 0, 0);
        keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);

        // 3) 置顶再取消置顶，把窗口顶到 Z 序最前
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
        SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);

        // 4) 附加到当前前台窗口线程的输入队列后调用 SetForegroundWindow
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let mut fg_tid: u32 = 0;
        let mut attached = false;
        if !fg.is_null() {
            fg_tid = GetWindowThreadProcessId(fg, std::ptr::null_mut());
            if fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0 {
                attached = true;
            }
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
        SetActiveWindow(hwnd);
        SetFocus(hwnd);
        if attached {
            AttachThreadInput(cur_tid, fg_tid, 0);
        }

        // 5) 仍未抢到前台：SwitchToThisWindow 兜底，再置顶一次
        if foreground_pid() != pid {
            SwitchToThisWindow(hwnd, 1);
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, flags);
            SetWindowPos(hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
            SetForegroundWindow(hwnd);
        }
    }
}

/// 等待 pid 的主窗口出现并把它提到最前；返回是否已取得前台焦点。
fn focus_pid(pid: u32, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    let mut hwnd: HWND = std::ptr::null_mut();
    while Instant::now() < deadline {
        let wins = windows_of_pid(pid);
        if !wins.is_empty() {
            let h = pick_main_window(&wins);
            if !h.is_null() {
                hwnd = h;
                break;
            }
        }
        thread::sleep(Duration::from_millis(120));
    }
    if hwnd.is_null() {
        return false;
    }
    make_foreground(hwnd, pid);
    foreground_pid() == pid
}

/// 后台把 pid 对应的 mpv 窗口提到最前；窗口慢启动时轻量重试（同 Go 版 focusProcessWindowAsync）。
pub fn focus_process_window_async(pid: u32) {
    if pid == 0 {
        return;
    }
    thread::spawn(move || {
        for i in 0..3 {
            let to = if i == 0 {
                Duration::from_secs(10)
            } else {
                Duration::from_secs(4)
            };
            if focus_pid(pid, to) {
                return;
            }
            thread::sleep(Duration::from_millis(250));
        }
    });
}
