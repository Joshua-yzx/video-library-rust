// 发布构建使用 Windows GUI 子系统：双击 exe 不会弹出黑色终端窗口（与常见桌面应用一致）。
// 调试构建（cargo run / cargo test）仍为控制台子系统，方便看日志。
// 从已有终端/批处理启动时，main 会尝试 AttachConsole 挂回父控制台，日志与 Ctrl+C 照常可用。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod extras;
mod handlers;
mod handlers_extra;
mod jobs;
mod library;
mod media;
mod model;
mod parser;
mod rules;
mod store;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod tray_menu;
mod util;
#[cfg(windows)]
mod winfocus;

use handlers::App;
use library::Library;
use std::fs;
use std::net::{SocketAddr, TcpListener as StdTcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn load_or_create_lan_token(data_dir: &std::path::Path) -> String {
    let p = data_dir.join("lan_token.txt");
    if let Ok(raw) = fs::read_to_string(&p) {
        let t = raw.trim().to_string();
        if t.len() >= 16 {
            return t;
        }
    }
    let t = util::random_hex_token(32);
    let _ = fs::create_dir_all(data_dir);
    let _ = fs::write(&p, format!("{}\n", t));
    t
}

fn lan_urls(port: u16, token: &str) -> Vec<String> {
    let mut out = Vec::new();
    let socket = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return out,
    };
    if socket.connect("8.8.8.8:80").is_err() {
        return out;
    }
    if let Ok(addr) = socket.local_addr() {
        let ip = addr.ip();
        if !ip.is_loopback() && !ip.is_unspecified() {
            out.push(format!("http://{}:{}/?t={}", ip, port, token));
        }
    }
    out
}

fn open_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

struct Cli {
    port: u16,
    no_browser: bool,
    no_tray: bool,
    lan: bool,
    lan_write: bool,
}

fn parse_cli() -> Cli {
    let mut port: u16 = std::env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(8770);
    let mut no_browser = false;
    let mut no_tray = false;
    let mut lan = false;
    let mut lan_write = false;
    for arg in std::env::args().skip(1) {
        let a = arg.as_str();
        if let Some(v) = a.strip_prefix("--port=") {
            if let Ok(p) = v.parse() {
                port = p;
            }
        } else if a == "--port" || a == "-port" {
            // 下一个参数在下方循环里处理不到，这里用 peek 风格：改用 index 遍历
        } else if let Some(v) = a.strip_prefix("-port=") {
            if let Ok(p) = v.parse() {
                port = p;
            }
        } else if a == "--no-browser" || a == "-no-browser" {
            no_browser = true;
        } else if a == "--no-tray" || a == "-no-tray" {
            no_tray = true;
        } else if a == "--lan" || a == "-lan" {
            lan = true;
        } else if a == "--lan-write" || a == "-lan-write" {
            lan_write = true;
        }
    }
    // 处理 "--port 9000" 形式
    let args: Vec<String> = std::env::args().collect();
    for i in 0..args.len() {
        if (args[i] == "--port" || args[i] == "-port") && i + 1 < args.len() {
            if let Ok(p) = args[i + 1].parse() {
                port = p;
            }
        }
    }
    Cli { port, no_browser, no_tray, lan, lan_write }
}

fn resolve_base_dir() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let s = dir.to_string_lossy().to_lowercase();
            let in_target = s.contains("\\target\\") || s.contains("/target/") || s.contains("cargo");
            let in_temp = s.contains("\\temp\\") || s.contains("/tmp/");
            if !in_target && !in_temp {
                return dir.to_path_buf();
            }
        }
    }
    cwd
}

/// GUI 子系统进程默认没有控制台；若由 cmd / bat 等已有终端启动，挂回父控制台，
/// 这样终端里仍能看到启动日志与按 Ctrl+C 停止。双击启动时没有父控制台，调用静默失败，不弹任何窗口。
#[cfg(windows)]
fn attach_parent_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

/// 致命错误 / panic 同时写到 stderr 与 `data/_startup_err.log`：
/// GUI 子系统下没有终端可看，出问题时可以到日志里查原因。
fn append_error_log(base: &std::path::Path, line: &str) {
    use std::io::Write;
    eprintln!("{}", line);
    let dir = base.join("data");
    let _ = fs::create_dir_all(&dir);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("_startup_err.log"))
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{}] {}", ts, line);
    }
}

/// 退出信号：Web 页面点「退出」→ POST /api/shutdown → 触发 axum 优雅关闭。
static SHUTDOWN: std::sync::OnceLock<tokio::sync::Notify> = std::sync::OnceLock::new();

pub fn shutdown_notify() -> &'static tokio::sync::Notify {
    SHUTDOWN.get_or_init(tokio::sync::Notify::new)
}

/// 通知主循环退出服务（可从任意线程 / 异步任务调用，未 poll 前触发也会被记住）。
pub fn signal_shutdown() {
    shutdown_notify().notify_one();
}

#[tokio::main]
async fn main() {
    attach_parent_console();
    let cli = parse_cli();
    let base_dir = resolve_base_dir();

    // panic 时也会落到 data/_startup_err.log，方便排查无终端场景下的崩溃
    {
        let hook_base = base_dir.clone();
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let loc = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_default();
            append_error_log(&hook_base, &format!("panic at {}: {}", loc, info));
            default_hook(info);
        }));
    }

    let lib = match Library::new(base_dir.clone()) {
        Ok(l) => l,
        Err(e) => {
            append_error_log(&base_dir, &format!("初始化失败: {}", e));
            std::process::exit(1);
        }
    };
    let lan_token = if cli.lan { load_or_create_lan_token(&lib.data_dir) } else { String::new() };
    let app = Arc::new(App {
        lib: lib.clone(),
        lan: cli.lan,
        lan_write: cli.lan_write,
        lan_token: lan_token.clone(),
        vc: Mutex::new((0, std::collections::HashMap::new())),
    });

    // 启动每日自动备份
    {
        let l = lib.clone();
        tokio::task::spawn_blocking(move || l.maybe_daily_backup());
    }

    let addr: SocketAddr = if cli.lan {
        SocketAddr::from(([0, 0, 0, 0], cli.port))
    } else {
        SocketAddr::from(([127, 0, 0, 1], cli.port))
    };
    let local_url = format!("http://127.0.0.1:{}/", cli.port);
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            // 端口已被占用 = 已有实例在跑：直接打开现有页面后安静退出（双击第二次不会再报错）
            if e.kind() == std::io::ErrorKind::AddrInUse && !cli.no_browser {
                open_browser(&local_url);
                return;
            }
            append_error_log(&base_dir, &format!("监听 {} 失败: {}", addr, e));
            std::process::exit(1);
        }
    };

    let mut lan_share_url: Option<String> = None;
    if cli.lan {
        println!("LAN mode enabled. Local: {}", local_url);
        let urls = lan_urls(cli.port, &lan_token);
        lan_share_url = urls.first().cloned();
        for u in urls {
            println!("LAN URL: {}", u);
        }
        if !cli.lan_write {
            println!("LAN safe mode: destructive actions are blocked for remote clients (use --lan-write to allow).");
        }
    }
    println!("视频库(Rust) v1 已启动: http://{}:{}/", if cli.lan { "0.0.0.0" } else { "127.0.0.1" }, cli.port);
    println!(
        "mpv: {}  ffprobe: {}  ffmpeg: {}",
        if lib.mpv.is_empty() { "未找到" } else { &lib.mpv },
        if lib.ffprobe.is_empty() { "未找到" } else { &lib.ffprobe },
        if lib.ffmpeg.is_empty() { "未找到" } else { &lib.ffmpeg }
    );
    println!("按 Ctrl+C 停止服务。");

    if !cli.no_browser {
        let url = local_url.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            open_browser(&url);
        });
    }

    // 任务栏托盘图标（Windows）：左键打开页面；右键菜单含状态、复制访问地址、备份、重扫、数据目录、退出
    #[cfg(windows)]
    if !cli.no_tray {
        tray::start(cli.port, lib.clone(), lan_share_url);
    }

    let router = handlers::router(app);
    let shutdown = shutdown_notify().notified();
    if let Err(e) = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async move { shutdown.await; })
        .await
    {
        append_error_log(&base_dir, &format!("服务退出: {}", e));
        std::process::exit(1);
    }
    // 正常退出（页面「退出」/ ⌘）前结束仍在跑的代理转码、封装子进程，避免留下孤儿 ffmpeg
    lib.shutdown_children();
    println!("视频库服务已退出");
}

#[allow(dead_code)]
fn _unused(_: StdTcpListener) {}
