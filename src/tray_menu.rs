//! 托盘右键菜单的自绘弹出层（替代系统原生 TrackPopupMenu，界面更现代）。
//!
//! 做法：无边框分层窗口（WS_POPUP + WS_EX_LAYERED）+ 逐像素 32bpp 预乘画布 + UpdateLayeredWindow。
//! - 卡片：圆角、柔和投影、上下渐变、细描边（跟随系统深浅色 AppsUseLightTheme）
//! - 头部：应用迷你 Logo + 标题「视频库」+ 副标题（已收录数量 / 扫描状态）
//! - 列表项：自绘矢量图标（播放 / 复制 / 备份 / 重扫 / 文件夹 / 电源）+ 文字，悬停圆角高亮
//! - 文字：GDI 灰度抗锯齿渲染成覆盖率遮罩，再按配色合成（中文清晰）
//! - 交互：鼠标悬停 / 点击选择 / 点空白关闭 / Esc 关闭 / ↑↓ 选择 + Enter 确认
//!
//! 不引入新 crate：Win32 FFI 全部手写。设置环境变量 `VL_TRAY_MENU_DUMP=<路径>` 时，
//! 不弹窗，只把菜单画布导出为原始 RGBA 文件，便于离线检查视觉效果（调样式用）。

#![allow(non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::size_of;

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HDC = *mut c_void;
type HBITMAP = *mut c_void;
type HFONT = *mut c_void;
type HGDIOBJ = *mut c_void;
type HMONITOR = *mut c_void;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type BOOL = i32;
type HKEY = isize;

const WM_DESTROY: u32 = 0x0002;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_KEYDOWN: u32 = 0x0100;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_LAYERED: u32 = 0x0008_0000;

const SW_SHOWNA: i32 = 8;
const ULW_ALPHA: u32 = 2;
const DIB_RGB_COLORS: u32 = 0;
const TRANSPARENT: i32 = 1;
const DT_LEFT: u32 = 0x0000;
const DT_SINGLELINE: u32 = 0x0020;
const DT_NOPREFIX: u32 = 0x0800;
const ANTIALIASED_QUALITY: u32 = 4;
const DEFAULT_CHARSET: u32 = 1;
const OUT_DEFAULT_PRECIS: u32 = 0;
const CLIP_DEFAULT_PRECIS: u32 = 0;
const DEFAULT_PITCH: u32 = 0;
const LOGPIXELSX: i32 = 88;
const MONITOR_DEFAULTTONEAREST: u32 = 2;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_UP: usize = 0x26;
const VK_DOWN: usize = 0x28;
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as i32 as isize;

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct SIZE {
    cx: i32,
    cy: i32,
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

#[repr(C)]
struct MONITORINFO {
    cb_size: u32,
    rc_monitor: RECT,
    rc_work: RECT,
    dw_flags: u32,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels_per_meter: i32,
    bi_y_pels_per_meter: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct BITMAPINFO {
    bmi_header: BITMAPINFOHEADER,
    bmi_colors: [u32; 1],
}

#[repr(C)]
struct BLENDFUNCTION {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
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
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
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
        h_menu: *mut c_void,
        h_instance: HINSTANCE,
        lp_param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetMessageW(lp_msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> BOOL;
    fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
    fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
    fn DestroyWindow(hwnd: HWND) -> BOOL;
    fn ShowWindow(hwnd: HWND, cmd: i32) -> BOOL;
    fn UpdateLayeredWindow(
        hwnd: HWND,
        hdc_dst: HDC,
        ppt_dst: *const POINT,
        psize: *const SIZE,
        hdc_src: HDC,
        ppt_src: *const POINT,
        cr_key: u32,
        pblend: *const BLENDFUNCTION,
        dw_flags: u32,
    ) -> BOOL;
    fn SetForegroundWindow(hwnd: HWND) -> BOOL;
    fn SetFocus(hwnd: HWND) -> HWND;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn ReleaseCapture() -> BOOL;
    fn GetCursorPos(pt: *mut POINT) -> BOOL;
    fn MonitorFromPoint(pt: POINT, flags: u32) -> HMONITOR;
    fn GetMonitorInfoW(hmon: HMONITOR, lpmi: *mut MONITORINFO) -> BOOL;
    fn GetDC(hwnd: HWND) -> HDC;
    fn ReleaseDC(hwnd: HWND, hdc: HDC) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: u32,
        ppv_bits: *mut *mut c_void,
        h_section: *mut c_void,
        offset: u32,
    ) -> HBITMAP;
    fn SelectObject(hdc: HDC, obj: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(obj: HGDIOBJ) -> BOOL;
    fn CreateFontW(
        c_height: i32,
        c_width: i32,
        c_escapement: i32,
        c_orientation: i32,
        c_weight: u32,
        b_italic: u32,
        b_underline: u32,
        b_strike_out: u32,
        i_char_set: u32,
        i_out_precision: u32,
        i_clip_precision: u32,
        i_quality: u32,
        i_pitch_and_family: u32,
        psz_face_name: *const u16,
    ) -> HFONT;
    fn SetTextColor(hdc: HDC, color: u32) -> u32;
    fn SetBkMode(hdc: HDC, mode: i32) -> i32;
    fn DrawTextW(hdc: HDC, text: *const u16, cch: i32, rc: *mut RECT, format: u32) -> i32;
    fn GetTextExtentPoint32W(hdc: HDC, text: *const u16, c: i32, size: *mut SIZE) -> BOOL;
    fn GetDeviceCaps(hdc: HDC, index: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        hkey: HKEY,
        lp_sub_key: *const u16,
        lp_value: *const u16,
        dw_flags: u32,
        pdw_type: *mut u32,
        pv_data: *mut c_void,
        pcb_data: *mut u32,
    ) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}


// ---------------------------------------------------------------------------
// 对外数据模型
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum MenuIcon {
    Play,
    Copy,
    Backup,
    Scan,
    Folder,
    Power,
}

pub struct MenuItem {
    pub id: u32,
    pub label: String,
    pub icon: MenuIcon,
    /// 危险项（退出）：悬停高亮用红色系
    pub danger: bool,
}

pub enum MenuRow {
    Header { title: String, subtitle: String },
    Item(MenuItem),
    Divider,
}

// ---------------------------------------------------------------------------
// 配色
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Rgba {
    r: f32,
    g: f32,
    b: f32,
}

impl Rgba {
    const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0 }
    }
    const fn arr(self) -> [f32; 3] {
        [self.r, self.g, self.b]
    }
}

struct Theme {
    bg_top: [f32; 3],
    bg_bottom: [f32; 3],
    border: [f32; 3],
    border_alpha: f32,
    text: [f32; 3],
    muted: [f32; 3],
    icon: [f32; 3],
    accent: [f32; 3],
    accent_hover: f32,
    danger: [f32; 3],
    danger_hover: f32,
    danger_icon: [f32; 3],
    divider: [f32; 3],
    divider_alpha: f32,
    shadow: f32,
    title: [f32; 3],
}

fn theme(light: bool) -> Theme {
    if light {
        Theme {
            bg_top: [1.0, 1.0, 1.0],
            bg_bottom: [0.972, 0.976, 0.984],
            border: [0.0, 0.0, 0.0],
            border_alpha: 0.10,
            text: Rgba::rgb(27, 29, 34).arr(),
            muted: Rgba::rgb(108, 114, 126).arr(),
            icon: Rgba::rgb(88, 95, 108).arr(),
            accent: Rgba::rgb(255, 122, 77).arr(),
            accent_hover: 0.13,
            danger: Rgba::rgb(221, 60, 68).arr(),
            danger_hover: 0.10,
            danger_icon: Rgba::rgb(226, 72, 80).arr(),
            divider: [0.0, 0.0, 0.0],
            divider_alpha: 0.075,
            shadow: 0.22,
            title: Rgba::rgb(24, 26, 31).arr(),
        }
    } else {
        Theme {
            bg_top: Rgba::rgb(36, 38, 45).arr(),
            bg_bottom: Rgba::rgb(27, 29, 35).arr(),
            border: [1.0, 1.0, 1.0],
            border_alpha: 0.10,
            text: Rgba::rgb(242, 243, 246).arr(),
            muted: Rgba::rgb(154, 161, 174).arr(),
            icon: Rgba::rgb(186, 192, 203).arr(),
            accent: Rgba::rgb(255, 138, 92).arr(),
            accent_hover: 0.20,
            danger: Rgba::rgb(255, 122, 133).arr(),
            danger_hover: 0.15,
            danger_icon: Rgba::rgb(255, 130, 140).arr(),
            divider: [1.0, 1.0, 1.0],
            divider_alpha: 0.08,
            shadow: 0.55,
            title: Rgba::rgb(246, 247, 249).arr(),
        }
    }
}

// ---------------------------------------------------------------------------
// 文字遮罩（GDI 渲染灰度覆盖率）
// ---------------------------------------------------------------------------

struct TextSprite {
    cov: Vec<u8>,
    w: i32,
    h: i32,
}

struct FontInfo {
    font: HFONT,
    line_h: i32,
}

unsafe fn make_font(px: i32, weight: u32) -> FontInfo {
    let face = wide("Microsoft YaHei UI");
    let line_h = (px as f32 * 1.42).round() as i32 + 2;
    let font = CreateFontW(
        -px,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        DEFAULT_PITCH,
        face.as_ptr(),
    );
    FontInfo { font, line_h }
}

unsafe fn measure_text(font: &FontInfo, text: &str) -> i32 {
    let hdc = CreateCompatibleDC(std::ptr::null_mut());
    let old = SelectObject(hdc, font.font);
    let wt = wide(text);
    let mut sz = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(hdc, wt.as_ptr(), (wt.len() - 1) as i32, &mut sz);
    SelectObject(hdc, old);
    DeleteDC(hdc);
    sz.cx.max(1)
}

/// 把文字渲染成白字黑底的灰度遮罩（每像素覆盖率 0-255）。
unsafe fn render_text(font: &FontInfo, text: &str) -> TextSprite {
    let tw = measure_text(font, text);
    let w = tw + 2;
    let h = font.line_h;
    let mut bmi = BITMAPINFO {
        bmi_header: BITMAPINFOHEADER {
            bi_size: size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: w,
            bi_height: -h, // 自上而下
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0],
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let hdc = CreateCompatibleDC(std::ptr::null_mut());
    let hbmp = CreateDIBSection(hdc, &mut bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if hbmp.is_null() || bits.is_null() {
        DeleteDC(hdc);
        return TextSprite { cov: vec![0; (w.max(1) * h.max(1)) as usize], w: w.max(1), h: h.max(1) };
    }
    let old_bmp = SelectObject(hdc, hbmp);
    let old_font = SelectObject(hdc, font.font);
    let _ = SetBkMode(hdc, TRANSPARENT);
    SetTextColor(hdc, 0x00FF_FFFF);
    let wt = wide(text);
    let mut rc = RECT { left: 1, top: 0, right: w - 1, bottom: h };
    DrawTextW(hdc, wt.as_ptr(), (wt.len() - 1) as i32, &mut rc, DT_LEFT | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(hdc, old_font);
    SelectObject(hdc, old_bmp);
    let mut cov = vec![0u8; (w * h) as usize];
    let data = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
    for i in 0..(w * h) as usize {
        let g = data[i * 4 + 1].max(data[i * 4 + 2]).max(data[i * 4]);
        cov[i] = g;
    }
    DeleteObject(hbmp);
    DeleteDC(hdc);
    TextSprite { cov, w, h }
}

// ---------------------------------------------------------------------------
// 画布（预乘 RGBA，f32）
// ---------------------------------------------------------------------------

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![0.0; w * h * 4] }
    }

    #[inline]
    fn over(&mut self, x: i32, y: i32, c: [f32; 3], a: f32) {
        if a <= 0.0 || x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let a = a.min(1.0);
        let i = ((y as usize) * self.w + x as usize) * 4;
        let inv = 1.0 - a;
        self.px[i] = c[0] * a + self.px[i] * inv;
        self.px[i + 1] = c[1] * a + self.px[i + 1] * inv;
        self.px[i + 2] = c[2] * a + self.px[i + 2] * inv;
        self.px[i + 3] = a + self.px[i + 3] * inv;
    }

    /// 用 SDF 填充形状：sdf 返回有符号距离（像素，内部为负）。
    fn fill_sdf<F, C>(&mut self, bx0: f32, by0: f32, bx1: f32, by1: f32, sdf: F, alpha: f32, color: C)
    where
        F: Fn(f32, f32) -> f32,
        C: Fn(f32, f32) -> [f32; 3],
    {
        let x0 = (bx0.floor() as i32).max(0);
        let y0 = (by0.floor() as i32).max(0);
        let x1 = (bx1.ceil() as i32).min(self.w as i32 - 1);
        let y1 = (by1.ceil() as i32).min(self.h as i32 - 1);
        for y in y0..=y1 {
            let fy = y as f32 + 0.5;
            for x in x0..=x1 {
                let fx = x as f32 + 0.5;
                let d = sdf(fx, fy);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let c = color(fx, fy);
                    self.over(x, y, c, alpha * cov);
                }
            }
        }
    }

    fn fill_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: [f32; 3], a: f32) {
        let ix0 = x0.floor() as i32 - 1;
        let iy0 = y0.floor() as i32 - 1;
        let ix1 = x1.ceil() as i32 + 1;
        let iy1 = y1.ceil() as i32 + 1;
        for y in iy0.max(0)..=iy1.min(self.h as i32 - 1) {
            let cy = ((y as f32 + 0.5 + 0.5).min(y1) - (y as f32 + 0.5 - 0.5).max(y0)).clamp(0.0, 1.0);
            if cy <= 0.0 {
                continue;
            }
            for x in ix0.max(0)..=ix1.min(self.w as i32 - 1) {
                let cx = ((x as f32 + 0.5 + 0.5).min(x1) - (x as f32 + 0.5 - 0.5).max(x0)).clamp(0.0, 1.0);
                if cx <= 0.0 {
                    continue;
                }
                self.over(x, y, c, a * cx * cy);
            }
        }
    }

    fn draw_sprite(&mut self, sp: &TextSprite, x: i32, y: i32, c: [f32; 3], alpha: f32) {
        for sy in 0..sp.h {
            for sx in 0..sp.w {
                let cov = sp.cov[(sy * sp.w + sx) as usize];
                if cov == 0 {
                    continue;
                }
                self.over(x + sx, y + sy, c, alpha * (cov as f32 / 255.0));
            }
        }
    }
}

#[inline]
fn rrect_sdf(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hx - r);
    let qy = (y - cy).abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// 凸多边形（顺时针，屏幕坐标 y 向下）圆角 SDF。
fn poly_sdf(x: f32, y: f32, pts: &[(f32, f32)], r: f32) -> f32 {
    let n = pts.len();
    let cx = pts.iter().map(|p| p.0).sum::<f32>() / n as f32;
    let cy = pts.iter().map(|p| p.1).sum::<f32>() / n as f32;
    let mut d = f32::MIN;
    for i in 0..n {
        let (x0, y0) = pts[i];
        let (x1, y1) = pts[(i + 1) % n];
        let mut nx = y1 - y0;
        let mut ny = -(x1 - x0);
        let len = (nx * nx + ny * ny).sqrt().max(1e-6);
        nx /= len;
        ny /= len;
        // 法线朝外（远离质心）
        if (cx - x0) * nx + (cy - y0) * ny > 0.0 {
            nx = -nx;
            ny = -ny;
        }
        let dist = (x - x0) * nx + (y - y0) * ny;
        if dist > d {
            d = dist;
        }
    }
    d - r
}

// ---------- 矢量图标（在给定中心绘制，size 为图标边长） ----------

fn icon_play(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    let s = size;
    let pts = [
        (cx - 0.27 * s, cy - 0.40 * s),
        (cx + 0.38 * s, cy),
        (cx - 0.27 * s, cy + 0.40 * s),
    ];
    c.fill_sdf(cx - 0.6 * s, cy - 0.6 * s, cx + 0.6 * s, cy + 0.6 * s, |x, y| poly_sdf(x, y, &pts, 0.10 * s), a, |_, _| col);
}

fn icon_copy(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    let s = size;
    let hx = 0.285 * s;
    let hy = 0.335 * s;
    let r = 0.11 * s;
    // 后面一张（半透明）
    let (bx, by) = (cx - 0.11 * s, cy - 0.11 * s);
    c.fill_sdf(bx - hx - 1.0, by - hy - 1.0, bx + hx + 1.0, by + hy + 1.0, |x, y| rrect_sdf(x, y, bx, by, hx, hy, r), a * 0.42, |_, _| col);
    // 前面一张（实色，稍微留出间隙体现层次）
    let (fx, fy) = (cx + 0.12 * s, cy + 0.12 * s);
    c.fill_sdf(fx - hx - 1.0, fy - hy - 1.0, fx + hx + 1.0, fy + hy + 1.0, |x, y| rrect_sdf(x, y, fx, fy, hx, hy, r), a, |_, _| col);
}

fn icon_backup(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    let s = size;
    // 档案盒：盖子 + 盒身
    c.fill_sdf(cx - 0.5 * s, cy - 0.5 * s, cx + 0.5 * s, cy + 0.05 * s, |x, y| rrect_sdf(x, y, cx, cy - 0.34 * s, 0.40 * s, 0.10 * s, 0.055 * s), a, |_, _| col);
    c.fill_sdf(cx - 0.5 * s, cy - 0.1 * s, cx + 0.5 * s, cy + 0.5 * s, |x, y| rrect_sdf(x, y, cx, cy + 0.115 * s, 0.335 * s, 0.265 * s, 0.085 * s), a, |_, _| col);
}

fn icon_scan(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    // 顺时针刷新箭头：圆弧从右上方开始，经右、下、左绕到顶部；箭头在顶部指向右
    let s = size;
    let r_big = 0.315 * s;
    let thi = 0.145 * s;
    let a0: f32 = -32.0f32.to_radians(); // 起点（右上）
    let span: f32 = 288.0f32.to_radians(); // 顺时针跨度，终点在顶部偏左
    c.fill_sdf(cx - 0.6 * s, cy - 0.6 * s, cx + 0.6 * s, cy + 0.6 * s, |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        let d = (dx * dx + dy * dy).sqrt();
        let ring = (d - r_big + thi * 0.5).abs() - thi * 0.5;
        let mut ang = dy.atan2(dx);
        let mut t = ang - a0;
        if t < 0.0 {
            t += std::f32::consts::TAU;
        }
        ang = 0.0;
        let _ = ang;
        if t > span {
            let d_ang = ((t - span).min(std::f32::consts::TAU - t)) * d;
            ring.max(d_ang * 0.8)
        } else {
            let d_edge = t.min(span - t) * d;
            ring.max(-(d_edge + 0.35))
        }
    }, a, |_, _| col);
    // 箭头：位于圆弧终点（顶部），沿顺时针切线指向右
    let ang = a0 + span;
    let rmid = r_big - thi * 0.5;
    let bx = cx + rmid * ang.cos();
    let by = cy + rmid * ang.sin();
    let tx = -ang.sin();
    let ty = ang.cos();
    let rx = ang.cos();
    let ry = ang.sin();
    let tip = (bx + tx * 0.30 * s, by + ty * 0.30 * s);
    let p1 = (bx - tx * 0.10 * s + rx * 0.24 * s, by - ty * 0.10 * s + ry * 0.24 * s);
    let p2 = (bx - tx * 0.10 * s - rx * 0.24 * s, by - ty * 0.10 * s - ry * 0.24 * s);
    let pts = [tip, p1, p2];
    c.fill_sdf(cx - 0.6 * s, cy - 0.6 * s, cx + 0.6 * s, cy + 0.6 * s, |x, y| poly_sdf(x, y, &pts, 0.025 * s), a, |_, _| col);
}

fn icon_folder(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    let s = size;
    c.fill_sdf(cx - 0.55 * s, cy - 0.5 * s, cx + 0.55 * s, cy + 0.5 * s, |x, y| {
        let tab = rrect_sdf(x, y, cx - 0.155 * s, cy - 0.28 * s, 0.245 * s, 0.13 * s, 0.055 * s);
        let body = rrect_sdf(x, y, cx, cy + 0.075 * s, 0.40 * s, 0.285 * s, 0.085 * s);
        tab.min(body)
    }, a, |_, _| col);
}

fn icon_power(c: &mut Canvas, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    // 开口圆环（缺口朝上）+ 竖条
    let s = size;
    let r_big = 0.325 * s;
    let thi = 0.155 * s;
    let gap_half = 0.62f32; // 弧度，半缺口
    c.fill_sdf(cx - 0.55 * s, cy - 0.55 * s, cx + 0.55 * s, cy + 0.55 * s, |x, y| {
        let dx = x - cx;
        let dy = y - cy;
        let d = (dx * dx + dy * dy).sqrt();
        let ring = (d - r_big + thi * 0.5).abs() - thi * 0.5;
        // 缺口在正上方（角度 -90°）
        let ang = dy.atan2(dx); // -π..π
        let top = -std::f32::consts::FRAC_PI_2;
        let mut da = ang - top;
        if da > std::f32::consts::PI {
            da -= std::f32::consts::TAU;
        }
        if da < -std::f32::consts::PI {
            da += std::f32::consts::TAU;
        }
        if da.abs() < gap_half {
            let d_edge = (gap_half - da.abs()) * d; // 距缺口边缘的像素距离
            ring.max(d_edge * 0.9 - 0.3)
        } else {
            ring
        }
    }, a, |_, _| col);
    // 竖条
    c.fill_sdf(cx - 0.2 * s, cy - 0.52 * s, cx + 0.2 * s, cy + 0.25 * s, |x, y| rrect_sdf(x, y, cx, cy - 0.155 * s, 0.085 * s, 0.325 * s, 0.085 * s), a, |_, _| col);
}

fn draw_icon(c: &mut Canvas, icon: MenuIcon, cx: f32, cy: f32, size: f32, col: [f32; 3], a: f32) {
    match icon {
        MenuIcon::Play => icon_play(c, cx, cy, size, col, a),
        MenuIcon::Copy => icon_copy(c, cx, cy, size, col, a),
        MenuIcon::Backup => icon_backup(c, cx, cy, size, col, a),
        MenuIcon::Scan => icon_scan(c, cx, cy, size, col, a),
        MenuIcon::Folder => icon_folder(c, cx, cy, size, col, a),
        MenuIcon::Power => icon_power(c, cx, cy, size, col, a),
    }
}

// ---------------------------------------------------------------------------
// 布局
// ---------------------------------------------------------------------------

struct PlacedItem {
    id: u32,
    icon: MenuIcon,
    danger: bool,
    rx: f32,
    ry: f32,
    rw: f32,
    rh: f32,
    sprite: TextSprite,
    tx: i32,
    ty: i32,
}

struct Layout {
    scale: f32,
    canvas_w: usize,
    canvas_h: usize,
    margin: f32,
    card_x: f32,
    card_y: f32,
    card_w: f32,
    card_h: f32,
    radius: f32,
    header_title: TextSprite,
    header_sub: TextSprite,
    ht_pos: (i32, i32),
    hs_pos: (i32, i32),
    logo: (f32, f32, f32), // cx, cy, size
    items: Vec<PlacedItem>,
    dividers: Vec<f32>, // y
    divider_x0: f32,
    divider_x1: f32,
}

struct MenuState {
    hwnd: usize,
    theme_is_light: bool,
    layout: Layout,
    hovered: Option<usize>,
    font_item: FontInfo,
    font_title: FontInfo,
    font_sub: FontInfo,
    had_focus: bool,
}

thread_local! {
    static STATE: RefCell<Option<MenuState>> = const { RefCell::new(None) };
    static DONE: std::cell::Cell<Option<Option<u32>>> = const { std::cell::Cell::new(None) };
}

fn build_layout(rows: &[MenuRow], dpi: i32) -> (Layout, FontInfo, FontInfo, FontInfo) {
    let scale = (dpi.max(72) as f32) / 96.0;
    let item_px = (13.5 * scale).round() as i32;
    let title_px = (14.0 * scale).round() as i32;
    let sub_px = (11.8 * scale).round() as i32;
    unsafe {
        let font_item = make_font(item_px, 400);
        let font_title = make_font(title_px, 600);
        let font_sub = make_font(sub_px, 400);

        let item_h = 35.0 * scale;
        let item_gap = 2.0 * scale;
        let item_inset = 6.0 * scale;
        let item_radius = 8.0 * scale;
        let icon_cx_off = 23.0 * scale;
        let icon_size = 16.5 * scale;
        let text_left_off = 43.0 * scale;
        let right_pad = 18.0 * scale;
        let header_h = 58.0 * scale;
        let logo_size = 28.0 * scale;
        let logo_left = 14.0 * scale;
        let logo_cy = header_h * 0.5;
        let head_text_x = logo_left + logo_size + 10.0 * scale;
        let divider_gap = 4.0 * scale;

        // 头部文字
        let mut title_sprite = TextSprite { cov: Vec::new(), w: 0, h: 0 };
        let mut sub_sprite = TextSprite { cov: Vec::new(), w: 0, h: 0 };
        // 先准备 items 的标签遮罩与最大宽度
        let mut placed: Vec<PlacedItem> = Vec::new();
        let mut dividers: Vec<f32> = Vec::new();
        let mut cur_y = 0.0f32; // 相对卡片顶部
        // 头部
        let head_title_text = rows.iter().find_map(|r| match r {
            MenuRow::Header { title, .. } => Some(title.clone()),
            _ => None,
        });
        let head_sub_text = rows.iter().find_map(|r| match r {
            MenuRow::Header { subtitle, .. } => Some(subtitle.clone()),
            _ => None,
        });
        if let Some(t) = &head_title_text {
            title_sprite = render_text(&font_title, t);
        }
        if let Some(t) = &head_sub_text {
            sub_sprite = render_text(&font_sub, t);
        }
        let mut max_head_w = 0;
        if !title_sprite.cov.is_empty() {
            max_head_w = max_head_w.max(title_sprite.w);
        }
        if !sub_sprite.cov.is_empty() {
            max_head_w = max_head_w.max(sub_sprite.w);
        }
        let header_min_w = (head_text_x + max_head_w as f32 + 18.0 * scale).ceil() as i32;

        cur_y += header_h + 5.0 * scale;

        // 先算卡片宽度：测量所有标签宽度
        let mut temp_w = 0;
        for r in rows {
            if let MenuRow::Item(it) = r {
                let w = measure_text(&font_item, &it.label);
                if w > temp_w {
                    temp_w = w;
                }
            }
        }
        let max_label_w = temp_w;
        let items_w = text_left_off + max_label_w as f32 + right_pad;
        let min_w = 236.0 * scale;
        let card_w = min_w.max(items_w).max(header_min_w as f32).ceil();
        let card_pad_x = item_inset;

        // 真正布局（相对卡片）
        for r in rows {
            match r {
                MenuRow::Header { .. } => {}
                MenuRow::Divider => {
                    let y = cur_y + divider_gap;
                    dividers.push(y);
                    cur_y += divider_gap * 2.0 + 1.0 * scale;
                }
                MenuRow::Item(it) => {
                    let sprite = render_text(&font_item, &it.label);
                    placed.push(PlacedItem {
                        id: it.id,
                        icon: it.icon,
                        danger: it.danger,
                        rx: card_pad_x,
                        ry: cur_y,
                        rw: card_w - card_pad_x * 2.0,
                        rh: item_h,
                        sprite,
                        tx: (card_pad_x + text_left_off).round() as i32,
                        ty: (cur_y + (item_h - font_item.line_h as f32) / 2.0).round() as i32,
                    });
                    cur_y += item_h + item_gap;
                }
            }
        }
        let card_h = (cur_y - item_gap + 7.0 * scale).ceil();

        let margin = 22.0 * scale;
        let card_x = margin;
        let card_y = margin;
        let canvas_w = (card_w + margin * 2.0).ceil() as usize;
        let canvas_h = (card_h + margin * 2.0).ceil() as usize;

        // 把相对卡片坐标换算成画布坐标
        for p in placed.iter_mut() {
            p.rx += card_x;
            p.ry += card_y;
            p.tx += card_x.round() as i32;
            p.ty += card_y.round() as i32;
        }
        let dividers_c: Vec<f32> = dividers.iter().map(|y| card_y + y).collect();

        let title_pos = (
            card_x.round() as i32 + head_text_x.round() as i32,
            card_y.round() as i32 + (9.0 * scale).round() as i32,
        );
        let sub_pos = (
            card_x.round() as i32 + head_text_x.round() as i32,
            card_y.round() as i32 + (29.5 * scale).round() as i32,
        );

        let layout = Layout {
            scale,
            canvas_w,
            canvas_h,
            margin,
            card_x,
            card_y,
            card_w,
            card_h,
            radius: 12.0 * scale,
            header_title: title_sprite,
            header_sub: sub_sprite,
            ht_pos: title_pos,
            hs_pos: sub_pos,
            logo: (card_x + logo_left + logo_size * 0.5, card_y + logo_cy, logo_size),
            items: placed,
            dividers: dividers_c,
            divider_x0: card_x + 12.0 * scale,
            divider_x1: card_x + card_w - 12.0 * scale,
        };
        let _ = item_radius;
        let _ = icon_cx_off;
        let _ = icon_size;
        (layout, font_item, font_title, font_sub)
    }
}

// ---------------------------------------------------------------------------
// 绘制
// ---------------------------------------------------------------------------

fn blur_box(src: &mut [f32], w: usize, h: usize, radius: i32) {
    if radius <= 0 {
        return;
    }
    let r = radius as usize;
    let mut tmp = vec![0.0f32; w * h];
    // 横向
    for y in 0..h {
        let row = y * w;
        let mut acc = 0.0f32;
        for x in 0..w.min(r + 1) {
            acc += src[row + x];
        }
        for x in 0..w {
            let add = if x + r + 1 < w { src[row + x + r + 1] } else { 0.0 };
            let sub = if x > r { src[row + x - r - 1] } else { 0.0 };
            acc += add - sub;
            let lo = x.saturating_sub(r);
            let hi = (x + r).min(w - 1);
            tmp[row + x] = acc / (hi - lo + 1) as f32;
        }
    }
    // 纵向
    for x in 0..w {
        let mut acc = 0.0f32;
        for y in 0..h.min(r + 1) {
            acc += tmp[y * w + x];
        }
        for y in 0..h {
            let add = if y + r + 1 < h { tmp[(y + r + 1) * w + x] } else { 0.0 };
            let sub = if y > r { tmp[(y - r - 1) * w + x] } else { 0.0 };
            acc += add - sub;
            let lo = y.saturating_sub(r);
            let hi = (y + r).min(h - 1);
            src[y * w + x] = acc / (hi - lo + 1) as f32;
        }
    }
}

/// 渲染菜单画布，返回预乘 BGRA 像素（可直接交给 UpdateLayeredWindow）。
fn paint(st: &MenuState) -> Vec<u8> {
    let lay = &st.layout;
    let th = theme(st.theme_is_light);
    let s = lay.scale;
    let (w, h) = (lay.canvas_w, lay.canvas_h);
    let mut cv = Canvas::new(w, h);
    let (cx, cy, cw, ch) = (lay.card_x, lay.card_y, lay.card_w, lay.card_h);
    let radius = lay.radius;

    // 1) 投影：卡片覆盖 → 下移 → 三次盒式模糊
    {
        let mut sh = vec![0.0f32; w * h];
        let off_y = 4.0 * s;
        let halo = 3.0 * s;
        let bx0 = (cx - 2.0).floor() as i32;
        let by0 = (cy - 2.0).floor() as i32;
        let bx1 = (cx + cw + 2.0).ceil() as i32;
        let by1 = (cy + ch + 2.0 + off_y).ceil() as i32;
        for y in by0.max(0)..=by1.min(h as i32 - 1) {
            for x in bx0.max(0)..=bx1.min(w as i32 - 1) {
                let d = rrect_sdf(x as f32 + 0.5, y as f32 + 0.5, cx + cw * 0.5, cy + off_y + ch * 0.5, cw * 0.5, ch * 0.5, radius);
                sh[y as usize * w + x as usize] = (0.5 - d).clamp(0.0, 1.0);
            }
        }
        let r = (5.0 * s).round() as i32;
        blur_box(&mut sh, w, h, r);
        blur_box(&mut sh, w, h, r);
        blur_box(&mut sh, w, h, r);
        let _ = halo;
        for y in 0..h {
            for x in 0..w {
                let a = sh[y * w + x] * th.shadow * 1.9;
                if a > 0.002 {
                    // 背景是透明画布：直接写入黑色半透明（源覆盖到空白上）
                    cv.over(x as i32, y as i32, [0.0, 0.0, 0.0], a.min(1.0));
                }
            }
        }
    }

    // 2) 卡片主体（上下渐变 + 抗锯齿圆角）
    cv.fill_sdf(cx - 2.0, cy - 2.0, cx + cw + 2.0, cy + ch + 2.0, |x, y| rrect_sdf(x, y, cx + cw * 0.5, cy + ch * 0.5, cw * 0.5, ch * 0.5, radius), 0.992, |_, y| {
        let t = ((y - cy) / ch).clamp(0.0, 1.0);
        [
            th.bg_top[0] + (th.bg_bottom[0] - th.bg_top[0]) * t,
            th.bg_top[1] + (th.bg_bottom[1] - th.bg_top[1]) * t,
            th.bg_top[2] + (th.bg_bottom[2] - th.bg_top[2]) * t,
        ]
    });

    // 3) 卡片描边（内描边 1px）
    {
        let bw = (1.0 * s).max(1.0);
        cv.fill_sdf(cx - 2.0, cy - 2.0, cx + cw + 2.0, cy + ch + 2.0, |x, y| {
            let d = rrect_sdf(x, y, cx + cw * 0.5, cy + ch * 0.5, cw * 0.5, ch * 0.5, radius);
            (d + bw * 0.5).abs() - bw * 0.5
        }, th.border_alpha, |_, _| th.border);
    }
    // 顶部一条极淡高光
    cv.fill_rect(cx + radius * 0.8, cy + 0.5 * s, cx + cw - radius * 0.8, cy + 1.5 * s, [1.0, 1.0, 1.0], if st.theme_is_light { 0.0 } else { 0.05 });

    // 4) 悬停高亮
    if let Some(hi) = st.hovered {
        if let Some(it) = lay.items.get(hi) {
            let (bgc, ba) = if it.danger { (th.danger, th.danger_hover) } else { (th.accent, th.accent_hover) };
            cv.fill_sdf(it.rx - 1.0, it.ry - 1.0, it.rx + it.rw + 1.0, it.ry + it.rh + 1.0, |x, y| {
                rrect_sdf(x, y, it.rx + it.rw * 0.5, it.ry + it.rh * 0.5, it.rw * 0.5, it.rh * 0.5, 8.0 * s)
            }, ba, |_, _| bgc);
        }
    }

    // 5) 头部：Logo 圆角渐变方块 + 播放三角 + 标题 / 副标题
    {
        let (lx, ly, ls) = lay.logo;
        let hr = ls * 0.30;
        let halo = 2.0;
        // 轻微投影
        // 渐变：左上 #FFA24F → 右下 #FF4B7A（对角）
        let x0 = lx - ls * 0.5 - halo;
        let y0 = ly - ls * 0.5 - halo;
        let x1 = lx + ls * 0.5 + halo;
        let y1 = ly + ls * 0.5 + halo;
        cv.fill_sdf(x0, y0, x1, y1, |x, y| rrect_sdf(x, y, lx, ly, ls * 0.5, ls * 0.5, hr), 1.0, |x, y| {
            let t = (((x - (lx - ls * 0.5)) + (y - (ly - ls * 0.5))) / (ls * 2.0)).clamp(0.0, 1.0);
            let a = [1.0, 0.635, 0.31];
            let b = [1.0, 0.29, 0.48];
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
        });
        // 内部播放三角（品牌深色）
        let pts = [
            (lx - 0.145 * ls, ly - 0.215 * ls),
            (lx + 0.245 * ls, ly),
            (lx - 0.145 * ls, ly + 0.215 * ls),
        ];
        cv.fill_sdf(x0, y0, x1, y1, |x, y| poly_sdf(x, y, &pts, 0.055 * ls), 1.0, |_, _| Rgba::rgb(28, 12, 5).arr());

        // 标题 + 副标题
        cv.draw_sprite(&lay.header_title, lay.ht_pos.0, lay.ht_pos.1, th.title, 1.0);
        cv.draw_sprite(&lay.header_sub, lay.hs_pos.0, lay.hs_pos.1, th.muted, 1.0);
    }

    // 6) 分隔线
    for &y in &lay.dividers {
        cv.fill_rect(lay.divider_x0, y, lay.divider_x1, y + (1.0 * s).max(1.0), th.divider, th.divider_alpha);
    }

    // 7) 各菜单项
    for (i, it) in lay.items.iter().enumerate() {
        let hovered = st.hovered == Some(i);
        let is_danger = it.danger;
        // 图标：悬停时用强调色（危险项红色），平时柔和灰
        let (icol, ia) = if hovered {
            if is_danger { (th.danger_icon, 1.0) } else { (th.accent, 1.0) }
        } else if is_danger {
            (th.danger_icon, 0.92)
        } else {
            (th.icon, 1.0)
        };
        let icon_size = 16.5 * s;
        let icx = it.rx + 17.0 * s;
        let icy = it.ry + it.rh * 0.5;
        draw_icon(&mut cv, it.icon, icx, icy, icon_size, icol, ia);
        // 文字：悬停时更亮（危险项红色）
        let (tcol, ta) = if hovered {
            if is_danger { (th.danger, 1.0) } else { (th.text, 1.0) }
        } else if is_danger {
            (th.danger, 0.95)
        } else {
            (th.text, 0.94)
        };
        cv.draw_sprite(&it.sprite, it.tx, it.ty, tcol, ta);
    }

    // 8) 输出预乘 BGRA（UpdateLayeredWindow 要求）
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h {
        let r = (cv.px[i * 4].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let g = (cv.px[i * 4 + 1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let b = (cv.px[i * 4 + 2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let a = (cv.px[i * 4 + 3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        // 预乘：颜色分量不超过 alpha
        let r = (r as u32).min(a as u32) as u8;
        let g = (g as u32).min(a as u32) as u8;
        let b = (b as u32).min(a as u32) as u8;
        out.push(b);
        out.push(g);
        out.push(r);
        out.push(a);
    }
    out
}

/// 用 UpdateLayeredWindow 提交画布。
unsafe fn present(hwnd: HWND, bgra: &[u8], w: usize, h: usize, at_x: i32, at_y: i32) {
    let mut bmi = BITMAPINFO {
        bmi_header: BITMAPINFOHEADER {
            bi_size: size_of::<BITMAPINFOHEADER>() as u32,
            bi_width: w as i32,
            bi_height: -(h as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        bmi_colors: [0],
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let mem_dc = CreateCompatibleDC(std::ptr::null_mut());
    let hbmp = CreateDIBSection(mem_dc, &mut bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if hbmp.is_null() || bits.is_null() {
        DeleteDC(mem_dc);
        return;
    }
    std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, (w * h * 4).min(bgra.len()));
    let old = SelectObject(mem_dc, hbmp);
    let screen_dc = GetDC(std::ptr::null_mut());
    let dst = POINT { x: at_x, y: at_y };
    let size = SIZE { cx: w as i32, cy: h as i32 };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION { blend_op: 0, blend_flags: 0, source_constant_alpha: 255, alpha_format: 1 };
    UpdateLayeredWindow(hwnd, screen_dc, &dst, &size, mem_dc, &src, 0, &blend, ULW_ALPHA);
    ReleaseDC(std::ptr::null_mut(), screen_dc);
    SelectObject(mem_dc, old);
    DeleteObject(hbmp);
    DeleteDC(mem_dc);
}

// ---------------------------------------------------------------------------
// 交互
// ---------------------------------------------------------------------------

fn repaint() {
    unsafe {
        let info = STATE.with(|st| {
            let b = st.borrow();
            let m = b.as_ref()?;
            let pixels = paint(m);
            Some((m.hwnd as HWND, pixels, m.layout.canvas_w, m.layout.canvas_h, m.layout.margin, m.layout.card_x, m.layout.card_y, m.layout.card_w, m.layout.card_h))
        });
        if let Some((hwnd, pixels, w, h, margin, _cx, _cy, _cw, _ch)) = info {
            let (wx, wy) = WINDOW_POS.with(|p| p.get());
            let _ = margin;
            present(hwnd, &pixels, w, h, wx, wy);
        }
    }
}

thread_local! {
    static WINDOW_POS: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) };
}

fn hit_test(x: i32, y: i32) -> Option<usize> {
    STATE.with(|st| {
        let b = st.borrow();
        let m = b.as_ref()?;
        for (i, it) in m.layout.items.iter().enumerate() {
            if (x as f32) >= it.rx && (x as f32) <= it.rx + it.rw && (y as f32) >= it.ry && (y as f32) <= it.ry + it.rh {
                return Some(i);
            }
        }
        None
    })
}

fn set_hovered(ix: Option<usize>) {
    let changed = STATE.with(|st| {
        let mut b = st.borrow_mut();
        if let Some(m) = b.as_mut() {
            if m.hovered != ix {
                m.hovered = ix;
                return true;
            }
        }
        false
    });
    if changed {
        repaint();
    }
}

fn finish(result: Option<u32>) {
    // 只记录结果并释放鼠标捕获；嵌套消息循环在本次 Dispatch 返回后检查 DONE 并自行退出
    // （不能 PostQuitMessage：WM_QUIT 若被外层托盘循环收到会把整个托盘线程结束掉）
    // 第一次结果生效：DestroyWindow 过程中的 WM_KILLFOCUS 会再次调用 finish(None)，不能覆盖已选项。
    if DONE.with(|d| d.get()).is_some() {
        return;
    }
    DONE.with(|d| d.set(Some(result)));
    unsafe {
        ReleaseCapture();
    }
}

unsafe extern "system" fn menu_wnd_proc(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let x = (l_param & 0xFFFF) as i16 as i32;
            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
            set_hovered(hit_test(x, y));
            0
        }
        WM_LBUTTONUP => {
            let x = (l_param & 0xFFFF) as i16 as i32;
            let y = ((l_param >> 16) & 0xFFFF) as i16 as i32;
            let id = hit_test(x, y).and_then(|ix| STATE.with(|st| st.borrow().as_ref().and_then(|m| m.layout.items.get(ix).map(|it| it.id))));
            finish(id);
            0
        }
        WM_LBUTTONDOWN => 0,
        WM_RBUTTONDOWN | WM_RBUTTONUP => {
            finish(None);
            0
        }
        WM_KEYDOWN => {
            match w_param {
                VK_ESCAPE => finish(None),
                VK_UP | VK_DOWN => {
                    let n = STATE.with(|st| st.borrow().as_ref().map(|m| m.layout.items.len()).unwrap_or(0));
                    if n > 0 {
                        let cur = STATE.with(|st| st.borrow().as_ref().and_then(|m| m.hovered));
                        let next = if w_param == VK_DOWN {
                            match cur {
                                Some(i) => (i + 1) % n,
                                None => 0,
                            }
                        } else {
                            match cur {
                                Some(i) => (i + n - 1) % n,
                                None => n - 1,
                            }
                        };
                        set_hovered(Some(next));
                    }
                }
                VK_RETURN => {
                    let id = STATE.with(|st| {
                        let b = st.borrow();
                        b.as_ref().and_then(|m| m.hovered.and_then(|ix| m.layout.items.get(ix).map(|it| it.id)))
                    });
                    if let Some(id) = id {
                        finish(Some(id));
                    }
                }
                _ => {}
            }
            0
        }
        WM_SETFOCUS => {
            STATE.with(|st| {
                if let Some(m) = st.borrow_mut().as_mut() {
                    m.had_focus = true;
                }
            });
            0
        }
        WM_KILLFOCUS => {
            let had = STATE.with(|st| st.borrow().as_ref().map(|m| m.had_focus).unwrap_or(false));
            if had {
                finish(None);
            }
            0
        }
        WM_DESTROY => 0,
        _ => DefWindowProcW(hwnd, msg, w_param, l_param),
    }
}

fn system_dpi() -> i32 {
    unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        let d = GetDeviceCaps(hdc, LOGPIXELSX);
        ReleaseDC(std::ptr::null_mut(), hdc);
        if d < 72 {
            96
        } else {
            d
        }
    }
}

fn apps_use_light_theme() -> bool {
    unsafe {
        let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let val = wide("AppsUseLightTheme");
        let mut data: u32 = 0;
        let mut ty: u32 = 0;
        let mut sz: u32 = 4;
        let rc = RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, &mut ty, &mut data as *mut u32 as *mut c_void, &mut sz);
        rc == 0 && data != 0
    }
}

/// 弹出自绘菜单并阻塞等待选择结果（返回被点击的菜单项 id）。
pub fn show(rows: &[MenuRow]) -> Option<u32> {
    if STATE.with(|s| s.borrow().is_some()) {
        return None;
    }
    let dpi = system_dpi();
    let light = apps_use_light_theme() || std::env::var_os("VL_TRAY_MENU_LIGHT").is_some();
    let (layout, font_item, font_title, font_sub) = build_layout(rows, dpi);
    let state = MenuState { hwnd: 0, theme_is_light: light, layout, hovered: None, font_item, font_title, font_sub, had_focus: false };

    // 调试导出：不弹窗，导出无悬停 / 悬停第一项 / 悬停最后一项 三张图
    if let Ok(dump_path) = std::env::var("VL_TRAY_MENU_DUMP") {
        let mut st = state;
        for (suffix, hover) in [("", None), (".hover", Some(0usize)), (".danger", Some(usize::MAX))] {
            st.hovered = match hover {
                Some(usize::MAX) => Some(st.layout.items.len().saturating_sub(1)),
                other => other,
            };
            let bgra = paint(&st);
            let w = st.layout.canvas_w;
            let h = st.layout.canvas_h;
            let mut rgba = Vec::with_capacity(w * h * 4);
            for i in 0..w * h {
                let b = bgra[i * 4] as f32 / 255.0;
                let g = bgra[i * 4 + 1] as f32 / 255.0;
                let r = bgra[i * 4 + 2] as f32 / 255.0;
                let a = bgra[i * 4 + 3] as f32 / 255.0;
                let un = |v: f32| if a > 0.001 { (v / a).clamp(0.0, 1.0) } else { 0.0 };
                rgba.push((un(r) * 255.0 + 0.5) as u8);
                rgba.push((un(g) * 255.0 + 0.5) as u8);
                rgba.push((un(b) * 255.0 + 0.5) as u8);
                rgba.push((a * 255.0 + 0.5) as u8);
            }
            let file = format!("{}{}.rgba", dump_path, suffix);
            let mut data = Vec::with_capacity(8 + rgba.len());
            data.extend_from_slice(&(w as u32).to_le_bytes());
            data.extend_from_slice(&(h as u32).to_le_bytes());
            data.extend_from_slice(&rgba);
            let _ = std::fs::write(file, data);
        }
        unsafe {
            DeleteObject(st.font_item.font);
            DeleteObject(st.font_title.font);
            DeleteObject(st.font_sub.font);
        }
        return None;
    }

    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class_name = wide(&format!("VideoLibraryTrayMenu-{}", std::process::id()));
        let title_w = wide("视频库菜单");
        let wc = WNDCLASSEXW {
            cb_size: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfn_wndproc: Some(menu_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: hinst,
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
            h_icon_sm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        // 定位：贴着鼠标弹出，超出屏幕时夹回显示器工作区
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(POINT { x: pt.x, y: pt.y }, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cb_size = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(hmon, &mut mi);
        let work = mi.rc_work;
        let card_w = state.layout.card_w.ceil() as i32;
        let card_h = state.layout.card_h.ceil() as i32;
        let margin = state.layout.margin.ceil() as i32;
        let mut card_x = pt.x;
        let mut card_y = pt.y - card_h;
        if card_x + card_w > work.right - 6 {
            card_x = work.right - 6 - card_w;
        }
        if card_x < work.left + 6 {
            card_x = work.left + 6;
        }
        if card_y < work.top + 6 {
            card_y = pt.y + 10;
            if card_y + card_h > work.bottom - 6 {
                card_y = (work.bottom - 6 - card_h).max(work.top + 6);
            }
        }
        let win_x = card_x - margin;
        let win_y = card_y - margin;
        WINDOW_POS.with(|p| p.set((win_x, win_y)));

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name.as_ptr(),
            title_w.as_ptr(),
            WS_POPUP,
            win_x,
            win_y,
            state.layout.canvas_w as i32,
            state.layout.canvas_h as i32,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            DeleteObject(state.font_item.font);
            DeleteObject(state.font_title.font);
            DeleteObject(state.font_sub.font);
            return None;
        }

        let mut st = state;
        st.hwnd = hwnd as usize;
        STATE.with(|s| *s.borrow_mut() = Some(st));
        DONE.with(|d| d.set(None));

        repaint();
        ShowWindow(hwnd, SW_SHOWNA);
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        SetCapture(hwnd);

        loop {
            let mut msg: MSG = std::mem::zeroed();
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if DONE.with(|d| d.get()).is_some() {
                break;
            }
        }
        let _ = DestroyWindow(hwnd);
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().take() {
                DeleteObject(m.font_item.font);
                DeleteObject(m.font_title.font);
                DeleteObject(m.font_sub.font);
            }
        });
        DONE.with(|d| d.get()).flatten()
    }
}
