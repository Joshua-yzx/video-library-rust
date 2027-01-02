use crate::library::*;
use crate::model::*;
use crate::parser;
use crate::store::*;
use crate::util::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// 字幕
// ---------------------------------------------------------------------------

fn is_text_sub_ext(ext: &str) -> bool {
    matches!(ext.to_lowercase().as_str(), ".srt" | ".ass" | ".ssa" | ".vtt")
}

pub fn sidecar_subs(video_path: &str) -> Vec<SubTrack> {
    let mut out = Vec::new();
    let dir = path_dir(video_path);
    let base = file_stem(&path_file_name(video_path)).to_lowercase();
    let Ok(rd) = fs::read_dir(&dir) else { return out };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let ext = path_ext(&name);
        if !is_text_sub_ext(&ext) {
            continue;
        }
        let stem = name[..name.len() - ext.len()].to_lowercase();
        if stem == base {
            out.push(SubTrack {
                idx: 0,
                codec: ext.trim_start_matches('.').to_lowercase(),
                lang: String::new(),
                title: name.clone(),
                forced: false,
                default: false,
                source: "ext".into(),
                ext,
            });
        }
    }
    out
}

impl Library {
    pub fn probe_embed_subs(&self, video_path: &str) -> Vec<SubTrack> {
        if self.ffprobe.is_empty() {
            return vec![];
        }
        let mut cmd = std::process::Command::new(&self.ffprobe);
        cmd.args([
            "-v", "error", "-select_streams", "s",
            "-show_entries", "stream=index,codec_name:stream_tags=language,title:stream_disposition=default,forced",
            "-of", "json", video_path,
        ])
        .stderr(Stdio::null());
        hide_console(&mut cmd);
        let out = cmd.output();
        let Ok(out) = out else { return vec![] };
        let Ok(doc) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else { return vec![] };
        let mut tracks = Vec::new();
        if let Some(streams) = doc["streams"].as_array() {
            for s in streams {
                tracks.push(SubTrack {
                    idx: s["index"].as_i64().unwrap_or(0),
                    codec: s["codec_name"].as_str().unwrap_or("").to_string(),
                    lang: s["tags"]["language"].as_str().unwrap_or("").to_string(),
                    title: s["tags"]["title"].as_str().unwrap_or("").to_string(),
                    forced: s["disposition"]["forced"].as_i64().unwrap_or(0) == 1,
                    default: s["disposition"]["default"].as_i64().unwrap_or(0) == 1,
                    source: "embed".into(),
                    ext: String::new(),
                });
            }
        }
        tracks
    }

    pub fn list_subs(&self, id: &str) -> Result<Vec<SubTrack>, String> {
        let v = self.store.get_video(id).ok_or_else(|| "video not found".to_string())?;
        let mut tracks = sidecar_subs(&v.path);
        tracks.extend(self.probe_embed_subs(&v.path));
        Ok(tracks)
    }

    fn run_ffmpeg_vtt(&self, src: &str, stream_map: Option<&str>) -> Result<Vec<u8>, String> {
        if self.ffmpeg.is_empty() {
            return Err("ffmpeg not found".into());
        }
        let mut cmd = std::process::Command::new(&self.ffmpeg);
        cmd.args(["-v", "error", "-i", src]);
        if let Some(m) = stream_map {
            cmd.args(["-map", m]);
        }
        cmd.args(["-f", "webvtt", "-"]);
        cmd.stdin(Stdio::null()).stderr(Stdio::null());
        hide_console(&mut cmd);
        let out = cmd.output().map_err(|_| "subtitle conversion failed".to_string())?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err("subtitle conversion failed".into());
        }
        Ok(out.stdout)
    }

    pub fn subtitle_vtt(&self, id: &str, track: &str) -> Result<Vec<u8>, String> {
        let v = self.store.get_video(id).ok_or_else(|| "video not found".to_string())?;
        let dir = &self.subs_dir;
        let _ = fs::create_dir_all(dir);
        if let Some(rest) = track.strip_prefix("embed:") {
            let idx: i64 = rest.parse().map_err(|_| "bad track".to_string())?;
            if idx < 0 {
                return Err("bad track".into());
            }
            let cache = dir.join(format!("{}-e{}.vtt", id, idx));
            if let Ok(raw) = fs::read(&cache) {
                if !raw.is_empty() {
                    return Ok(raw);
                }
            }
            let out = self.run_ffmpeg_vtt(&v.path, Some(&format!("0:{}", idx)))?;
            let _ = fs::write(&cache, &out);
            return Ok(out);
        }
        if let Some(name) = track.strip_prefix("ext:") {
            if name.is_empty() || name.contains('/') || name.contains('\\') || name != path_file_name(name) {
                return Err("bad sidecar name".into());
            }
            let ext = path_ext(name);
            if !is_text_sub_ext(&ext) {
                return Err("not a subtitle file".into());
            }
            let base = file_stem(&v.name);
            let stem = &name[..name.len() - ext.len()];
            if !stem.eq_ignore_ascii_case(&base) {
                return Err("sidecar does not match video".into());
            }
            let sec = format!("{}\\{}", path_dir(&v.path).trim_end_matches('\\'), name);
            if ext.eq_ignore_ascii_case(".vtt") {
                return fs::read(&sec).map_err(|e| e.to_string());
            }
            let cache = dir.join(format!("{}-x{}.vtt", id, ext.to_lowercase()));
            if let Ok(raw) = fs::read(&cache) {
                if !raw.is_empty() {
                    return Ok(raw);
                }
            }
            let out = self.run_ffmpeg_vtt(&sec, None)?;
            let _ = fs::write(&cache, &out);
            return Ok(out);
        }
        Err("bad track".into())
    }
}

// ---------------------------------------------------------------------------
// 文件名清洗（批量去广告/容量/平台/技术后缀）
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct RenameRuleOpts {
    pub strip_ads: bool,
    pub strip_capacity: bool,
    pub strip_platform: bool,
    pub norm_spaces: bool,
    pub strip_tech: bool,
}

impl RenameRuleOpts {
    pub fn any(&self) -> bool {
        self.strip_ads || self.strip_capacity || self.strip_platform || self.norm_spaces || self.strip_tech
    }
    pub fn with_defaults(mut self) -> Self {
        if !self.any() {
            self.strip_ads = true;
            self.strip_capacity = true;
            self.strip_platform = true;
        }
        self
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RenamePreviewItem {
    pub id: String,
    pub old_name: String,
    pub new_name: String,
    pub path: String,
    pub size: i64,
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

pub fn clean_file_name(name: &str, opt: &RenameRuleOpts) -> String {
    static RE_AD_PREFIX: OnceLock<Regex> = OnceLock::new();
    static RE_AD_INLINE: OnceLock<Regex> = OnceLock::new();
    static RE_TELEGRAM: OnceLock<Regex> = OnceLock::new();
    static RE_CAP: OnceLock<Regex> = OnceLock::new();
    static RE_TV: OnceLock<Regex> = OnceLock::new();
    static RE_TECH: OnceLock<Regex> = OnceLock::new();
    static RE_WS: OnceLock<Regex> = OnceLock::new();
    let re_ad_prefix = RE_AD_PREFIX.get_or_init(|| Regex::new(r"(?i)^(?:www\.)?[a-z0-9-]+\.(?:com|net|org|xyz|tv|cc|me)@\s*").unwrap());
    let re_ad_inline = RE_AD_INLINE.get_or_init(|| Regex::new(r"(?i)\s*@?(?:www\.)?[a-z0-9-]+\.(?:com|net|org)\s*$").unwrap());
    let re_telegram = RE_TELEGRAM.get_or_init(|| Regex::new(r"(?i)(?:^|\s|\|)(?:t\.me/\S+|tg[:：]\s*\S+|telegram\S*|电报\S*|推特\S*)").unwrap());
    let re_cap = RE_CAP.get_or_init(|| Regex::new(r"(?i)[【\[\(（]\s*(?:\d+\s*[vV]\s*(?:\d+(?:\.\d+)?\s*[gG])?|\d+(?:\.\d+)?\s*[gG])\s*[】\]\)）]").unwrap());
    let re_tv = RE_TV.get_or_init(|| Regex::new(r"[【\[\(（]\s*[A-Za-z0-9_\- ]{1,12}\s*(?:TV|tv|频道|工作室)\s*[】\]\)）]").unwrap());
    let re_tech = RE_TECH.get_or_init(|| Regex::new(r"(?i)[\s._-]+(?:h\.?265|x265|hevc|h\.?264|x264|10bit|8bit|60fps|30fps)\s*$").unwrap());
    let re_ws = RE_WS.get_or_init(|| Regex::new(r"\s+").unwrap());
    let ext = path_ext(name);
    let mut stem = name[..name.len() - ext.len()].to_string();
    if opt.strip_ads {
        stem = re_ad_prefix.replace_all(&stem, "").to_string();
        stem = re_telegram.replace_all(&stem, " ").to_string();
        stem = re_ad_inline.replace_all(&stem, "").to_string();
    }
    if opt.strip_capacity {
        stem = re_cap.replace_all(&stem, " ").to_string();
    }
    if opt.strip_platform {
        stem = re_tv.replace_all(&stem, " ").to_string();
    }
    if opt.strip_tech {
        for _ in 0..3 {
            let n = re_tech.replace_all(&stem, "").to_string();
            if n == stem {
                break;
            }
            stem = n;
        }
    }
    if opt.norm_spaces {
        stem = re_ws.replace_all(&stem, " ").to_string();
        stem = stem.trim_matches(|c| c == ' ' || c == '-' || c == '_' || c == '·').to_string();
    }
    if stem.trim().is_empty() {
        return name.to_string();
    }
    format!("{}{}", stem, ext)
}

impl Library {
    pub fn preview_rename_clean(&self, ids: &[String], opt: &RenameRuleOpts) -> Vec<RenamePreviewItem> {
        let (list, all): (Vec<Video>, Vec<Video>) = {
            let st = self.store.mu.read().unwrap();
            let all: Vec<Video> = st.videos.values().cloned().collect();
            let list = if ids.is_empty() {
                all.clone()
            } else {
                ids.iter().filter_map(|id| st.videos.get(id).cloned()).collect()
            };
            (list, all)
        };
        let existing_ids: HashSet<String> = all.iter().map(|v| v.id.clone()).collect();
        let mut target_count: HashMap<String, i64> = HashMap::new();
        for v in &all {
            *target_count.entry(norm_path(&v.path)).or_insert(0) += 1;
        }
        let mut out = Vec::new();
        for v in &list {
            let nn = clean_file_name(&v.name, opt);
            if nn == v.name {
                continue;
            }
            let ext = path_ext(&v.name);
            let folder = path_dir(&v.path);
            let _target_path = format!("{}\\{}", folder.trim_end_matches('\\'), nn);
            let mut item = RenamePreviewItem {
                id: v.id.clone(),
                old_name: v.name.clone(),
                new_name: nn.clone(),
                path: v.path.clone(),
                size: v.size,
                status: "ok".into(),
                reason: String::new(),
            };
            match validate_new_name(&nn, &ext) {
                Err(e) => {
                    item.status = "invalid".into();
                    item.reason = e;
                }
                Ok((_, base)) => {
                    let target_norm = norm_path(&format!("{}\\{}", folder.trim_end_matches('\\'), base));
                    let target_id = vid_of(&format!("{}\\{}", folder.trim_end_matches('\\'), base));
                    let norm_old = norm_path(&v.path);
                    let self_count = *target_count.get(&norm_old).unwrap_or(&0);
                    if target_norm != norm_old && (Path::new(&format!("{}\\{}", folder.trim_end_matches('\\'), base)).exists() || (existing_ids.contains(&target_id) && target_id != v.id)) {
                        item.status = "conflict".into();
                        item.reason = "目标位置已存在同名文件".into();
                    } else if target_norm == norm_old && target_count.get(&norm_old).copied().unwrap_or(0) > 1 && self_count > 0 {
                        item.status = "conflict".into();
                        item.reason = "目标位置已存在同名文件".into();
                    } else {
                        *target_count.entry(target_norm).or_insert(0) += 1;
                    }
                }
            }
            out.push(item);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// 合集排序 / M3U 导出
// ---------------------------------------------------------------------------

impl Store {
    pub fn collection_reorder(&self, name: &str, ids: &[String]) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("name required".into());
        }
        let mut st = self.mu.write().unwrap();
        let c = st.collections.iter_mut().find(|c| c.name == name).ok_or_else(|| "合集不存在".to_string())?;
        let orig = c.video_ids.clone();
        let orig_set: HashSet<&String> = orig.iter().collect();
        let mut out: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for x in ids {
            if orig_set.contains(x) && seen.insert(x.clone()) {
                out.push(x.clone());
            }
        }
        for x in &orig {
            if seen.insert(x.clone()) {
                out.push(x.clone());
            }
        }
        c.video_ids = out;
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }

    pub fn collection_m3u(&self, name: &str) -> Result<String, String> {
        let st = self.mu.read().unwrap();
        let c = st.collections.iter().find(|c| c.name == name).ok_or_else(|| "合集不存在".to_string())?;
        let mut body = String::from("#EXTM3U\n");
        for id in &c.video_ids {
            if let Some(v) = st.videos.get(id) {
                let title = if v.title.is_empty() { &v.name } else { &v.title };
                body.push_str(&format!("#EXTINF:-1,{}\n{}\n", title.replace('\n', " "), v.path));
            }
        }
        Ok(body)
    }
}

pub fn _unused_parser(_: &crate::model::Video) -> String {
    parser::title_zh_for("")
}
