use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 当前 Unix 时间戳（秒，带小数）。
pub fn now_float() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[cfg(windows)]
mod win_time {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct SystemTime {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub milliseconds: u16,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct FileTime {
        pub low: u32,
        pub high: u32,
    }
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTime);
        fn SystemTimeToFileTime(lp_system_time: *const SystemTime, lp_file_time: *mut FileTime) -> i32;
    }
    pub fn local_now() -> SystemTime {
        let mut st = SystemTime::default();
        unsafe {
            GetLocalTime(&mut st);
        }
        st
    }
    pub fn to_unix(st: &SystemTime) -> f64 {
        let mut ft = FileTime::default();
        let ok = unsafe { SystemTimeToFileTime(st, &mut ft) };
        if ok == 0 {
            return 0.0;
        }
        let ticks = ((ft.high as u64) << 32) | ft.low as u64;
        // Windows FILETIME epoch: 1601-01-01, 100ns ticks
        (ticks as f64 / 10_000_000.0) - 11_644_473_600.0
    }
}

/// 本地日期时间 (年, 月, 日, 时, 分, 秒)。
pub fn local_datetime_parts() -> (i32, u32, u32, u32, u32, u32) {
    #[cfg(windows)]
    {
        let st = win_time::local_now();
        return (st.year as i32, st.month as u32, st.day as u32, st.hour as u32, st.minute as u32, st.second as u32);
    }
    #[cfg(not(windows))]
    {
        let secs = now_float() as i64;
        let days = secs / 86400;
        let tod = secs % 86400;
        let s = civil_from_days(days);
        let parts: Vec<i32> = s.split('-').filter_map(|x| x.parse().ok()).collect();
        (
            *parts.first().unwrap_or(&1970),
            *parts.get(1).unwrap_or(&1) as u32,
            *parts.get(2).unwrap_or(&1) as u32,
            (tod / 3600) as u32,
            ((tod % 3600) / 60) as u32,
            (tod % 60) as u32,
        )
    }
}

/// 本地日期字符串 YYYY-MM-DD。
pub fn local_date_string() -> String {
    #[cfg(windows)]
    {
        let st = win_time::local_now();
        return format!("{:04}-{:02}-{:02}", st.year, st.month, st.day);
    }
    #[cfg(not(windows))]
    {
        let days = (now_float() / 86400.0).floor() as i64;
        civil_from_days(days)
    }
}

/// 本地当天 00:00:00 的 Unix 时间戳。
pub fn start_of_today(now: f64) -> f64 {
    #[cfg(windows)]
    {
        let mut st = win_time::local_now();
        st.hour = 0;
        st.minute = 0;
        st.second = 0;
        st.milliseconds = 0;
        let v = win_time::to_unix(&st);
        if v > 0.0 {
            return v;
        }
    }
    let days = (now / 86400.0).floor() * 86400.0;
    days
}

#[allow(dead_code)]
fn civil_from_days(z: i64) -> String {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as i64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// 词法清理路径（Windows 风格：反斜杠，盘符保留）。
pub fn clean_path(p: &str) -> String {
    let is_win = cfg!(windows);
    let sep = if is_win { '\\' } else { '/' };
    let p = p.trim();
    if p.is_empty() {
        return String::new();
    }
    let mut prefix = String::new();
    let mut rest = p;
    if is_win {
        let bytes = p.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            prefix = p[..2].to_string();
            rest = &p[2..];
        } else if p.starts_with("\\\\") {
            prefix = "\\\\".into();
            rest = &p[2..];
        }
    } else if p.starts_with('/') {
        prefix = "/".into();
    }
    let absolute_tail = if is_win {
        rest.starts_with('\\') || rest.starts_with('/')
    } else {
        rest.starts_with('/')
    };
    let is_abs = !prefix.is_empty() && (prefix == "/" || prefix == "\\\\" || absolute_tail);
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split(|c| c == '\\' || c == '/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if parts.last().map(|x: &&str| *x != "..").unwrap_or(false) {
                parts.pop();
            } else if !is_abs {
                parts.push("..");
            }
            continue;
        }
        parts.push(seg);
    }
    let joined = parts.join(&sep.to_string());
    if is_win {
        if prefix.is_empty() {
            if joined.is_empty() {
                ".".into()
            } else {
                joined
            }
        } else if prefix == "\\\\" {
            format!("\\\\{}", joined)
        } else if joined.is_empty() {
            format!("{}\\", prefix)
        } else {
            format!("{}\\{}", prefix, joined)
        }
    } else if prefix == "/" {
        format!("/{}", joined)
    } else if joined.is_empty() {
        ".".into()
    } else {
        joined
    }
}

/// 绝对化 + 清理；Windows 下转小写（与 Go 版 normPath 一致）。
pub fn abs_clean_path(p: &str) -> String {
    let raw = p.trim().trim_matches('"');
    let abs = match std::path::absolute(raw) {
        Ok(a) => a.to_string_lossy().to_string(),
        Err(_) => raw.to_string(),
    };
    clean_path(&abs)
}

pub fn norm_path(p: &str) -> String {
    let cleaned = abs_clean_path(p);
    if cfg!(windows) {
        cleaned.to_lowercase()
    } else {
        cleaned
    }
}

pub fn sha1_hex(data: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(data);
    let out = h.finalize();
    let mut s = String::with_capacity(40);
    for b in out.iter() {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// 视频 id：规范化路径 sha1 前 12 位。
pub fn vid_of(path: &str) -> String {
    let h = sha1_hex(norm_path(path).as_bytes());
    h[..12].to_string()
}

/// 根目录 id："r" + 规范化路径 sha1 前 9 位。
pub fn root_id_of(path: &str) -> String {
    let h = sha1_hex(norm_path(path).as_bytes());
    format!("r{}", &h[..9])
}

pub fn is_video_id(s: &str) -> bool {
    s.len() == 12 && s.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn is_root_id(s: &str) -> bool {
    if s.len() != 10 || !s.starts_with('r') {
        return false;
    }
    s[1..].chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub fn parse_int_default(s: &str, def: i64) -> i64 {
    s.trim().parse::<i64>().unwrap_or(def)
}

/// 百分号解码（URL query / path 用）。
pub fn percent_decode(s: &str, plus_as_space: bool) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'%' && i + 2 < bytes.len() {
            let h = hex_val(bytes[i + 1]);
            let l = hex_val(bytes[i + 2]);
            if let (Some(h), Some(l)) = (h, l) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        if c == b'+' && plus_as_space {
            out.push(b' ');
        } else {
            out.push(c);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 解析 URL query 字符串为多值 map（与 Go net/url.ParseQuery 行为近似）。
pub fn parse_query(q: &str) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode(k, true);
        if key.is_empty() {
            continue;
        }
        let val = percent_decode(v, true);
        out.entry(key).or_default().push(val);
    }
    out
}

pub fn q_first(q: &HashMap<String, Vec<String>>, key: &str) -> String {
    q.get(key)
        .and_then(|v| v.first())
        .cloned()
        .unwrap_or_default()
}

pub fn q_many(q: &HashMap<String, Vec<String>>, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(vals) = q.get(key) {
        for v in vals {
            let t = v.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
        }
    }
    out
}

/// 规范化 query 串（排序键值，用于缓存键）。
pub fn canonical_query(q: &HashMap<String, Vec<String>>) -> String {
    let mut keys: Vec<&String> = q.keys().collect();
    keys.sort();
    let mut out = String::new();
    for k in keys {
        if let Some(vals) = q.get(k) {
            for v in vals {
                if !out.is_empty() {
                    out.push('&');
                }
                out.push_str(&percent_encode(k));
                out.push('=');
                out.push_str(&percent_encode(v));
            }
        }
    }
    out
}

pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else if c == ' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// 自然排序：数字段按数值比较，其余按 Unicode 码点比较（与 Go 版 natCompare 等价）。
pub fn nat_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    if a == b {
        return Ordering::Equal;
    }
    let ra: Vec<char> = a.chars().collect();
    let rb: Vec<char> = b.chars().collect();
    let (mut ia, mut ib) = (0usize, 0usize);
    while ia < ra.len() && ib < rb.len() {
        let ca = ra[ia];
        let cb = rb[ib];
        let da = ca.is_ascii_digit();
        let db = cb.is_ascii_digit();
        if da && db {
            let mut ja = ia + 1;
            while ja < ra.len() && ra[ja].is_ascii_digit() {
                ja += 1;
            }
            let mut jb = ib + 1;
            while jb < rb.len() && rb[jb].is_ascii_digit() {
                jb += 1;
            }
            let mut za = ia;
            while za < ja && ra[za] == '0' {
                za += 1;
            }
            let mut zb = ib;
            while zb < jb && rb[zb] == '0' {
                zb += 1;
            }
            let la = ja - za;
            let lb = jb - zb;
            if la != lb {
                return if la < lb { Ordering::Less } else { Ordering::Greater };
            }
            let (mut pa, mut pb) = (za, zb);
            while pa < ja {
                if ra[pa] != rb[pb] {
                    return if ra[pa] < rb[pb] { Ordering::Less } else { Ordering::Greater };
                }
                pa += 1;
                pb += 1;
            }
            ia = ja;
            ib = jb;
            continue;
        }
        if ca != cb {
            return if ca < cb { Ordering::Less } else { Ordering::Greater };
        }
        ia += 1;
        ib += 1;
    }
    if ia < ra.len() {
        return Ordering::Greater;
    }
    if ib < rb.len() {
        return Ordering::Less;
    }
    Ordering::Equal
}

/// Windows 下把路径统一成反斜杠（用于相对路径/展示）。
pub fn win_sep(s: &str) -> String {
    s.replace('/', "\\")
}

/// 从完整路径中取文件名（支持 / 和 \）。
pub fn path_file_name(p: &str) -> String {
    let t = p.trim_end_matches(|c| c == '\\' || c == '/');
    match t.rsplit(|c| c == '\\' || c == '/').next() {
        Some(v) => v.to_string(),
        None => String::new(),
    }
}

/// 取父目录路径（字符串形式）。
pub fn path_dir(p: &str) -> String {
    let t = p.trim_end_matches(|c| c == '\\' || c == '/');
    match t.rfind(|c| c == '\\' || c == '/') {
        Some(i) => {
            if i == 0 {
                t[..1].to_string()
            } else {
                t[..i].to_string()
            }
        }
        None => String::new(),
    }
}

/// 取扩展名（含点，小写化由调用方决定）。
pub fn path_ext(p: &str) -> String {
    let name = path_file_name(p);
    match name.rfind('.') {
        Some(i) if i > 0 => name[i..].to_string(),
        _ => String::new(),
    }
}

/// 去掉扩展名后的文件名主体。
pub fn file_stem(name: &str) -> String {
    let base = path_file_name(name);
    match base.rfind('.') {
        Some(i) if i > 0 => base[..i].to_string(),
        _ => base,
    }
}

/// 是否绝对路径（Windows 或 Unix 形式）。
pub fn is_abs_path(p: &str) -> bool {
    let b = p.as_bytes();
    if p.starts_with('/') || p.starts_with("\\\\") {
        return true;
    }
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// 判断路径是否位于目录内（大小写不敏感，Windows 语义）。
pub fn path_is_under(child: &str, parent: &str) -> bool {
    let c = norm_path(child);
    let p = norm_path(parent);
    if p.is_empty() {
        return false;
    }
    c == p || c.starts_with(&(p.clone() + "\\")) || c.starts_with(&(p.clone() + "/"))
}

/// 生成一个随机十六进制 token（32 位）：用时间 + 进程 + 地址熵做 sha1。
pub fn random_hex_token(len: usize) -> String {
    let seed = format!(
        "{}:{}:{:p}:{}",
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0),
        std::process::id(),
        &len as *const usize,
        now_float(),
    );
    let h1 = sha1_hex(seed.as_bytes());
    let h2 = sha1_hex(format!("{}-salt", h1).as_bytes());
    let all = format!("{}{}", h1, h2);
    all[..len.min(all.len())].to_string()
}

/// 判断路径是否存在且为目录。
pub fn is_dir(p: &str) -> bool {
    Path::new(p).is_dir()
}

/// 安全的文件名（去掉 Windows 非法字符）。
pub fn sanitize_file_component(s: &str) -> String {
    let bad: &[char] = &['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    s.chars().filter(|c| !bad.contains(c) && !c.is_control()).collect()
}

// ---------- 子进程控制台窗口控制 ----------
// 发布 exe 是 Windows GUI 子系统（没有自己的控制台）：每启动一个控制台子进程（ffprobe / ffmpeg /
// taskkill / 回收站脚本等），系统都会为它新分配一个一闪而过的黑色控制台窗口，看起来像窗口乱闪。
// 统一用 CREATE_NO_WINDOW 启动这类后台子进程，彻底消除窗口闪烁。

/// 给 std::process::Command 加上“不创建控制台窗口”标志（Windows；其他平台空操作）。
pub fn hide_console(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// 给 tokio::process::Command 加上“不创建控制台窗口”标志（Windows；其他平台空操作）。
pub fn hide_console_tokio(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}
