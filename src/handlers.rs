use crate::library::Library;
use crate::media::RenameRuleOpts;
use crate::model::*;
use crate::util::*;
use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path as AxPath, RawQuery, Request, State};
use axum::http::header::*;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use include_dir::{include_dir, Dir};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

static WEB: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/web");

pub struct App {
    pub lib: Arc<Library>,
    pub lan: bool,
    pub lan_write: bool,
    pub lan_token: String,
    pub vc: Mutex<(i32, HashMap<String, Vec<u8>>)>,
}

impl App {
    pub fn bump_ui(&self) {
        let mut vc = self.vc.lock().unwrap();
        vc.1.clear();
    }
}

pub fn json_resp(code: StatusCode, v: &impl serde::Serialize) -> Response {
    let body = serde_json::to_vec(v).unwrap_or_else(|_| b"{}".to_vec());
    (
        code,
        [(CONTENT_TYPE, "application/json; charset=utf-8"), (CACHE_CONTROL, "no-store")],
        body,
    )
        .into_response()
}

pub fn ok_json(v: Value) -> Response {
    json_resp(StatusCode::OK, &v)
}

pub fn err_json(code: StatusCode, msg: impl Into<String>) -> Response {
    json_resp(code, &json!({"ok": false, "error": msg.into()}))
}

pub fn bad(msg: impl Into<String>) -> Response {
    err_json(StatusCode::BAD_REQUEST, msg)
}

pub fn parse_body<T: DeserializeOwned + Default>(b: &[u8]) -> Result<T, String> {
    if b.is_empty() {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| e.to_string())
}

pub fn parse_q(raw: &Option<String>) -> HashMap<String, Vec<String>> {
    parse_query(raw.as_deref().unwrap_or(""))
}

fn mime_of(path: &str) -> &'static str {
    let ext = path_ext(path).to_lowercase();
    match ext.as_str() {
        ".html" | ".htm" => "text/html; charset=utf-8",
        ".js" => "application/javascript; charset=utf-8",
        ".css" => "text/css; charset=utf-8",
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".svg" => "image/svg+xml",
        ".ico" => "image/x-icon",
        ".json" => "application/json; charset=utf-8",
        ".mp4" | ".m4v" => "video/mp4",
        ".webm" => "video/webm",
        ".mkv" => "video/x-matroska",
        ".mov" => "video/quicktime",
        ".mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

// ---------------------------------------------------------------------------
// 路由
// ---------------------------------------------------------------------------

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(h_index))
        .route("/favicon.ico", get(h_favicon))
        .route("/static/{*path}", get(h_static))
        .route("/api/state", get(h_state))
        .route("/api/shutdown", post(h_shutdown))
        .route("/api/storage", get(h_storage))
        .route("/api/tags", get(h_tags_list))
        .route("/api/videos", get(h_videos))
        .route("/api/videos/batch", post(h_batch))
        .route("/api/videos/{id}", get(h_video_item))
        .route("/api/videos/{id}/favorite", post(h_favorite))
        .route("/api/videos/{id}/checkin", post(h_checkin))
        .route("/api/videos/{id}/tags", post(h_video_tags))
        .route("/api/videos/{id}/marks/resolve", post(h_mark_resolve))
        .route("/api/videos/{id}/progress", post(h_video_progress))
        .route("/api/videos/{id}/proxy", post(h_ensure_proxy))
        .route("/api/videos/{id}/proxy/cancel", post(h_cancel_proxy))
        .route("/api/videos/{id}/remux", post(h_ensure_remux))
        .route("/api/videos/{id}/rename", post(h_video_rename))
        .route("/api/videos/{id}/delete", post(h_video_delete))
        .route("/api/videos/{id}/reveal", post(h_video_reveal))
        .route("/api/videos/{id}/meta", post(h_meta))
        .route("/api/videos/{id}/related", get(h_related))
        .route("/api/videos/{id}/subs", get(h_subs_list))
        .route("/api/subtitle/{id}", get(h_subtitle))
        .route("/api/browse", get(h_browse))
        .route("/api/thumb/{id}", get(h_thumb))
        .route("/api/roots", post(h_add_root))
        .route("/api/roots/{id}", delete(h_delete_root))
        .route("/api/rescan", post(h_rescan))
        .route("/api/play", post(h_play))
        .route("/api/tags/rename", post(h_tag_rename))
        .route("/api/tags/merge", post(h_tag_rename))
        .route("/api/tags/delete", post(h_tag_delete))
        .route("/api/ids", get(h_ids))
        .route("/api/marks", get(h_marks_list))
        .route("/api/marks/resolve", post(h_mark_resolve_all))
        .route("/api/smartviews", get(h_smartview_list).post(h_smartview_add))
        .route("/api/smartviews/delete", post(h_smartview_delete))
        .route("/api/collections", get(h_collection_list).post(h_collection_add))
        .route("/api/collections/add", post(h_collection_add_items))
        .route("/api/collections/remove", post(h_collection_remove_items))
        .route("/api/collections/rename", post(h_collection_rename))
        .route("/api/collections/group-rename", post(h_collection_group_rename))
        .route("/api/collections/delete", post(h_collection_delete))
        .route("/api/collections/reorder", post(h_collection_reorder))
        .route("/api/collections/export.m3u", get(h_collection_m3u))
        .route("/api/proxy/{id}/status", get(h_proxy_status))
        .route("/api/proxy/{id}", get(h_proxy_file))
        .route("/api/remux/{id}/status", get(h_remux_status))
        .route("/api/remux/{id}", get(h_remux_file))
        .route("/api/orig/{id}", get(h_orig_file))
        .route("/api/reparse", post(h_reparse))
        .route("/api/ignored", get(h_ignored_list))
        .route("/api/ignored/restore", post(h_ignored_restore))
        .merge(crate::handlers_extra::extra_routes())
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), auth_mw))
        .with_state(app)
}

// ---------------------------------------------------------------------------
// 鉴权（局域网模式）
// ---------------------------------------------------------------------------

const PAIR_HTML: &str = r##"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Video Library Pairing</title>
<style>body{font-family:system-ui;background:#1b1b1f;color:#eee;display:flex;min-height:100vh;align-items:center;justify-content:center;margin:0}form{background:#26262c;padding:28px;border-radius:14px;width:min(92vw,360px)}input{width:100%;box-sizing:border-box;padding:12px;border-radius:8px;border:1px solid #555;background:#1b1b1f;color:#eee;margin:12px 0}button{width:100%;padding:12px;border-radius:8px;border:0;background:#4f7cff;color:#fff;font-size:15px}p{font-size:13px;color:#aaa;line-height:1.6}</style></head>
<body><form method="get" action="/"><b>Video Library</b><p>Remote access requires pairing. Paste the access token printed by the server (or scan the full LAN link).</p><input name="t" autocomplete="off" placeholder="access token"><button>Pair</button></form></body></html>"##;

fn remote_safe_post(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/api/videos/") else { return false };
    let Some((id, tail)) = rest.split_once('/') else { return false };
    if !is_video_id(id) {
        return false;
    }
    matches!(tail, "favorite" | "checkin" | "tags" | "progress" | "meta" | "proxy" | "proxy/cancel" | "remux")
}

async fn auth_mw(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let addr = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let is_loopback = addr.map(|a| a.ip().is_loopback()).unwrap_or(true);
    if !app.lan || is_loopback {
        return next.run(req).await;
    }
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query_raw = req.uri().query().unwrap_or("").to_string();
    let cookie_header = req.headers().get(COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let x_token = req.headers().get("x-vl-token").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();

    // 配对：GET /?t=token
    if method == Method::GET && path == "/" {
        let q = parse_query(&query_raw);
        let t = q_first(&q, "t");
        if !t.is_empty() {
            if t == app.lan_token {
                let mut rest = q;
                rest.remove("t");
                let enc = canonical_query(&rest);
                let target = if enc.is_empty() { "/".to_string() } else { format!("/?{}", enc) };
                let mut resp = StatusCode::FOUND.into_response();
                let cookie = format!("vl_token={}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}", app.lan_token, 30 * 86400);
                if let Ok(v) = HeaderValue::from_str(&cookie) {
                    resp.headers_mut().insert(SET_COOKIE, v);
                }
                if let Ok(v) = HeaderValue::from_str(&target) {
                    resp.headers_mut().insert(LOCATION, v);
                }
                return resp;
            }
            return err_json(StatusCode::UNAUTHORIZED, "invalid token");
        }
    }
    let cookie_ok = cookie_header
        .split(';')
        .filter_map(|p| p.trim().strip_prefix("vl_token="))
        .any(|v| v == app.lan_token);
    let authed = cookie_ok || (!x_token.is_empty() && x_token == app.lan_token);
    if !authed {
        if path.starts_with("/api/") {
            return err_json(StatusCode::UNAUTHORIZED, "unauthorized");
        }
        if path.starts_with("/static/") {
            return next.run(req).await;
        }
        if path == "/" && method == Method::GET {
            return (StatusCode::OK, [(CONTENT_TYPE, "text/html; charset=utf-8")], PAIR_HTML).into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    }
    if !app.lan_write && method != Method::GET && method != Method::HEAD && !remote_safe_post(&path) {
        return err_json(StatusCode::FORBIDDEN, "LAN safe mode: write blocked");
    }
    next.run(req).await
}

// ---------------------------------------------------------------------------
// 静态资源
// ---------------------------------------------------------------------------

async fn h_index() -> Response {
    match WEB.get_file("index.html") {
        Some(f) => (
            StatusCode::OK,
            [(CONTENT_TYPE, "text/html; charset=utf-8"), (CACHE_CONTROL, "no-cache")],
            f.contents().to_vec(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn h_favicon() -> Response {
    match WEB.get_file("favicon.ico") {
        Some(f) => (
            StatusCode::OK,
            [(CONTENT_TYPE, "image/x-icon"), (CACHE_CONTROL, "public, max-age=86400")],
            f.contents().to_vec(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn h_static(AxPath(path): AxPath<String>) -> Response {
    let rel = path.trim_start_matches('/').replace('\\', "/");
    if rel.contains("..") {
        return StatusCode::NOT_FOUND.into_response();
    }
    match WEB.get_file(&rel) {
        Some(f) => (
            StatusCode::OK,
            [
                (CONTENT_TYPE, mime_of(&rel)),
                (CACHE_CONTROL, "public, max-age=3600"),
            ],
            f.contents().to_vec(),
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------------------------------------------------------------------------
// 文件服务（支持 Range）
// ---------------------------------------------------------------------------

pub async fn serve_file(path: &std::path::Path, headers: &HeaderMap, content_type: &str, cache: &str) -> Response {
    let Ok(md) = tokio::fs::metadata(path).await else {
        return err_json(StatusCode::NOT_FOUND, "文件不存在");
    };
    if !md.is_file() {
        return err_json(StatusCode::NOT_FOUND, "文件不存在");
    }
    let total = md.len();
    let range = headers.get(RANGE).and_then(|v| v.to_str().ok()).and_then(|s| parse_range(s, total));
    let (start, end) = match range {
        Some((s, e)) => (s, e),
        None => {
            if total == 0 {
                (0, 0)
            } else {
                (0, total - 1)
            }
        }
    };
    let partial = range.is_some();
    let len = if total == 0 { 0 } else { end.saturating_sub(start) + 1 };
    let mut file = match File::open(path).await {
        Ok(f) => f,
        Err(_) => return err_json(StatusCode::NOT_FOUND, "文件不存在"),
    };
    if start > 0 {
        if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
            return err_json(StatusCode::INTERNAL_SERVER_ERROR, "seek failed");
        }
    }
    let stream = ReaderStream::new(file.take(len));
    let body = Body::from_stream(stream);
    let mut resp = Response::builder()
        .status(if partial { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
        .header(CONTENT_TYPE, content_type)
        .header(ACCEPT_RANGES, "bytes")
        .header(CONTENT_LENGTH, len.to_string())
        .header(CACHE_CONTROL, cache)
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if partial {
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {}-{}/{}", start, end, total)) {
            resp.headers_mut().insert(CONTENT_RANGE, v);
        }
    }
    resp
}

fn parse_range(h: &str, total: u64) -> Option<(u64, u64)> {
    let h = h.trim();
    let rest = h.strip_prefix("bytes=")?;
    let first = rest.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if total == 0 {
        return None;
    }
    if a.is_empty() {
        // 后缀范围：最后 N 字节
        let n: u64 = b.trim().parse().ok()?;
        if n == 0 {
            return None;
        }
        let start = total.saturating_sub(n);
        return Some((start, total - 1));
    }
    let start: u64 = a.trim().parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if b.trim().is_empty() {
        total - 1
    } else {
        b.trim().parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

// ---------------------------------------------------------------------------
// 核心 API
// ---------------------------------------------------------------------------

async fn h_state(State(app): State<Arc<App>>) -> Response {
    let lib = &app.lib;
    let mut st = lib.store.state(!lib.mpv.is_empty(), !lib.ffprobe.is_empty(), !lib.ffmpeg.is_empty(), lib.scanning_count(), lib.thumbs_pending());
    st.lan = app.lan;
    ok_json(serde_json::to_value(st).unwrap_or(json!({})))
}

/// 退出服务：仅允许本机（回环地址）调用，供 Web 页面侧栏「退出」按钮使用。
/// 先正常返回响应，再触发 axum 优雅关闭；1.5 秒后兜底强退，避免预览/长连接拖住进程。
async fn h_shutdown(ConnectInfo(addr): ConnectInfo<SocketAddr>) -> Response {
    if !addr.ip().is_loopback() {
        return err_json(StatusCode::FORBIDDEN, "仅本机可退出服务");
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        crate::signal_shutdown();
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        std::process::exit(0);
    });
    ok_json(json!({ "ok": true, "message": "服务正在退出" }))
}

async fn h_storage(State(app): State<Arc<App>>) -> Response {
    ok_json(app.lib.store.storage_stats())
}

async fn h_tags_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "tags": app.lib.store.tags_overview()}))
}

async fn h_videos(State(app): State<Arc<App>>, RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let sort_key = {
        let s = q_first(&q, "sort");
        if s.is_empty() { "role".to_string() } else { s }
    };
    let dir = if q_first(&q, "dir") == "desc" { "desc".to_string() } else { "asc".to_string() };
    let page = parse_int_default(&q_first(&q, "page"), 1);
    let ps = parse_int_default(&q_first(&q, "pageSize"), DEFAULT_PAGE_SIZE);
    let mut nq = q.clone();
    nq.insert("sort".into(), vec![sort_key.clone()]);
    nq.insert("dir".into(), vec![dir.clone()]);
    nq.insert("page".into(), vec![page.to_string()]);
    nq.insert("pageSize".into(), vec![ps.to_string()]);
    let key = canonical_query(&nq);
    let ver = app.lib.store.version();
    {
        let vc = app.vc.lock().unwrap();
        if vc.0 == ver {
            if let Some(raw) = vc.1.get(&key) {
                return raw_bytes(raw.clone());
            }
        }
    }
    let f = Filters::from_query(&nq);
    let res = app.lib.store.query_page(f, &sort_key, &dir, page, ps);
    let raw = serde_json::to_vec(&res).unwrap_or_default();
    {
        let mut vc = app.vc.lock().unwrap();
        if vc.0 != ver {
            vc.0 = ver;
            vc.1.clear();
        }
        if vc.1.len() >= 96 {
            vc.1.clear();
        }
        vc.1.insert(key, raw.clone());
    }
    raw_bytes(raw)
}

fn raw_bytes(raw: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [(CONTENT_TYPE, "application/json; charset=utf-8"), (CACHE_CONTROL, "no-store")],
        raw,
    )
        .into_response()
}

async fn h_video_item(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    }
    match app.lib.store.query_item(&id) {
        Some(item) => ok_json(json!({"ok": true, "item": item})),
        None => err_json(StatusCode::NOT_FOUND, "视频不存在"),
    }
}

async fn h_browse(RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let path = q_first(&q, "path");
    let mut drives: Vec<String> = Vec::new();
    if cfg!(windows) {
        for c in b'A'..=b'Z' {
            let d = format!("{}:\\", c as char);
            if std::path::Path::new(&d).is_dir() {
                drives.push(d);
            }
        }
    } else {
        drives.push("/".into());
    }
    if path.is_empty() {
        return ok_json(json!({"ok": true, "path": "", "parent": "", "dirs": [], "drives": drives}));
    }
    let cleaned = path.trim_matches('"');
    let abs = abs_clean_path(cleaned);
    if !std::path::Path::new(&abs).is_dir() {
        return ok_json(json!({"ok": false, "error": format!("目录不存在：{}", abs)}));
    }
    let Ok(rd) = std::fs::read_dir(&abs) else {
        return ok_json(json!({"ok": false, "error": "没有权限访问该目录"}));
    };
    let mut dirs: Vec<(String, String)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !e.path().is_dir() || name.starts_with('.') || name.starts_with('$') {
            continue;
        }
        dirs.push((name.clone(), format!("{}\\{}", abs.trim_end_matches('\\'), name)));
    }
    dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    let dirs_json: Vec<Value> = dirs.into_iter().map(|(n, p)| json!({"name": n, "path": p})).collect();
    let parent = {
        let p = path_dir(&abs);
        if p == abs { String::new() } else { p }
    };
    ok_json(json!({"ok": true, "path": abs, "parent": parent, "dirs": dirs_json, "drives": drives}))
}

async fn h_thumb(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, headers: HeaderMap) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let p = app.lib.thumb_path(&id);
    if !p.exists() {
        return err_json(StatusCode::NOT_FOUND, "缩略图尚未生成");
    }
    serve_file(&p, &headers, "image/jpeg", "public, max-age=86400").await
}

async fn h_add_root(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let path = v["path"].as_str().unwrap_or("");
    match app.lib.store.add_root(path) {
        Ok(root) => {
            app.lib.enqueue_scan(&root.id);
            app.bump_ui();
            ok_json(json!({"ok": true, "root": root, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_delete_root(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_root_id(&id) {
        return bad("路径不存在");
    }
    match app.lib.store.remove_root(&id) {
        Ok(gone) => {
            for vid in gone {
                app.lib.remove_thumb(&vid);
                app.lib.remove_proxy(&vid);
                app.lib.remove_remux(&vid);
            }
            app.bump_ui();
            ok_json(json!({"ok": true, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_rescan(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let root = v["root"].as_str().unwrap_or("").to_string();
    match app.lib.rescan(&root) {
        Ok(()) => ok_json(json!({"ok": true, "version": app.lib.store.version()})),
        Err(e) => bad(e),
    }
}

async fn h_play(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let ids: Vec<String> = match v.get("filterQuery").and_then(|x| x.as_str()) {
        Some(fq) => {
            let q = parse_query(fq);
            let f = Filters::from_query(&q);
            let sort_key = {
                let s = q_first(&q, "sort");
                if s.is_empty() { "role".to_string() } else { s }
            };
            let dir = if q_first(&q, "dir") == "desc" { "desc".to_string() } else { "asc".to_string() };
            if v["scope"].as_str() == Some("page") {
                let page = v["page"].as_i64().unwrap_or(1);
                let ps = v["pageSize"].as_i64().unwrap_or(DEFAULT_PAGE_SIZE);
                let res = app.lib.store.query_page(f, &sort_key, &dir, page, ps);
                res.items.into_iter().map(|i| i.video.id).collect()
            } else {
                app.lib.store.matching_ids(f, &sort_key, &dir)
            }
        }
        None => v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default(),
    };
    let shuffle = v["shuffle"].as_bool().unwrap_or(false);
    match app.lib.open_mpv(&ids, shuffle) {
        Ok(n) => ok_json(json!({"ok": true, "count": n})),
        Err(e) => bad(e),
    }
}

async fn h_batch(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let action = v["action"].as_str().unwrap_or("");
    let tags: Vec<String> = v["tags"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    if ids.is_empty() {
        return bad("没有选择视频");
    }
    if action == "delete" {
        let _ = app.lib.create_backup("pre-delete", "");
        let mode = v["mode"].as_str().unwrap_or("recycle");
        match app.lib.delete_videos(&ids, mode) {
            Ok((deleted, failed)) => {
                app.bump_ui();
                ok_json(json!({"ok": true, "deleted": deleted.len(), "failed": failed, "version": app.lib.store.version()}))
            }
            Err(e) => bad(e),
        }
    } else {
        match app.lib.store.batch(&ids, action, &tags) {
            Ok((affected, ver)) => {
                app.bump_ui();
                ok_json(json!({"ok": true, "affected": affected, "version": ver}))
            }
            Err(e) => bad(e),
        }
    }
}

async fn h_favorite(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let val = v["value"].as_bool().unwrap_or(false);
    match app.lib.store.set_favorite(&id, val) {
        Ok(ver) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_checkin(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let val = v["value"].as_bool().unwrap_or(false);
    match app.lib.store.set_checkin(&id, val) {
        Ok(ver) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_video_tags(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let add: Vec<String> = v["add"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let remove: Vec<String> = v["remove"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let replace: Option<Vec<String>> = v.get("tags").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|y| y.as_str().map(|s| s.to_string())).collect());
    match app.lib.store.update_tags(&id, &add, &remove, replace.as_deref()) {
        Ok((tags, ver)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": ver, "tags": tags}))
        }
        Err(e) => bad(e),
    }
}

async fn h_mark_resolve(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.resolve_mark(&id, v["mark"].as_str().unwrap_or(""), v["action"].as_str().unwrap_or("")) {
        Ok(ver) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_tag_rename(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.rename_tag(v["from"].as_str().unwrap_or(""), v["to"].as_str().unwrap_or("")) {
        Ok((merged, ver)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "merged": merged, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_tag_delete(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.delete_tag(v["name"].as_str().unwrap_or("")) {
        Ok((affected, ver)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "affected": affected, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_video_progress(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let pos = v["position"].as_f64().unwrap_or(0.0);
    let dur = v["duration"].as_f64().unwrap_or(0.0);
    let ended = v["ended"].as_bool().unwrap_or(false);
    app.lib.store.update_progress(&id, pos, dur, ended);
    ok_json(json!({"ok": true, "version": app.lib.store.version()}))
}

async fn h_ids(State(app): State<Arc<App>>, RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let f = Filters::from_query(&q);
    let sort_key = {
        let s = q_first(&q, "sort");
        if s.is_empty() { "role".to_string() } else { s }
    };
    let dir = if q_first(&q, "dir") == "desc" { "desc".to_string() } else { "asc".to_string() };
    let ids: Vec<String> = if q_first(&q, "scope") == "page" {
        let page = parse_int_default(&q_first(&q, "page"), 1);
        let ps = parse_int_default(&q_first(&q, "pageSize"), DEFAULT_PAGE_SIZE);
        app.lib.store.query_page(f, &sort_key, &dir, page, ps).items.into_iter().map(|i| i.video.id).collect()
    } else {
        app.lib.store.matching_ids(f, &sort_key, &dir)
    };
    let total = ids.len();
    ok_json(json!({"ok": true, "ids": ids, "total": total}))
}

async fn h_marks_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "marks": app.lib.store.marks_overview()}))
}

async fn h_mark_resolve_all(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.resolve_mark_all(v["mark"].as_str().unwrap_or(""), v["action"].as_str().unwrap_or("")) {
        Ok((affected, ver)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "affected": affected, "version": ver}))
        }
        Err(e) => bad(e),
    }
}

async fn h_smartview_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "smart_views": app.lib.store.smart_views()}))
}

async fn h_smartview_add(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.add_smart_view(v["name"].as_str().unwrap_or(""), v["query"].as_str().unwrap_or("")) {
        Ok(sv) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "smart_view": sv, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_smartview_delete(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.delete_smart_view(v["id"].as_str().unwrap_or("")) {
        Ok(()) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "collections": app.lib.store.collections()}))
}

async fn h_collection_add(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    match app.lib.store.add_collection(v["name"].as_str().unwrap_or(""), &ids) {
        Ok((col, added)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "collection": {"id": col.id, "name": col.name, "added": added}, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_add_items(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    match app.lib.store.add_to_collection(v["id"].as_str().unwrap_or(""), &ids) {
        Ok((added, count)) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "added": added, "count": count, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_remove_items(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    match app.lib.store.remove_from_collection(v["id"].as_str().unwrap_or(""), &ids) {
        Ok(removed) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "removed": removed, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_rename(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.rename_collection(v["id"].as_str().unwrap_or(""), v["name"].as_str().unwrap_or("")) {
        Ok(()) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_group_rename(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let name = v["name"].as_str().unwrap_or("");
    match app.lib.store.rename_collection_group(v["group"].as_str().unwrap_or(""), name) {
        Ok(renamed) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "renamed": renamed, "group": name.trim(), "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_delete(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    match app.lib.store.delete_collection(v["id"].as_str().unwrap_or("")) {
        Ok(()) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_reorder(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    match app.lib.store.collection_reorder(v["name"].as_str().unwrap_or(""), &ids) {
        Ok(()) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_collection_m3u(State(app): State<Arc<App>>, RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let name = q_first(&q, "name");
    match app.lib.store.collection_m3u(&name) {
        Ok(body) => (
            StatusCode::OK,
            [
                (CONTENT_TYPE, "audio/x-mpegurl; charset=utf-8"),
                (CONTENT_DISPOSITION, "attachment; filename=\"collection.m3u8\""),
            ],
            body,
        )
            .into_response(),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn h_ensure_proxy(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let _: Value = parse_body(&body).unwrap_or(Value::Null);
    match app.lib.ensure_proxy(&id) {
        Ok((status, pct)) => ok_json(json!({"ok": true, "status": status, "percent": pct})),
        Err(e) => bad(e),
    }
}

async fn h_cancel_proxy(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    ok_json(json!({"ok": true, "canceled": app.lib.cancel_proxy(&id)}))
}

async fn h_proxy_status(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let (status, pct) = app.lib.proxy_status(&id);
    ok_json(json!({"ok": true, "status": status, "percent": pct}))
}

async fn h_proxy_file(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, headers: HeaderMap) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let p = app.lib.proxy_path(&id);
    if !p.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return err_json(StatusCode::NOT_FOUND, "代理尚未生成");
    }
    serve_file(&p, &headers, "video/mp4", "no-store").await
}

async fn h_ensure_remux(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let _: Value = parse_body(&body).unwrap_or(Value::Null);
    match app.lib.ensure_remux(&id) {
        Ok((status, pct)) => ok_json(json!({"ok": true, "status": status, "percent": pct})),
        Err(e) => bad(e),
    }
}

async fn h_remux_status(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return bad("视频不存在");
    }
    let (status, pct) = app.lib.remux_status(&id);
    ok_json(json!({"ok": true, "status": status, "percent": pct}))
}

async fn h_remux_file(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, headers: HeaderMap) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let p = app.lib.remux_path(&id);
    if !p.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return err_json(StatusCode::NOT_FOUND, "换封装文件尚未生成");
    }
    serve_file(&p, &headers, "video/mp4", "no-store").await
}

async fn h_orig_file(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, headers: HeaderMap) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let Some(v) = app.lib.store.get_video(&id) else {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    };
    let p = std::path::PathBuf::from(&v.path);
    if !p.exists() {
        return err_json(StatusCode::NOT_FOUND, "视频文件不存在");
    }
    let ct = match path_ext(&v.path).to_lowercase().as_str() {
        ".mp4" | ".m4v" => "video/mp4",
        ".webm" => "video/webm",
        ".mkv" => "video/x-matroska",
        ".mov" => "video/quicktime",
        _ => "application/octet-stream",
    };
    serve_file(&p, &headers, ct, "no-store").await
}

async fn h_video_rename(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    }
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let _ = app.lib.create_backup("pre-rename", "");
    match app.lib.rename_video(&id, v["name"].as_str().unwrap_or("")) {
        Ok(item) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "item": item, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_video_delete(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    }
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let mode = {
        let m = v["mode"].as_str().unwrap_or("");
        if m.is_empty() { "recycle".to_string() } else { m.to_string() }
    };
    let _ = app.lib.create_backup("pre-delete", "");
    match app.lib.delete_videos(&[id], &mode) {
        Ok((deleted, failed)) => {
            if let Some(f) = failed.first() {
                return bad(f["error"].as_str().unwrap_or("删除失败"));
            }
            if deleted.is_empty() {
                return bad("删除失败");
            }
            app.bump_ui();
            ok_json(json!({"ok": true, "deleted": true, "mode": mode, "version": app.lib.store.version()}))
        }
        Err(e) => bad(e),
    }
}

async fn h_video_reveal(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    }
    let Some(v) = app.lib.store.get_video(&id) else {
        return err_json(StatusCode::NOT_FOUND, "视频不存在");
    };
    match app.lib.reveal(&v.path) {
        Ok(dir) => ok_json(json!({"ok": true, "dir": dir})),
        Err(e) => bad(e),
    }
}

async fn h_reparse(State(app): State<Arc<App>>) -> Response {
    let _ = app.lib.create_backup("pre-reparse", "");
    let n = app.lib.store.reparse_all();
    app.bump_ui();
    ok_json(json!({"ok": true, "affected": n, "version": app.lib.store.version()}))
}

async fn h_ignored_list(State(app): State<Arc<App>>) -> Response {
    let items = app.lib.store.list_ignored();
    let total = items.len();
    ok_json(json!({"ok": true, "items": items, "total": total}))
}

async fn h_ignored_restore(State(app): State<Arc<App>>, body: axum::body::Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let paths: Vec<String> = v["paths"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let n = app.lib.restore_ignored(&paths);
    app.bump_ui();
    ok_json(json!({"ok": true, "restored": n, "version": app.lib.store.version()}))
}

async fn h_meta(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, body: axum::body::Bytes) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let rating = v.get("rating").and_then(|x| x.as_i64());
    let note = v.get("note").and_then(|x| x.as_str());
    match app.lib.store.set_meta(&id, rating, note) {
        Ok(item) => {
            app.bump_ui();
            ok_json(json!({"ok": true, "item": item, "version": app.lib.store.version()}))
        }
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn h_related(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    ok_json(json!({"ok": true, "groups": app.lib.store.related(&id)}))
}

async fn h_subs_list(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    match app.lib.list_subs(&id) {
        Ok(tracks) => ok_json(json!({"ok": true, "tracks": tracks})),
        Err(e) => err_json(StatusCode::NOT_FOUND, e),
    }
}

async fn h_subtitle(State(app): State<Arc<App>>, AxPath(id): AxPath<String>, RawQuery(raw): RawQuery) -> Response {
    if !is_video_id(&id) {
        return err_json(StatusCode::NOT_FOUND, "not found");
    }
    let q = parse_q(&raw);
    let track = q_first(&q, "track");
    match app.lib.subtitle_vtt(&id, &track) {
        Ok(raw) => (
            StatusCode::OK,
            [(CONTENT_TYPE, "text/vtt; charset=utf-8"), (CACHE_CONTROL, "no-store")],
            raw,
        )
            .into_response(),
        Err(e) => bad(e),
    }
}

pub fn _unused(_: &RenameRuleOpts, _: fn() -> Option<Arc<Library>>) {}
