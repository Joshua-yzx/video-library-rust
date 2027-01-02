//! Windows 任务栏通知区（系统托盘）图标。
//!
//! 发布版是 GUI 子系统程序，平时没有任何窗口；这里在任务栏托盘放一个应用图标：
//! - 左键单击 / 双击：打开视频库页面
//! - 右键：弹出菜单
//!   - 状态行：已收录 N 部 · 端口 / 正在扫描…
//!   - 打开视频库
//!   - 复制本机访问地址（`--lan` 模式下改为复制局域网访问链接，自带令牌）
//!   - 立即备份数据（生成一份 library 快照到 data/backups，完成后气泡提示）
//!   - 重新扫描全部目录
//!   - 打开数据目录
//!   - 退出视频库（与网页「退出」按钮相同的优雅关闭流程）
//!
//! 不引入额外 crate：直接对 user32 / shell32 / kernel32 做 Win32 FFI，独立线程跑经典隐藏窗口 + 消息循环。
//! 窗口类名带上端口号（`VideoLibraryTrayWindow-<port>`），便于区分/测试不同实例。

#![allow(non_snake_case)]

use crate::library::Library;
use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HICON = *mut c_void;
type HMENU = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HGLOBAL = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;

const WM_NULL: u32 = 0x0000;
const WM_DESTROY: u32 = 0x0002;
const WM_COMMAND: u32 = 0x0111;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_APP: u32 = 0x8000;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;

const NIM_ADD: u32 = 0;
const NIM_MODIFY: u32 = 1;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x01;
const NIF_ICON: u32 = 0x02;
const NIF_TIP: u32 = 0x04;
const NIF_INFO: u32 = 0x10;
const NIIF_INFO: u32 = 0x01;

const MF_STRING: u32 = 0x0000;
const MF_DISABLED: u32 = 0x0002;
const MF_GRAYED: u32 = 0x0001;
const MF_SEPARATOR: u32 = 0x0800;
const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_BOTTOMALIGN: u32 = 0x0020;
const TPM_RETURNCMD: u32 = 0x0100;

const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0;
const SM_CXSMICON: i32 = 49;
const SM_CYSMICON: i32 = 50;

const CF_UNICODETEXT: u32 = 13;
const GMEM_MOVEABLE: u32 = 0x0002;

const ID_OPEN: u32 = 1;
const ID_QUIT: u32 = 2;
const ID_COPY: u32 = 3;
const ID_BACKUP: u32 = 4;
const ID_RESCAN: u32 = 5;
const ID_DATA: u32 = 6;
const ID_STATUS: u32 = 100;
/// 托盘回调消息（lParam 低 16 位为鼠标事件）
const TRAY_CALLBACK: u32 = WM_APP + 1;

struct TrayCtx {
    lib: Arc<Library>,
    lan_url: Option<String>,
    port: u16,
}

static CTX: OnceLock<TrayCtx> = OnceLock::new();
/// 托盘隐藏窗口句柄 / 图标句柄 / TaskbarCreated 消息号
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_HICON: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

#[repr(C)]
#[derive(Clone, Copy)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cb_size: u32,
    hwnd: HWND,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: HICON,
    sz_tip: [u16; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [u16; 256],
    u_version: u32,
    sz_info_title: [u16; 64],
    dw_info_flags: u32,
    guid_item: GUID,
    h_balloon_icon: HICON,
}

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
    time: u32,
    pt: POINT,
    l_private: u32,
}

type WndProcFn = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

#[repr(C)]
struct WNDCLASSEXW {
    cb_size: u32,
    style: u32,
    lpfn_wndproc: Option<WndProcFn>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: HCURSOR,
    hbr_background: HBRUSH,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: HICON,
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *mut NOTIFYICONDATAW) -> BOOL;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const u16,
        lp_window_name: *const u16,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: HWND,
        h_menu: HMENU,
        h_instance: HINSTANCE,
        lp_param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetMessageW(lp_msg: *mut MSG, hwnd: HWND, w_msg_filter_min: u32, w_msg_filter_max: u32) -> BOOL;
    fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
    fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
    fn PostQuitMessage(n_exit_code: i32);
    fn LoadImageW(
        h_inst: HINSTANCE,
        name: *const u16,
        r#type: u32,
        cx: i32,
        cy: i32,
        fu_load: u32,
    ) -> *mut c_void;
    fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const u16) -> HICON;
    fn GetSystemMetrics(n_index: i32) -> i32;
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(h_menu: HMENU, u_flags: u32, u_id_new_item: usize, lp_new_item: *const u16) -> BOOL;
    fn SetMenuDefaultItem(h_menu: HMENU, u_item: u32, f_by_pos: u32) -> BOOL;
    fn TrackPopupMenu(
        h_menu: HMENU,
        u_flags: u32,
        x: i32,
        y: i32,
        n_reserved: i32,
        h_wnd: HWND,
        prc_rect: *const c_void,
    ) -> u32;
    fn DestroyMenu(h_menu: HMENU) -> BOOL;
    fn SetForegroundWindow(h_wnd: HWND) -> BOOL;
    fn GetCursorPos(lp_point: *mut POINT) -> BOOL;
    fn RegisterWindowMessageW(lp_string: *const u16) -> u32;
    fn PostMessageW(h_wnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> BOOL;
    fn OpenClipboard(h_wnd: HWND) -> BOOL;
    fn EmptyClipboard() -> BOOL;
    fn SetClipboardData(u_format: u32, h_mem: HGLOBAL) -> HGLOBAL;
    fn CloseClipboard() -> BOOL;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> HINSTANCE;
    fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> HGLOBAL;
    fn GlobalLock(h_mem: HGLOBAL) -> *mut c_void;
    fn GlobalUnlock(h_mem: HGLOBAL) -> BOOL;
    fn GlobalFree(h_mem: HGLOBAL) -> HGLOBAL;
}

const TRAY_UID: u32 = 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_tip(dst: &mut [u16; 128], s: &str) {
    for (i, c) in s.encode_utf16().take(127).enumerate() {
        dst[i] = c;
    }
}

/// 启动托盘图标线程（监听端口成功后调用；`--no-tray` 时不调用）。
/// `lan_url`：`--lan` 模式下的局域网带令牌链接，用于菜单「复制局域网访问链接」。
pub fn start(port: u16, lib: Arc<Library>, lan_url: Option<String>) {
    let _ = CTX.set(TrayCtx { lib, lan_url, port });
    let _ = std::thread::Builder::new()
        .name("tray-icon".into())
        .spawn(move || unsafe {
            run_tray(port);
        });
}

unsafe fn run_tray(port: u16) {
    let h_instance = GetModuleHandleW(std::ptr::null());
    let class_name = wide(&format!("VideoLibraryTrayWindow-{}", port));
    let window_title = wide("视频库");

    let wc = WNDCLASSEXW {
        cb_size: size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfn_wndproc: Some(wnd_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance,
        h_icon: std::ptr::null_mut(),
        h_cursor: std::ptr::null_mut(),
        hbr_background: std::ptr::null_mut(),
        lpsz_menu_name: std::ptr::null(),
        lpsz_class_name: class_name.as_ptr(),
        h_icon_sm: std::ptr::null_mut(),
    };
    RegisterClassExW(&wc);

    // 隐藏的顶层窗口（不显示），仅用于接收托盘回调与菜单消息
    let hwnd = CreateWindowExW(
        0,
        class_name.as_ptr(),
        window_title.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        h_instance,
        std::ptr::null_mut(),
    );
    if hwnd.is_null() {
        return;
    }
    TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);

    TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::SeqCst);

    add_icon(hwnd);

    let mut msg: MSG = std::mem::zeroed();
    loop {
        let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
        if r <= 0 {
            break;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    remove_icon(hwnd);
}

unsafe fn load_tray_icon() -> HICON {
    let h_instance = GetModuleHandleW(std::ptr::null());
    // 资源 ID 1 = exe 里嵌入的应用图标（RT_GROUP_ICON），按托盘小图标尺寸加载
    let res_id = 1usize as *const u16;
    let mut hicon = LoadImageW(
        h_instance,
        res_id,
        IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON),
        LR_DEFAULTCOLOR,
    ) as HICON;
    if hicon.is_null() {
        hicon = LoadIconW(h_instance, res_id);
    }
    if !hicon.is_null() {
        TRAY_HICON.store(hicon as isize, Ordering::SeqCst);
    }
    hicon
}

unsafe fn add_icon(hwnd: HWND) {
    let mut hicon = TRAY_HICON.load(Ordering::SeqCst) as HICON;
    if hicon.is_null() {
        hicon = load_tray_icon();
    }
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = TRAY_UID;
    nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.u_callback_message = TRAY_CALLBACK;
    nid.h_icon = hicon;
    copy_tip(&mut nid.sz_tip, "视频库 · 左键打开页面，右键菜单");
    Shell_NotifyIconW(NIM_ADD, &mut nid);
}

unsafe fn remove_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = TRAY_UID;
    Shell_NotifyIconW(NIM_DELETE, &mut nid);
}

/// 托盘气泡通知（操作结果反馈：已复制链接 / 备份完成 / 开始扫描…）
unsafe fn balloon(hwnd: HWND, title: &str, body: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cb_size = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hwnd = hwnd;
    nid.u_id = TRAY_UID;
    nid.u_flags = NIF_INFO;
    for (i, c) in title.encode_utf16().take(63).enumerate() {
        nid.sz_info_title[i] = c;
    }
    for (i, c) in body.encode_utf16().take(255).enumerate() {
        nid.sz_info[i] = c;
    }
    nid.dw_info_flags = NIIF_INFO;
    Shell_NotifyIconW(NIM_MODIFY, &mut nid);
}

/// 把文本写入系统剪贴板（CF_UNICODETEXT）。
unsafe fn set_clipboard_text(hwnd: HWND, text: &str) -> bool {
    let buf: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = buf.len() * 2;
    if OpenClipboard(hwnd) == 0 {
        return false;
    }
    let _ = EmptyClipboard();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
    if hmem.is_null() {
        CloseClipboard();
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u16;
    if ptr.is_null() {
        GlobalFree(hmem);
        CloseClipboard();
        return false;
    }
    std::ptr::copy_nonoverlapping(buf.as_ptr(), ptr, buf.len());
    GlobalUnlock(hmem);
    let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
    CloseClipboard();
    if !ok {
        GlobalFree(hmem);
    }
    ok
}

fn open_page() {
    if let Some(ctx) = CTX.get() {
        crate::open_browser(&format!("http://127.0.0.1:{}/", ctx.port));
    }
}

/// 托盘菜单项 / WM_COMMAND 统一处理。
unsafe fn handle_command(id: u32, hwnd: HWND) {
    let Some(ctx) = CTX.get() else { return };
    match id {
        ID_OPEN => open_page(),
        ID_COPY => {
            let (url, what) = match &ctx.lan_url {
                Some(u) => (u.clone(), "已复制局域网访问链接（含访问令牌）"),
                None => (format!("http://127.0.0.1:{}/", ctx.port), "已复制本机访问地址"),
            };
            if set_clipboard_text(hwnd, &url) {
                balloon(hwnd, "视频库", what);
            } else {
                balloon(hwnd, "视频库", "复制到剪贴板失败，请重试");
            }
        }
        ID_BACKUP => {
            // 快照要压缩全库 JSON（约 1 秒），放后台线程，避免卡住菜单
            let lib = ctx.lib.clone();
            let hwnd_val = hwnd as isize;
            std::thread::spawn(move || unsafe {
                let hwnd = hwnd_val as HWND;
                match lib.create_backup("manual", "托盘手动备份") {
                    Ok(info) => balloon(
                        hwnd,
                        "视频库 · 备份完成",
                        &format!(
                            "已保存快照 {}\n共 {} 条视频 · {:.1} MB\n（可在网页「备份」中恢复）",
                            info.name,
                            info.total,
                            info.bytes as f64 / 1048576.0
                        ),
                    ),
                    Err(e) => balloon(hwnd, "视频库 · 备份失败", &e),
                }
            });
        }
        ID_RESCAN => match ctx.lib.rescan("") {
            Ok(()) => balloon(hwnd, "视频库", "已开始重新扫描全部目录，完成后页面自动刷新"),
            Err(e) => balloon(hwnd, "视频库", &format!("扫描失败：{}", e)),
        },
        ID_DATA => {
            let _ = std::process::Command::new("explorer.exe").arg(&ctx.lib.data_dir).spawn();
        }
        ID_QUIT => {
            // 与网页「退出」按钮一致：先移除托盘图标，再触发优雅关闭；1.5 秒后兜底强退
            remove_icon(hwnd);
            crate::signal_shutdown();
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_millis(1500));
                std::process::exit(0);
            });
            PostQuitMessage(0);
        }
        _ => {}
    }
}

unsafe fn show_menu(hwnd: HWND) {
    let Some(ctx) = CTX.get() else { return };
    let hmenu = CreatePopupMenu();
    if hmenu.is_null() {
        return;
    }

    // 状态行：已收录数量 + 是否正在扫描
    let (count, scanning) = {
        let st = ctx.lib.store.mu.read().unwrap();
        (st.videos.len(), ctx.lib.scanning_count())
    };
    let status = if scanning > 0 {
        format!("已收录 {} 部 · 正在扫描…", count)
    } else {
        format!("已收录 {} 部 · 端口 {}", count, ctx.port)
    };
    let copy_label = if ctx.lan_url.is_some() {
        "复制局域网访问链接"
    } else {
        "复制本机访问地址"
    };

    let w_status = wide(&status);
    let w_open = wide("打开视频库");
    let w_copy = wide(copy_label);
    let w_backup = wide("立即备份数据");
    let w_rescan = wide("重新扫描全部目录");
    let w_data = wide("打开数据目录");
    let w_quit = wide("退出视频库");

    AppendMenuW(hmenu, MF_STRING | MF_DISABLED | MF_GRAYED, ID_STATUS as usize, w_status.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_OPEN as usize, w_open.as_ptr());
    AppendMenuW(hmenu, MF_STRING, ID_COPY as usize, w_copy.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_BACKUP as usize, w_backup.as_ptr());
    AppendMenuW(hmenu, MF_STRING, ID_RESCAN as usize, w_rescan.as_ptr());
    AppendMenuW(hmenu, MF_STRING, ID_DATA as usize, w_data.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_QUIT as usize, w_quit.as_ptr());
    SetMenuDefaultItem(hmenu, ID_OPEN, 0);

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    // 托盘菜单的经典处理：先置前台，菜单消失后再发一次 WM_NULL，确保点击别处能正常收起
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        hmenu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(hmenu);
    if cmd != 0 {
        handle_command(cmd, hwnd);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        TRAY_CALLBACK => {
            let ev = (l_param & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => open_page(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            let id = (w_param & 0xFFFF) as u32;
            handle_command(id, hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => {
            let tc = TASKBAR_CREATED.load(Ordering::SeqCst);
            if tc != 0 && msg == tc {
                // 资源管理器重启后托盘图标会消失，重新添加
                add_icon(hwnd);
                return 0;
            }
            DefWindowProcW(hwnd, msg, w_param, l_param)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_struct_layout_sizes() {
        // 与 Windows SDK（x64）保持一致，cbSize 不对 Shell_NotifyIcon 会直接失败
        assert_eq!(size_of::<NOTIFYICONDATAW>(), 976);
        assert_eq!(size_of::<WNDCLASSEXW>(), 80);
        assert_eq!(size_of::<MSG>(), 48);
    }
}
