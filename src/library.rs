use crate::jobs::{JobFn, JobManager};
use crate::model::*;
use crate::parser;
use crate::store::*;
use crate::util::*;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::mpsc;

const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "flv", "m4v", "wmv", "ts", "m2ts", "mpg", "mpeg", "3gp",
];

pub fn is_video_ext(ext: &str) -> bool {
    let e = ext.trim_start_matches('.').to_lowercase();
    VIDEO_EXTS.contains(&e.as_str())
}

fn skip_dir(name: &str) -> bool {
    let low = name.to_lowercase();
    matches!(
        low.as_str(),
        "$recycle.bin" | "system volume information" | "node_modules" | ".git" | "__pycache__" | ".thumbnails" | "data" | "cache"
    ) || name.starts_with('.') || name.starts_with('$')
}

fn find_exe(env_name: &str, names: &[&str], extra: &[&str]) -> String {
    if let Ok(v) = std::env::var(env_name) {
        if !v.is_empty() && Path::new(&v).exists() {
            return prefer_exe_sibling(&v);
        }
    }
    let path_var = std::env::var("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        for n in names {
            for suffix in [".exe", ".com", ""] {
                let cand = dir.join(format!("{}{}", n, suffix));
                if cand.is_file() {
                    return prefer_exe_sibling(&cand.to_string_lossy());
                }
            }
        }
    }
    for c in extra {
        if Path::new(c).exists() {
            return prefer_exe_sibling(c);
        }
    }
    String::new()
}

fn prefer_exe_sibling(p: &str) -> String {
    let lower = p.to_lowercase();
    if lower.ends_with(".com") {
        let exe = format!("{}.exe", &p[..p.len() - 4]);
        if Path::new(&exe).exists() {
            return exe;
        }
    }
    p.to_string()
}

#[derive(Clone, Default)]
pub struct TaskState {
    pub status: String,
    pub percent: i64,
    pub canceled: bool,
    pub pid: Option<u32>,
}

#[derive(Clone, Debug)]
struct ScanCandidate {
    path: String,
    ext: String,
    size: i64,
    mtime: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ProbeResult {
    pub w: i64,
    pub h: i64,
    pub duration: f64,
    pub fps: f64,
    pub codec: String,
    pub codec_tag: String,
    pub audio_codec: String,
    pub sub_tracks: Vec<SubTrack>,
}

pub struct Library {
    pub base_dir: PathBuf,
    pub data_dir: PathBuf,
    pub thumb_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub proxy_dir: PathBuf,
    pub remux_dir: PathBuf,
    pub subs_dir: PathBuf,
    pub store: Arc<Store>,
    pub mpv: String,
    pub ffprobe: String,
    pub ffmpeg: String,
    pub jobs: Arc<JobManager>,
    scanning: AtomicI64,
    scan_tx: mpsc::UnboundedSender<String>,
    thumb_tx: mpsc::UnboundedSender<String>,
    thumb_pending: Mutex<HashSet<String>>,
    proxy_tasks: Arc<Mutex<HashMap<String, TaskState>>>,
    proxy_tx: mpsc::UnboundedSender<String>,
    remux_tasks: Arc<Mutex<HashMap<String, TaskState>>>,
    remux_tx: mpsc::UnboundedSender<String>,
    mutated: Mutex<HashMap<String, f64>>,
    tmp_seq: AtomicU64,
}

impl Library {
    pub fn new(base_dir: PathBuf) -> std::io::Result<Arc<Library>> {
        let data_dir = base_dir.join("data");
        let thumb_dir = data_dir.join("thumbs");
        let tmp_dir = data_dir.join("tmp");
        let proxy_dir = data_dir.join("proxy");
        let remux_dir = data_dir.join("remux");
        let subs_dir = data_dir.join("subs");
        for d in [&data_dir, &thumb_dir, &tmp_dir, &proxy_dir, &remux_dir, &subs_dir] {
            fs::create_dir_all(d)?;
        }
        let store = Store::new(&base_dir)?;
        let mpv = find_exe("MPV_EXE", &["mpv"], &[r"C:\Users\yzx\scoop\apps\mpv\current\mpv.exe", r"C:\Program Files\mpv\mpv.exe"]);
        let ffprobe = find_exe("FFPROBE_EXE", &["ffprobe"], &[r"C:\Users\yzx\scoop\apps\ffmpeg\current\bin\ffprobe.exe", r"C:\ffmpeg\bin\ffprobe.exe"]);
        let ffmpeg = find_exe("FFMPEG_EXE", &["ffmpeg"], &[r"C:\Users\yzx\scoop\apps\ffmpeg\current\bin\ffmpeg.exe", r"C:\ffmpeg\bin\ffmpeg.exe"]);
        let (scan_tx, mut scan_rx) = mpsc::unbounded_channel::<String>();
        let (thumb_tx, mut thumb_rx) = mpsc::unbounded_channel::<String>();
        let (proxy_tx, mut proxy_rx) = mpsc::unbounded_channel::<String>();
        let (remux_tx, mut remux_rx) = mpsc::unbounded_channel::<String>();
        let jobs = JobManager::new();
        let lib = Arc::new(Library {
            base_dir: base_dir.clone(),
            data_dir,
            thumb_dir,
            tmp_dir,
            proxy_dir,
            remux_dir,
            subs_dir,
            store: store.clone(),
            mpv,
            ffprobe,
            ffmpeg,
            jobs,
            scanning: AtomicI64::new(0),
            scan_tx,
            thumb_tx,
            thumb_pending: Mutex::new(HashSet::new()),
            proxy_tasks: Arc::new(Mutex::new(HashMap::new())),
            proxy_tx,
            remux_tasks: Arc::new(Mutex::new(HashMap::new())),
            remux_tx,
            mutated: Mutex::new(HashMap::new()),
            tmp_seq: AtomicU64::new(0),
        });

        // 扫描 worker
        {
            let lib = lib.clone();
            tokio::spawn(async move {
                while let Some(rid) = scan_rx.recv().await {
                    lib.scanning.fetch_add(1, Ordering::SeqCst);
                    let l2 = lib.clone();
                    let res = tokio::task::spawn_blocking(move || l2.scan_root(&rid)).await;
                    if let Err(e) = res {
                        eprintln!("[scan] error: {}", e);
                    }
                    lib.scanning.fetch_sub(1, Ordering::SeqCst);
                }
            });
        }
        // 缩略图队列：单 worker（每个任务内部是外部 ffmpeg 进程，串行已足够且避免 Windows 拉起失败）
        {
            let lib = lib.clone();
            tokio::spawn(async move {
                while let Some(id) = thumb_rx.recv().await {
                    lib.thumb_pending.lock().unwrap().remove(&id);
                    let l2 = lib.clone();
                    let id2 = id.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let _ = l2.make_thumb(&id2);
                    })
                    .await;
                }
            });
        }
        // 代理转码 worker
        {
            let lib = lib.clone();
            tokio::spawn(async move {
                while let Some(id) = proxy_rx.recv().await {
                    lib.make_proxy(&id).await;
                    lib.evict_cache_if_needed();
                }
            });
        }
        // 换封装 worker
        {
            let lib = lib.clone();
            tokio::spawn(async move {
                while let Some(id) = remux_rx.recv().await {
                    lib.make_remux(&id).await;
                }
            });
        }
        // 启动时扫描已有根目录
        for rid in lib.store.root_ids() {
            lib.enqueue_scan(&rid);
        }
        Ok(lib)
    }

    // ---------- 扫描 ----------

    pub fn scanning_count(&self) -> i64 {
        self.scanning.load(Ordering::SeqCst)
    }

    pub fn thumbs_pending(&self) -> i64 {
        self.thumb_pending.lock().unwrap().len() as i64
    }

    pub fn enqueue_scan(&self, root_id: &str) {
        let _ = self.scan_tx.send(root_id.to_string());
    }

    pub fn rescan(&self, root_id: &str) -> Result<(), String> {
        if !root_id.is_empty() {
            if self.store.get_root(root_id).is_none() {
                return Err("路径不存在".into());
            }
            self.enqueue_scan(root_id);
            return Ok(());
        }
        for rid in self.store.root_ids() {
            self.enqueue_scan(&rid);
        }
        Ok(())
    }

    fn collect_candidates(dir: &Path, out: &mut Vec<ScanCandidate>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if skip_dir(&name) {
                    continue;
                }
                Self::collect_candidates(&path, out);
            } else if ft.is_file() {
                let ext = path_ext(&name).trim_start_matches('.').to_lowercase();
                if !is_video_ext(&ext) {
                    continue;
                }
                let Ok(md) = e.metadata() else { continue };
                let mtime = md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                out.push(ScanCandidate {
                    path: path.to_string_lossy().to_string(),
                    ext,
                    size: md.len() as i64,
                    mtime,
                });
            }
        }
    }

    fn rel_dir_of(root_path: &str, file_path: &str) -> String {
        let rp = norm_path(root_path);
        let fp = norm_path(file_path);
        let dir = path_dir(&fp);
        if dir == rp {
            return String::new();
        }
        let rp_s = rp.trim_end_matches('\\').to_string();
        if fp.starts_with(&(rp_s.clone() + "\\")) {
            return dir[rp_s.len() + 1..].to_string();
        }
        String::new()
    }

    fn scan_root(&self, root_id: &str) {
        let Some(root) = self.store.get_root(root_id) else { return };
        let root_path = root.path.clone();
        if !Path::new(&root_path).is_dir() {
            return;
        }
        let scan_start = now_float();
        let mut cands = Vec::new();
        Self::collect_candidates(Path::new(&root_path), &mut cands);
        let mut seen: HashSet<String> = HashSet::new();
        let mut dirty = false;
        let mut count = 0i64;
        let mut jobs: Vec<ScanCandidate> = Vec::new();
        for c in cands {
            if self.store.is_ignored(&c.path) {
                continue;
            }
            let id = vid_of(&c.path);
            seen.insert(id.clone());
            let existing = self.store.get_video(&id);
            match existing {
                Some(v) if v.size == c.size && (v.mtime - c.mtime).abs() < 0.001 => {
                    if !v.probe_ok || v.w <= 0 || v.fps <= 0.0 {
                        jobs.push(c);
                        continue;
                    }
                    let mut v = v;
                    if self.refresh_existing(&mut v, &c.path, root_id, &root_path) {
                        self.store.put_video(v, false);
                        dirty = true;
                    }
                    if !self.store.has_thumb(&id) {
                        self.enqueue_thumb(&id);
                    }
                }
                _ => jobs.push(c),
            }
        }
        // 探测并入 库
        for c in jobs {
            let id = vid_of(&c.path);
            if !Path::new(&c.path).exists() {
                seen.remove(&id);
                continue;
            }
            let pr = self.probe(&c.path).unwrap_or_default();
            let ok = pr.w >= 0 && (pr.w > 0 || pr.h > 0 || pr.duration > 0.0);
            let existing = self.store.get_video(&id);
            if let Some(mut v) = existing {
                if v.size == c.size && (v.mtime - c.mtime).abs() < 0.001 {
                    let mut changed = self.refresh_existing(&mut v, &c.path, root_id, &root_path);
                    if ok {
                        if !v.probe_ok
                            || v.w != pr.w
                            || v.h != pr.h
                            || (v.fps - pr.fps).abs() > 1e-9
                            || (v.duration - pr.duration).abs() > 1e-9
                            || v.codec != pr.codec
                            || v.codec_tag != pr.codec_tag
                        {
                            v.w = pr.w;
                            v.h = pr.h;
                            v.fps = pr.fps;
                            v.duration = pr.duration;
                            v.codec = pr.codec.clone();
                            v.codec_tag = pr.codec_tag.clone();
                            v.probe_ok = true;
                            let q = parser::quality_from_dims(pr.w, pr.h);
                            if !q.is_empty() && q != "其它" && v.quality != q {
                                v.quality = q;
                            }
                            changed = true;
                        }
                    }
                    if changed {
                        self.store.put_video(v, false);
                        dirty = true;
                        count += 1;
                        if count % 50 == 0 {
                            self.store.touch();
                        }
                    }
                    if !self.store.has_thumb(&id) {
                        self.enqueue_thumb(&id);
                    }
                    continue;
                }
            }
            self.ingest_new(root_id, &root_path, &c, &pr, ok);
            dirty = true;
            count += 1;
            if count % 50 == 0 {
                self.store.touch();
            }
        }
        // 磁盘上消失的文件
        let mut gone: Vec<String> = Vec::new();
        for id in self.store.video_ids_by_root(root_id) {
            let exists_on_disk = self.store.get_video(&id).map(|v| Path::new(&v.path).exists()).unwrap_or(false);
            if seen.contains(&id) && exists_on_disk {
                continue;
            }
            if self.is_recently_mutated(&id, scan_start) {
                continue;
            }
            self.store.orphan_video(&id);
            gone.push(id);
        }
        self.prune_mutated(now_float() - 600.0);
        if !gone.is_empty() || dirty {
            self.store.touch();
        }
        for id in &gone {
            self.remove_thumb(id);
            self.remove_proxy(id);
            self.remove_remux(id);
        }
        if !gone.is_empty() {
            self.store.cleanup_collections();
        }
        for id in self.store.video_ids_by_root(root_id) {
            if !self.store.has_thumb(&id) {
                self.enqueue_thumb(&id);
            }
        }
    }

    fn refresh_existing(&self, v: &mut Video, full_path: &str, root_id: &str, root_path: &str) -> bool {
        let mut changed = false;
        if v.root_id != root_id {
            v.root_id = root_id.to_string();
            changed = true;
        }
        let parents = parser::parent_dirs_of(full_path, root_path);
        if v.parser_ver < PARSER_VERSION {
            let stem = file_stem(&path_file_name(full_path));
            let fin = parser::finalize_parsed(&parser::parse_filename(&stem, &parents), v.w, v.h);
            apply_final(v, &fin);
            changed = true;
        }
        let raw_author = parser::extract_author(&parents, root_path);
        let rules = self.store.mu.read().unwrap().author_rules.clone();
        let author = apply_author_rules(rules.as_ref(), &raw_author);
        if v.author != author {
            v.author = author;
            changed = true;
        }
        changed
    }

    fn ingest_new(&self, root_id: &str, root_path: &str, c: &ScanCandidate, pr: &ProbeResult, ok: bool) {
        let id = vid_of(&c.path);
        let name = path_file_name(&c.path);
        let stem = file_stem(&name);
        let parents = parser::parent_dirs_of(&c.path, root_path);
        let fin = parser::finalize_parsed(&parser::parse_filename(&stem, &parents), pr.w, pr.h);
        let rules = self.store.mu.read().unwrap().author_rules.clone();
        let raw_author = parser::extract_author(&parents, root_path);
        let mut v = Video {
            id: id.clone(),
            path: c.path.clone(),
            root_id: root_id.to_string(),
            name: name.clone(),
            rel_dir: Self::rel_dir_of(root_path, &c.path),
            ext: c.ext.clone(),
            num: fin.num,
            role: fin.role.clone(),
            author: apply_author_rules(rules.as_ref(), &raw_author),
            artist: fin.artist.clone(),
            song: fin.song.clone(),
            title: if fin.title.is_empty() { stem.clone() } else { fin.title.clone() },
            quality: fin.quality.clone(),
            variant: fin.variant.clone(),
            variant_codes: fin.variant_codes.clone(),
            batch: fin.batch.clone(),
            work_month: fin.work_month.clone(),
            flags: fin.flags.clone(),
            marks: fin.marks.clone(),
            ignored_marks: fin.ignored_marks.clone(),
            tags: Vec::new(),
            w: pr.w,
            h: pr.h,
            fps: pr.fps,
            duration: pr.duration,
            codec: pr.codec.clone(),
            codec_tag: pr.codec_tag.clone(),
            size: c.size,
            mtime: c.mtime,
            added: now_float(),
            status: "unwatched".into(),
            probe_ok: ok,
            parser_ver: PARSER_VERSION,
            proxy_ver: 0,
            ..Default::default()
        };
        if let Some(existing) = self.store.get_video(&id) {
            v.added = existing.added;
            v.favorite = existing.favorite;
            v.status = existing.status;
            v.progress = existing.progress;
            v.play_count = existing.play_count;
            v.last_played = existing.last_played;
            v.thumb_ver = existing.thumb_ver;
            v.tags = existing.tags;
            v.rating = existing.rating;
            v.note = existing.note;
            v.watch_later = existing.watch_later;
            v.watch_later_at = existing.watch_later_at;
        }
        self.store.put_video(v, false);
        self.remove_thumb(&id);
        self.remove_proxy(&id);
        self.remove_remux(&id);
        self.enqueue_thumb(&id);
    }

    // ---------- 探测 ----------

    pub fn parse_fraction(s: &str) -> f64 {
        let s = s.trim();
        if s.is_empty() {
            return 0.0;
        }
        if let Some((a, b)) = s.split_once('/') {
            let a: f64 = a.parse().unwrap_or(0.0);
            let b: f64 = b.parse().unwrap_or(0.0);
            return if b != 0.0 { a / b } else { 0.0 };
        }
        s.parse().unwrap_or(0.0)
    }

    pub fn probe(&self, path: &str) -> Option<ProbeResult> {
        if self.ffprobe.is_empty() {
            return None;
        }
        for attempt in 0..2 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            let mut cmd = std::process::Command::new(&self.ffprobe);
            cmd.args([
                "-v",
                "error",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
                path,
            ]);
            hide_console(&mut cmd);
            let out = cmd.output();
            let Ok(out) = out else { continue };
            if !out.status.success() {
                continue;
            }
            let Ok(doc) = serde_json::from_slice::<Value>(&out.stdout) else { continue };
            let streams = doc["streams"].as_array().cloned().unwrap_or_default();
            let Some(vs) = streams
                .iter()
                .find(|s| s["codec_type"].as_str() == Some("video"))
            else {
                continue;
            };
            let w = vs["width"].as_i64().unwrap_or(0);
            let h = vs["height"].as_i64().unwrap_or(0);
            let mut fps = Self::parse_fraction(vs["r_frame_rate"].as_str().unwrap_or(""));
            if fps <= 0.0 {
                fps = Self::parse_fraction(vs["avg_frame_rate"].as_str().unwrap_or(""));
            }
            let dur = doc["format"]["duration"]
                .as_str()
                .and_then(|s| s.trim().parse::<f64>().ok())
                .or_else(|| doc["format"]["duration"].as_f64())
                .unwrap_or(0.0);
            let codec = vs["codec_name"].as_str().unwrap_or("").to_string();
            let codec_tag = vs["codec_tag_string"].as_str().unwrap_or("").to_string();
            let audio_codec = streams
                .iter()
                .find(|s| s["codec_type"].as_str() == Some("audio"))
                .and_then(|s| s["codec_name"].as_str())
                .unwrap_or("")
                .to_string();
            let mut sub_tracks = Vec::new();
            for s in streams.iter().filter(|s| s["codec_type"].as_str() == Some("subtitle")) {
                let tags = &s["tags"];
                sub_tracks.push(SubTrack {
                    idx: s["index"].as_i64().unwrap_or(0),
                    codec: s["codec_name"].as_str().unwrap_or("").to_string(),
                    lang: tags["language"].as_str().unwrap_or("").to_string(),
                    title: tags["title"].as_str().unwrap_or("").to_string(),
                    forced: s["disposition"]["forced"].as_i64().unwrap_or(0) == 1,
                    default: s["disposition"]["default"].as_i64().unwrap_or(0) == 1,
                    source: "embed".into(),
                    ext: String::new(),
                });
            }
            return Some(ProbeResult {
                w,
                h,
                duration: dur,
                fps: (fps * 1000.0).round() / 1000.0,
                codec,
                codec_tag,
                audio_codec,
                sub_tracks,
            });
        }
        None
    }

    // ---------- 缩略图 ----------

    pub fn thumb_path(&self, id: &str) -> PathBuf {
        self.thumb_dir.join(format!("{}.jpg", id))
    }

    pub fn remove_thumb(&self, id: &str) {
        let _ = fs::remove_file(self.thumb_path(id));
        self.store.forget_thumb(id);
    }

    pub fn enqueue_thumb(&self, id: &str) {
        {
            let mut p = self.thumb_pending.lock().unwrap();
            if p.contains(id) {
                return;
            }
            p.insert(id.to_string());
        }
        if self.thumb_tx.send(id.to_string()).is_err() {
            self.thumb_pending.lock().unwrap().remove(id);
        }
    }

    fn make_thumb(&self, id: &str) -> bool {
        let Some(v) = self.store.get_video(id) else { return false };
        if !Path::new(&v.path).exists() {
            return false;
        }
        let dst = self.thumb_path(id);
        if dst.exists() && dst.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            self.store.thumb_done(id);
            return true;
        }
        let seq = self.tmp_seq.fetch_add(1, Ordering::SeqCst);
        let tmp = self.tmp_dir.join(format!("thumb-{}-{}.jpg", id, seq));
        let dur = v.duration.max(1.0);
        let candidates = [dur * 0.25, dur * 0.5, dur * 0.1, 1.0];
        let mut ok = false;
        for t in candidates {
            if self.ffmpeg.is_empty() {
                break;
            }
            let t_str = format!("{:.2}", t.min(dur * 0.9).max(0.0));
            let mut cmd = std::process::Command::new(&self.ffmpeg);
            cmd.args([
                "-y", "-hide_banner", "-loglevel", "error", "-ss", &t_str, "-i", &v.path,
                "-frames:v", "1", "-vf", "scale=320:-2", "-q:v", "4", "-f", "image2",
            ])
            .arg(&tmp)
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            hide_console(&mut cmd);
            let out = cmd.status();
            if let Ok(st) = out {
                if st.success() && tmp.metadata().map(|m| m.len() > 1000).unwrap_or(false) {
                    ok = true;
                    break;
                }
            }
        }
        if !ok && !self.mpv.is_empty() {
            let t_str = format!("{:.2}", (dur * 0.25).min(dur * 0.9).max(0.0));
            let mut cmd = std::process::Command::new(&self.mpv);
            cmd.args(["--no-config", "--really-quiet", "--frames=1", "--vo=image", &format!("--start={}", t_str), &format!("--o={}", tmp.to_string_lossy()), "--vf=scale=320:-2"])
                .arg(&v.path)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            hide_console(&mut cmd);
            let out = cmd.status();
            if let Ok(st) = out {
                if st.success() && tmp.metadata().map(|m| m.len() > 1000).unwrap_or(false) {
                    ok = true;
                }
            }
        }
        if ok {
            if fs::rename(&tmp, &dst).is_ok() {
                self.store.thumb_done(id);
                return true;
            }
        }
        let _ = fs::remove_file(&tmp);
        false
    }

    // ---------- 媒体缓存路径 ----------

    pub fn proxy_path(&self, id: &str) -> PathBuf {
        self.proxy_dir.join(format!("{}.mp4", id))
    }
    pub fn remux_path(&self, id: &str) -> PathBuf {
        self.remux_dir.join(format!("{}.mp4", id))
    }

    pub fn remove_proxy(&self, id: &str) {
        let _ = fs::remove_file(self.proxy_path(id));
        self.store.reset_proxy(id);
    }

    pub fn remove_remux(&self, id: &str) {
        let _ = fs::remove_file(self.remux_path(id));
    }

    pub fn proxy_status(&self, id: &str) -> (String, i64) {
        if self.store.get_video(id).is_none() {
            return ("none".into(), 0);
        }
        if self.proxy_path(id).metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return ("ready".into(), 100);
        }
        let tasks = self.proxy_tasks.lock().unwrap();
        if let Some(t) = tasks.get(id) {
            return ("pending".into(), t.percent);
        }
        ("none".into(), 0)
    }

    pub fn ensure_proxy(&self, id: &str) -> Result<(String, i64), String> {
        let v = self.store.get_video(id).ok_or_else(|| "视频不存在".to_string())?;
        if !Path::new(&v.path).exists() {
            return Err("视频文件不存在".into());
        }
        if self.ffmpeg.is_empty() {
            return Err("未找到 ffmpeg，无法生成页面播放版，请用 mpv 播放原画".into());
        }
        if self.proxy_path(id).metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(("ready".into(), 100));
        }
        {
            let mut tasks = self.proxy_tasks.lock().unwrap();
            if let Some(t) = tasks.get_mut(id) {
                if t.canceled {
                    t.canceled = false;
                }
                return Ok(("pending".into(), t.percent));
            }
            tasks.insert(id.to_string(), TaskState { status: "queued".into(), percent: 0, canceled: false, pid: None });
        }
        let _ = self.proxy_tx.send(id.to_string());
        Ok(("queued".into(), 0))
    }

    pub fn cancel_proxy(&self, id: &str) -> bool {
        let mut tasks = self.proxy_tasks.lock().unwrap();
        if let Some(t) = tasks.get_mut(id) {
            t.canceled = true;
            if let Some(pid) = t.pid {
                kill_process_tree(pid);
            }
            return true;
        }
        false
    }

    async fn make_proxy(&self, id: &str) {
        let finish = |lib: &Library| {
            lib.proxy_tasks.lock().unwrap().remove(id);
        };
        let Some(v) = self.store.get_video(id) else { finish(self); return };
        if !Path::new(&v.path).exists() {
            finish(self);
            return;
        }
        if self.proxy_tasks.lock().unwrap().get(id).map(|t| t.canceled).unwrap_or(false) {
            finish(self);
            return;
        }
        let dst = self.proxy_path(id);
        let seq = self.tmp_seq.fetch_add(1, Ordering::SeqCst);
        let tmp = self.proxy_dir.join(format!("{}.{}.tmp.mp4", id, seq));
        self.set_proxy_progress(id, 1);
        let mut ok = self.run_transcode(&v.path, &tmp, v.duration, id, v.h, true).await;
        if !ok {
            let _ = fs::remove_file(&tmp);
            let canceled = self.proxy_tasks.lock().unwrap().get(id).map(|t| t.canceled).unwrap_or(false);
            if canceled {
                finish(self);
                return;
            }
            ok = self.run_transcode(&v.path, &tmp, v.duration, id, v.h, false).await;
        }
        if ok {
            let sz = tmp.metadata().map(|m| m.len()).unwrap_or(0);
            if sz > 0 && self.store.get_video(id).is_some() {
                if fs::rename(&tmp, &dst).is_err() {
                    let _ = fs::remove_file(&dst);
                    let _ = fs::rename(&tmp, &dst);
                }
                self.store.proxies_done(id);
            }
        }
        let _ = fs::remove_file(&tmp);
        finish(self);
        self.evict_cache_if_needed();
    }

    fn set_proxy_progress(&self, id: &str, pct: i64) {
        if let Some(t) = self.proxy_tasks.lock().unwrap().get_mut(id) {
            t.percent = pct;
            t.status = "running".into();
        }
    }

    async fn run_transcode(&self, src: &str, dst: &Path, dur: f64, id: &str, h: i64, use_nvenc: bool) -> bool {
        if self.ffmpeg.is_empty() {
            return false;
        }
        let mut args: Vec<String> = vec![
            "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(), "-nostats".into(),
            "-progress".into(), "pipe:1".into(), "-i".into(), src.into(),
            "-map".into(), "0:v:0".into(), "-map".into(), "0:a:0?".into(),
        ];
        if h > 1080 {
            args.push("-vf".into());
            args.push("scale=-2:1080".into());
        }
        if use_nvenc {
            for a in ["-c:v", "h264_nvenc", "-preset", "p5", "-tune", "hq", "-rc", "vbr", "-b:v", "3500k", "-maxrate", "5M", "-bufsize", "10M", "-profile:v", "high"] {
                args.push(a.into());
            }
        } else {
            for a in ["-c:v", "libx264", "-preset", "veryfast", "-crf", "25", "-maxrate", "5M", "-bufsize", "10M", "-profile:v", "high"] {
                args.push(a.into());
            }
        }
        for a in ["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-ac", "2", "-movflags", "+faststart", "-f", "mp4"] {
            args.push(a.into());
        }
        args.push(dst.to_string_lossy().to_string());
        let mut cmd = tokio::process::Command::new(&self.ffmpeg);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        hide_console_tokio(&mut cmd);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => return false,
        };
        if let Some(pid) = child.id() {
            if let Some(t) = self.proxy_tasks.lock().unwrap().get_mut(id) {
                t.pid = Some(pid);
                if t.canceled {
                    kill_process_tree(pid);
                }
            }
        }
        let mut ok = false;
        if let Some(stdout) = child.stdout.take() {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                    if let Ok(us) = v.trim().parse::<i64>() {
                        if dur > 0.0 {
                            let pct = ((us as f64 / 1e6 / dur) * 100.0) as i64;
                            self.set_proxy_progress(id, pct.clamp(1, 99));
                        }
                    }
                }
            }
        }
        if let Ok(st) = child.wait().await {
            ok = st.success();
        }
        if let Some(t) = self.proxy_tasks.lock().unwrap().get_mut(id) {
            t.pid = None;
        }
        ok
    }

    // ---------- 无损换封装（HEVC → hvc1 MP4） ----------

    pub fn remux_status(&self, id: &str) -> (String, i64) {
        if self.store.get_video(id).is_none() {
            return ("none".into(), 0);
        }
        if self.remux_path(id).metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return ("ready".into(), 100);
        }
        let tasks = self.remux_tasks.lock().unwrap();
        if let Some(t) = tasks.get(id) {
            return ("pending".into(), t.percent);
        }
        ("none".into(), 0)
    }

    pub fn ensure_remux(&self, id: &str) -> Result<(String, i64), String> {
        let v = self.store.get_video(id).ok_or_else(|| "视频不存在".to_string())?;
        if !Path::new(&v.path).exists() {
            return Err("视频文件不存在".into());
        }
        if self.ffmpeg.is_empty() {
            return Err("未找到 ffmpeg，无法换封装".into());
        }
        if self.remux_path(id).metadata().map(|m| m.len() > 0).unwrap_or(false) {
            return Ok(("ready".into(), 100));
        }
        let mut tasks = self.remux_tasks.lock().unwrap();
        if let Some(t) = tasks.get(id) {
            return Ok(("pending".into(), t.percent));
        }
        tasks.insert(id.to_string(), TaskState { status: "queued".into(), percent: 0, canceled: false, pid: None });
        let _ = self.remux_tx.send(id.to_string());
        Ok(("queued".into(), 0))
    }

    fn set_remux_progress(&self, id: &str, pct: i64) {
        if let Some(t) = self.remux_tasks.lock().unwrap().get_mut(id) {
            t.percent = pct;
            t.status = "running".into();
        }
    }

    async fn make_remux(&self, id: &str) {
        let cleanup = |lib: &Library| {
            lib.remux_tasks.lock().unwrap().remove(id);
            let _ = fs::remove_file(lib.tmp_dir.join(format!("remux-{}.tmp.mp4", id)));
        };
        let Some(v) = self.store.get_video(id) else { cleanup(self); return };
        if !Path::new(&v.path).exists() || self.ffmpeg.is_empty() {
            cleanup(self);
            return;
        }
        let audio_copy = v.codec.is_empty() || {
            // 探测音轨编码：aac 直接复制，其它转 aac
            let pr = self.probe(&v.path).unwrap_or_default();
            pr.audio_codec.is_empty() || pr.audio_codec.eq_ignore_ascii_case("aac")
        };
        let tmp = self.tmp_dir.join(format!("remux-{}.tmp.mp4", id));
        let dst = self.remux_path(id);
        self.set_remux_progress(id, 2);
        let mut args: Vec<String> = vec![
            "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(), "-nostats".into(),
            "-progress".into(), "pipe:1".into(), "-i".into(), v.path.clone(),
            "-map".into(), "0:v:0".into(), "-map".into(), "0:a:0?".into(),
            "-c:v".into(), "copy".into(), "-tag:v".into(), "hvc1".into(),
        ];
        if audio_copy {
            args.push("-c:a".into());
            args.push("copy".into());
        } else {
            for a in ["-c:a", "aac", "-b:a", "192k", "-ac", "2"] {
                args.push(a.into());
            }
        }
        for a in ["-movflags", "+faststart", "-f", "mp4"] {
            args.push(a.into());
        }
        args.push(tmp.to_string_lossy().to_string());
        let mut cmd = tokio::process::Command::new(&self.ffmpeg);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        hide_console_tokio(&mut cmd);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(_) => {
                cleanup(self);
                return;
            }
        };
        if let Some(pid) = child.id() {
            if let Some(t) = self.remux_tasks.lock().unwrap().get_mut(id) {
                t.pid = Some(pid);
            }
        }
        let dur = v.duration;
        let mut ok = false;
        if let Some(stdout) = child.stdout.take() {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let line = line.trim().to_string();
                if let Some(val) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                    if let Ok(us) = val.trim().parse::<i64>() {
                        if dur > 0.0 {
                            let pct = ((us as f64 / 1e6 / dur) * 100.0) as i64;
                            self.set_remux_progress(id, pct.clamp(2, 99));
                        }
                    }
                }
            }
        }
        if let Ok(st) = child.wait().await {
            ok = st.success();
        }
        if ok && tmp.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            if fs::rename(&tmp, &dst).is_err() {
                let _ = fs::remove_file(&dst);
                let _ = fs::rename(&tmp, &dst);
            }
        }
        let _ = fs::remove_file(&tmp);
        cleanup(self);
    }

    // ---------- 并发保护 ----------

    pub fn mark_mutated(&self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.mutated.lock().unwrap().insert(id.to_string(), now_float());
    }

    pub fn is_recently_mutated(&self, id: &str, scan_start: f64) -> bool {
        self.mutated.lock().unwrap().get(id).map(|t| *t >= scan_start).unwrap_or(false)
    }

    pub fn prune_mutated(&self, before: f64) {
        self.mutated.lock().unwrap().retain(|_, ts| *ts >= before);
    }

    // ---------- 重命名 ----------

    pub fn rename_video(&self, id: &str, new_name: &str) -> Result<Item, String> {
        let v = self.store.get_video(id).ok_or_else(|| "视频不存在".to_string())?;
        let old_ext = path_ext(&v.name);
        let (stem, new_base) = validate_new_name(new_name, &old_ext)?;
        if new_base == v.name {
            return Err("新名称与当前文件名相同".into());
        }
        let folder = path_dir(&v.path);
        let new_path = if folder.is_empty() {
            new_base.clone()
        } else {
            format!("{}\\{}", folder.trim_end_matches(|c| c == '\\' || c == '/'), new_base)
        };
        let same_path_case = norm_path(&new_path) == norm_path(&v.path);
        let fi = fs::metadata(&v.path);
        match fi {
            Ok(m) if m.is_file() => {}
            _ => return Err("磁盘上的文件不存在，无法重命名".into()),
        }
        if !same_path_case && Path::new(&new_path).exists() {
            return Err(format!("目标位置已存在同名文件：{}", new_base));
        }
        let new_id = vid_of(&new_path);
        if new_id != id && self.store.get_video(&new_id).is_some() {
            return Err("库中已存在与新路径冲突的记录，请重新扫描后再试".into());
        }
        if fs::rename(&v.path, &new_path).is_err() {
            return Err("重命名失败，文件可能正在被播放器占用，请先停止播放后再试".into());
        }
        let nfi = match fs::metadata(&new_path) {
            Ok(m) => m,
            Err(e) => {
                let _ = fs::rename(&new_path, &v.path);
                return Err(format!("重命名后无法读取文件信息：{}", e));
            }
        };
        let root_path = self.store.get_root(&v.root_id).map(|r| r.path).unwrap_or_default();
        let parents = parser::parent_dirs_of(&new_path, &root_path);
        let fin = parser::finalize_parsed(&parser::parse_filename(&stem, &parents), v.w, v.h);
        let title = if fin.title.trim().is_empty() { stem.clone() } else { fin.title.clone() };
        let mtime = nfi
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs_f64())
            .unwrap_or(v.mtime);
        let author = {
            let raw = parser::extract_author(&parents, &root_path);
            let rules = self.store.mu.read().unwrap().author_rules.clone();
            apply_author_rules(rules.as_ref(), &raw)
        };
        if let Err(e) = self.store.apply_rename(id, &new_id, &new_path, &new_base, &title, &fin, nfi.len() as i64, mtime, &author) {
            let _ = fs::rename(&new_path, &v.path);
            return Err(e);
        }
        self.mark_mutated(id);
        if new_id != id {
            self.mark_mutated(&new_id);
            let _ = fs::rename(self.thumb_path(id), self.thumb_path(&new_id));
            let _ = fs::rename(self.proxy_path(id), self.proxy_path(&new_id));
            let _ = fs::rename(self.remux_path(id), self.remux_path(&new_id));
            self.store.move_thumb_state(id, &new_id);
        }
        self.store.query_item(&new_id).ok_or_else(|| "视频不存在".into())
    }

    // ---------- 删除 ----------

    pub fn delete_videos(&self, ids: &[String], mode: &str) -> Result<(Vec<String>, Vec<Value>), String> {
        let mode = if mode.is_empty() { "recycle" } else { mode };
        if mode != "recycle" && mode != "library" {
            return Err(format!("不支持的删除方式：{}", mode));
        }
        let mut deleted = Vec::new();
        let mut failed: Vec<Value> = Vec::new();
        for id in ids {
            match self.delete_one(id, mode) {
                Ok(()) => deleted.push(id.clone()),
                Err(e) => failed.push(serde_json::json!({"id": id, "error": e})),
            }
        }
        Ok((deleted, failed))
    }

    fn delete_one(&self, id: &str, mode: &str) -> Result<(), String> {
        let v = self.store.get_video(id).ok_or_else(|| "视频不存在".to_string())?;
        match mode {
            "recycle" => {
                if Path::new(&v.path).exists() {
                    recycle_path(&v.path)?;
                }
            }
            "library" => {
                let abs = abs_clean_path(&v.path);
                self.store.add_ignored(&abs, &v.name, v.size);
            }
            _ => return Err(format!("不支持的删除方式：{}", mode)),
        }
        self.mark_mutated(id);
        self.store.delete_video_completely(id);
        self.remove_thumb(id);
        self.remove_proxy(id);
        self.remove_remux(id);
        Ok(())
    }

    pub fn restore_ignored(&self, paths: &[String]) -> i64 {
        let restored = self.store.restore_ignored(paths);
        if restored.is_empty() {
            return 0;
        }
        let mut queued: HashSet<String> = HashSet::new();
        for rid in self.store.root_ids() {
            let Some(r) = self.store.get_root(&rid) else { continue };
            let prefix = norm_path(&r.path).trim_end_matches(|c| c == '\\' || c == '/').to_string();
            for p in &restored {
                let k = norm_path(p);
                if k == prefix || k.starts_with(&(prefix.clone() + "\\")) || k.starts_with(&(prefix.clone() + "/")) {
                    if queued.insert(rid.clone()) {
                        self.enqueue_scan(&rid);
                    }
                    break;
                }
            }
        }
        restored.len() as i64
    }

    // ---------- 系统 ----------

    pub fn open_mpv(&self, ids: &[String], shuffle: bool) -> Result<i64, String> {
        if self.mpv.is_empty() {
            return Err("未找到 mpv，请安装 mpv 或设置 MPV_EXE".into());
        }
        let mut paths: Vec<String> = Vec::new();
        for id in ids {
            if let Some(v) = self.store.get_video(id) {
                if Path::new(&v.path).exists() {
                    paths.push(v.path);
                }
            }
        }
        if paths.is_empty() {
            return Err("没有可播放的视频".into());
        }
        if shuffle {
            // 简单洗牌
            let mut seed = (now_float() * 1000.0) as u64 | 1;
            for i in (1..paths.len()).rev() {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let j = (seed >> 33) as usize % (i + 1);
                paths.swap(i, j);
            }
        }
        let count = paths.len() as i64;
        let mut cmd = std::process::Command::new(&self.mpv);
        cmd.arg("--force-window=yes").arg("--really-quiet");
        for p in &paths {
            cmd.arg(p);
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x00000008 | 0x00000200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        }
        let child = cmd.spawn().map_err(|e| format!("启动 mpv 失败：{}", e))?;
        // 后台服务不是前台进程，Windows 前台锁定会把新开的 mpv 窗口压在其它窗口下面，
        // 这里异步把 mpv 主窗口提到最前（同 Go 版 focusProcessWindowAsync）。
        #[cfg(windows)]
        crate::winfocus::focus_process_window_async(child.id());
        #[cfg(not(windows))]
        let _ = child;
        Ok(count)
    }

    /// 服务退出时结束仍在运行的代理转码 / 封装子进程，避免留下孤儿 ffmpeg。
    pub fn shutdown_children(&self) {
        let mut pids: Vec<u32> = Vec::new();
        if let Ok(m) = self.proxy_tasks.lock() {
            pids.extend(m.values().filter_map(|t| t.pid));
        }
        if let Ok(m) = self.remux_tasks.lock() {
            pids.extend(m.values().filter_map(|t| t.pid));
        }
        for pid in pids {
            kill_process_tree(pid);
        }
    }

    pub fn reveal(&self, path: &str) -> Result<String, String> {
        if path.trim().is_empty() {
            return Err("视频路径为空".into());
        }
        if !Path::new(path).exists() {
            return Err("文件不存在，可能已被移动或删除".into());
        }
        let dir = path_dir(path);
        // explorer.exe 只按原始命令行解析参数：`/select,"<路径>"` 必须原样传给 explorer。
        // 不能用 Command::arg()——Rust 会按 CRT 规则把带引号的整串参数再包一层引号、并把内部
        // 引号转义成 \"，explorer 收到的是 `"/select,\"G:\..."`，解析失败后什么窗口都不开
        // （旧代码还把 spawn 错误吞掉，接口照样返回 ok，前端 toast 显示成功）。
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let win_path = path.replace('/', "\\");
            let mut cmd = std::process::Command::new("explorer.exe");
            cmd.raw_arg(format!("/select,\"{}\"", win_path));
            cmd.spawn().map_err(|e| format!("无法启动资源管理器：{}", e))?;
        }
        #[cfg(not(windows))]
        {
            let _ = dir;
        }
        Ok(dir)
    }

    pub fn transcode_candidates(&self) -> (Vec<Value>, i64) {
        let st = self.store.mu.read().unwrap();
        let mut items = Vec::new();
        let mut total = 0i64;
        for v in st.videos.values() {
            if is_4k_h264(v) {
                let est = (v.size as f64 * 0.55) as i64;
                total += est;
                items.push(serde_json::json!({
                    "id": v.id, "name": v.name, "w": v.w, "h": v.h, "size": v.size, "est_save": est, "path": v.path
                }));
            }
        }
        items.sort_by(|a, b| b["est_save"].as_i64().unwrap_or(0).cmp(&a["est_save"].as_i64().unwrap_or(0)));
        (items, total)
    }
}

// ---------- 文件名校验 ----------

pub fn validate_new_name(new_name: &str, old_ext: &str) -> Result<(String, String), String> {
    let raw = new_name.trim();
    if raw.is_empty() {
        return Err("文件名不能为空".into());
    }
    let mut stem_in = raw.to_string();
    if let Some(i) = raw.rfind('.') {
        if i > 0 {
            let suffix = &raw[i..];
            if suffix.eq_ignore_ascii_case(old_ext) {
                stem_in = raw[..i].to_string();
            } else if is_video_ext(suffix) {
                return Err(format!("只能修改名称，不能修改扩展名（需保持 {}）", old_ext));
            }
        }
    }
    let stem_in = stem_in.trim().to_string();
    if stem_in.is_empty() {
        return Err("名称不能为空".into());
    }
    if stem_in.chars().count() > 150 {
        return Err("名称过长（最多 150 个字符）".into());
    }
    for r in stem_in.chars() {
        if matches!(r, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (r as u32) < 32 {
            return Err("名称不能包含 \\ / : * ? \" < > | 等字符".into());
        }
    }
    if stem_in.ends_with('.') || stem_in.ends_with(' ') {
        return Err("名称不能以空格或点结尾".into());
    }
    let upper = stem_in.to_uppercase();
    const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    if RESERVED.contains(&upper.as_str()) {
        return Err("这是 Windows 保留名称，请换一个名称".into());
    }
    let new_base = format!("{}{}", stem_in, old_ext);
    if new_base.chars().count() > 240 {
        return Err("文件名过长".into());
    }
    Ok((stem_in, new_base))
}

/// 移到回收站（Windows 用 PowerShell 调 Microsoft.VisualBasic，其它平台直接报错）。
pub fn recycle_path(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let script = r#"$ErrorActionPreference='Stop'; Add-Type -AssemblyName Microsoft.VisualBasic; $p=[Environment]::GetEnvironmentVariable('VL_RECYCLE_PATH'); [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p,'OnlyErrorDialogs','SendToRecycleBin')"#;
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("VL_RECYCLE_PATH", path);
        hide_console(&mut cmd);
        let out = cmd
            .output()
            .map_err(|e| format!("无法移入回收站：{}", e))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(format!("移入回收站失败：{}", if err.is_empty() { "未知错误".into() } else { err }))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("当前平台不支持回收站，请使用“仅从库中移除”".into())
    }
}

pub fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/T", "/F", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        hide_console(&mut cmd);
        let _ = cmd.status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill").arg("-9").arg(pid.to_string()).status();
    }
}

// ---------- Store 中与文件变动相关的扩展方法 ----------

impl Store {
    pub fn apply_rename(
        &self,
        old_id: &str,
        new_id: &str,
        new_path: &str,
        new_name: &str,
        title: &str,
        fin: &FinalFields,
        size: i64,
        mtime: f64,
        author: &str,
    ) -> Result<(), String> {
        let mut st = self.mu.write().unwrap();
        let Some(orig) = st.videos.get(old_id).cloned() else {
            return Err("视频不存在".into());
        };
        if new_id != old_id && st.videos.contains_key(new_id) {
            return Err("库中已存在与新路径冲突的记录，请重新扫描后再试".into());
        }
        let mut cp = orig.clone();
        cp.id = new_id.to_string();
        cp.path = new_path.to_string();
        cp.name = new_name.to_string();
        cp.author = author.to_string();
        apply_final(&mut cp, fin);
        if !title.trim().is_empty() {
            cp.title = title.to_string();
        }
        if cp.title.trim().is_empty() {
            cp.title = new_name.to_string();
        }
        cp.size = size;
        cp.mtime = mtime;
        cp.normalize();
        if new_id != old_id {
            st.videos.remove(old_id);
            for c in &mut st.collections {
                for x in c.video_ids.iter_mut() {
                    if x == old_id {
                        *x = new_id.to_string();
                    }
                }
            }
        }
        let cols: HashSet<String> = st.collections.iter().map(|c| c.name.clone()).collect();
        self.auto_apply_locked(&mut cp, &cols);
        st.videos.insert(new_id.to_string(), cp);
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }

    pub fn delete_video_completely(&self, id: &str) {
        let mut st = self.mu.write().unwrap();
        if st.videos.remove(id).is_none() {
            return;
        }
        let valid: HashSet<String> = st.videos.keys().cloned().collect();
        for c in &mut st.collections {
            c.video_ids.retain(|x| valid.contains(x));
        }
        st.version += 1;
        self.save_locked(&st);
    }

    pub fn cleanup_collections(&self) {
        let mut st = self.mu.write().unwrap();
        let valid: HashSet<String> = st.videos.keys().cloned().collect();
        for c in &mut st.collections {
            c.video_ids.retain(|x| valid.contains(x));
        }
    }

    pub fn add_ignored(&self, abs_path: &str, name: &str, size: i64) {
        let mut st = self.mu.write().unwrap();
        st.ignored.insert(
            norm_path(abs_path),
            IgnoredItem { path: abs_path.to_string(), name: name.to_string(), size, added: now_float() },
        );
        self.save_locked(&st);
    }

    pub fn orphan_video(&self, id: &str) {
        let mut st = self.mu.write().unwrap();
        let Some(v) = st.videos.get(id).cloned() else { return };
        let mut collections = Vec::new();
        for c in &st.collections {
            if c.video_ids.iter().any(|x| x == id) {
                collections.push(c.name.clone());
            }
        }
        let now = now_float();
        st.orphans.push(OrphanItem {
            id: v.id.clone(),
            collections,
            name: v.name.clone(),
            size: v.size,
            w: v.w,
            h: v.h,
            duration: v.duration,
            tags: v.tags.clone(),
            auto_tags: v.auto_tags.clone(),
            auto_ignored: v.auto_ignored.clone(),
            favorite: v.favorite,
            status: v.status.clone(),
            progress: v.progress,
            play_count: v.play_count,
            last_played: v.last_played,
            rating: v.rating,
            note: v.note.clone(),
            watch_later: v.watch_later,
            watch_later_at: v.watch_later_at,
            missing_since: now,
        });
        st.orphans.retain(|o| now - o.missing_since <= 30.0 * 86400.0);
        let len = st.orphans.len();
        if len > 2000 {
            let start = len - 2000;
            st.orphans.drain(0..start);
        }
        st.videos.remove(id);
        let valid: HashSet<String> = st.videos.keys().cloned().collect();
        for c in &mut st.collections {
            c.video_ids.retain(|x| valid.contains(x));
        }
        st.version += 1;
        self.save_locked(&st);
    }
}

pub fn _job_fn_type_check(_: &Option<JobFn>) {}
