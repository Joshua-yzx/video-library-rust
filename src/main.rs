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
mod util;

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
    lan: bool,
    lan_write: bool,
}

fn parse_cli() -> Cli {
    let mut port: u16 = std::env::var("PORT").ok().and_then(|v| v.parse().ok()).unwrap_or(8770);
    let mut no_browser = false;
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
    Cli { port, no_browser, lan, lan_write }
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

#[tokio::main]
async fn main() {
    let cli = parse_cli();
    let base_dir = resolve_base_dir();
    let lib = match Library::new(base_dir.clone()) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("初始化失败: {}", e);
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
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("监听 {} 失败: {}", addr, e);
            std::process::exit(1);
        }
    };

    let local_url = format!("http://127.0.0.1:{}/", cli.port);
    if cli.lan {
        println!("LAN mode enabled. Local: {}", local_url);
        for u in lan_urls(cli.port, &lan_token) {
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

    let router = handlers::router(app);
    if let Err(e) = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).await {
        eprintln!("服务退出: {}", e);
        std::process::exit(1);
    }
}

#[allow(dead_code)]
fn _unused(_: StdTcpListener) {}
