use crate::library::Library;
use crate::model::*;
use crate::store::save_storage_file;
use crate::util::*;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct BackupInfo {
    pub name: String,
    pub reason: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    pub created: f64,
    pub bytes: i64,
    pub version: i32,
    pub total: i64,
}

pub fn backup_dir(lib: &Library) -> PathBuf {
    lib.data_dir.join("backups")
}

fn local_stamp() -> String {
    let st = local_datetime_parts();
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", st.0, st.1, st.2, st.3, st.4, st.5)
}

impl Library {
    pub fn create_backup(&self, reason: &str, label: &str) -> Result<BackupInfo, String> {
        let dir = backup_dir(self);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let (raw, ver, total) = {
            let st = self.store.mu.read().unwrap();
            (serde_json::to_vec(&*st).map_err(|e| e.to_string())?, st.version, st.videos.len() as i64)
        };
        let base = format!("library-{}-{}", local_stamp(), reason);
        let mut name = format!("{}.json.gz", base);
        let mut i = 1;
        while dir.join(&name).exists() {
            name = format!("{}-{}.json.gz", base, i);
            i += 1;
        }
        let gz_path = dir.join(&name);
        {
            let f = fs::File::create(&gz_path).map_err(|e| e.to_string())?;
            let mut enc = GzEncoder::new(f, Compression::default());
            enc.write_all(&raw).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())?;
        }
        let bytes = fs::metadata(&gz_path).map(|m| m.len() as i64).unwrap_or(0);
        let info = BackupInfo {
            name: name.clone(),
            reason: reason.to_string(),
            label: label.to_string(),
            created: now_float(),
            bytes,
            version: ver,
            total,
        };
        if let Ok(meta) = serde_json::to_vec(&info) {
            let _ = fs::write(dir.join(format!("{}.meta.json", name)), meta);
        }
        self.prune_backups();
        Ok(info)
    }

    pub fn prune_backups(&self) {
        let items = self.list_backups();
        for it in items.iter().skip(25) {
            let dir = backup_dir(self);
            let _ = fs::remove_file(dir.join(&it.name));
            let _ = fs::remove_file(dir.join(format!("{}.meta.json", it.name)));
        }
    }

    pub fn list_backups(&self) -> Vec<BackupInfo> {
        let dir = backup_dir(self);
        let Ok(entries) = fs::read_dir(&dir) else {
            return vec![];
        };
        let mut out = Vec::new();
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if !name.ends_with(".json.gz") || e.path().is_dir() {
                continue;
            }
            let mut info = BackupInfo { name: name.clone(), ..Default::default() };
            if let Ok(fi) = e.metadata() {
                info.bytes = fi.len() as i64;
                if let Ok(mt) = fi.modified() {
                    if let Ok(d) = mt.duration_since(std::time::UNIX_EPOCH) {
                        info.created = d.as_secs_f64();
                    }
                }
            }
            if let Ok(raw) = fs::read(dir.join(format!("{}.meta.json", name))) {
                if let Ok(m) = serde_json::from_slice::<BackupInfo>(&raw) {
                    info = m;
                    info.name = name;
                }
            }
            if info.reason.is_empty() {
                info.reason = "manual".into();
            }
            out.push(info);
        }
        out.sort_by(|a, b| b.created.partial_cmp(&a.created).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    fn backup_path(&self, name: &str) -> Result<PathBuf, String> {
        let trimmed = name.trim();
        let clean = path_file_name(trimmed);
        if clean.is_empty() || clean != trimmed || !clean.ends_with(".json.gz") || clean.contains("..") {
            return Err("invalid backup name".into());
        }
        Ok(backup_dir(self).join(clean))
    }

    pub fn delete_backup(&self, name: &str) -> Result<(), String> {
        let p = self.backup_path(name)?;
        fs::remove_file(&p).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(format!("{}.meta.json", p.display()));
        Ok(())
    }

    pub fn restore_backup(&self, name: &str) -> Result<serde_json::Value, String> {
        let p = self.backup_path(name)?;
        let f = fs::File::open(&p).map_err(|_| "backup file not found".to_string())?;
        let mut dec = GzDecoder::new(f);
        let mut raw = Vec::new();
        dec.read_to_end(&mut raw).map_err(|e| format!("bad backup archive: {}", e))?;
        let st: Storage = serde_json::from_slice(&raw).map_err(|_| "invalid backup content".to_string())?;
        let total = st.videos.len();
        self.create_backup("pre-restore", name)?;
        self.restore_storage_bytes(&raw)?;
        Ok(serde_json::json!({"ok": true, "restored": total, "version": self.store.version()}))
    }

    pub fn restore_storage_bytes(&self, raw: &[u8]) -> Result<(), String> {
        let mut st: Storage = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
        for v in st.videos.values_mut() {
            v.normalize();
        }
        let mut guard = self.store.mu.write().unwrap();
        st.version = guard.version + 1;
        *guard = st;
        save_storage_file(&self.store.file, &guard);
        Ok(())
    }

    pub fn maybe_daily_backup(&self) {
        let items = self.list_backups();
        let newest = items.iter().map(|i| i.created).fold(0.0, f64::max);
        if newest > 0.0 && now_float() - newest < 24.0 * 3600.0 {
            return;
        }
        let _ = self.create_backup("auto", "");
    }

    // ---------- 缓存统计与清理 ----------

    pub fn cache_stats(&self) -> serde_json::Value {
        let part = |dir: &std::path::Path| -> (i64, i64, f64) {
            let mut bytes = 0i64;
            let mut count = 0i64;
            let mut oldest = 0.0f64;
            if let Ok(rd) = fs::read_dir(dir) {
                for e in rd.flatten() {
                    if let Ok(md) = e.metadata() {
                        if md.is_file() {
                            bytes += md.len() as i64;
                            count += 1;
                            if let Ok(mt) = md.modified() {
                                if let Ok(d) = mt.duration_since(std::time::UNIX_EPOCH) {
                                    let t = d.as_secs_f64();
                                    if oldest == 0.0 || t < oldest {
                                        oldest = t;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            (bytes, count, oldest)
        };
        let (pb, pc, po) = part(&self.proxy_dir);
        let (rb, rc, ro) = part(&self.remux_dir);
        let (tb, tc, to) = part(&self.thumb_dir);
        let (mb, mc, mo) = part(&self.tmp_dir);
        let (max_gb, auto_evict) = {
            let st = self.store.mu.read().unwrap();
            (st.cache_max_gb, st.auto_evict)
        };
        serde_json::json!({
            "proxy": {"bytes": pb, "count": pc, "oldest": po},
            "remux": {"bytes": rb, "count": rc, "oldest": ro},
            "thumbs": {"bytes": tb, "count": tc, "oldest": to},
            "tmp": {"bytes": mb, "count": mc, "oldest": mo},
            "max_gb": max_gb, "auto_evict": auto_evict,
        })
    }

    pub fn set_cache_settings(&self, max_gb: f64, auto_evict: bool) -> Result<(), String> {
        if max_gb < 0.0 {
            return Err("max_gb 不能为负数".into());
        }
        let mut st = self.store.mu.write().unwrap();
        st.cache_max_gb = max_gb;
        st.auto_evict = auto_evict;
        st.version += 1;
        self.store.save_locked(&st);
        Ok(())
    }

    pub fn clear_cache(&self, target: &str, older_than_days: i64) -> (i64, i64) {
        let dir = match target {
            "proxy" => self.proxy_dir.clone(),
            "thumbs" => self.thumb_dir.clone(),
            "tmp" => self.tmp_dir.clone(),
            _ => return (0, 0),
        };
        let cutoff = if older_than_days > 0 { Some(now_float() - older_than_days as f64 * 86400.0) } else { None };
        let mut freed = 0i64;
        let mut removed = 0i64;
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let md = match e.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if !md.is_file() {
                    continue;
                }
                if let Some(c) = cutoff {
                    let mt = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs_f64())
                        .unwrap_or(0.0);
                    if mt >= c {
                        continue;
                    }
                }
                let name = e.file_name().to_string_lossy().to_string();
                if target == "thumbs" {
                    self.store.forget_thumb(name.trim_end_matches(".jpg"));
                }
                if fs::remove_file(e.path()).is_ok() {
                    freed += md.len() as i64;
                    removed += 1;
                }
            }
        }
        (freed, removed)
    }

    pub fn evict_cache_if_needed(&self) {
        let (max_gb, auto_evict) = {
            let st = self.store.mu.read().unwrap();
            (st.cache_max_gb, st.auto_evict)
        };
        if !auto_evict || max_gb <= 0.0 {
            return;
        }
        let limit = (max_gb * 1024.0 * 1024.0 * 1024.0) as i64;
        let total = |dir: &std::path::Path| -> i64 {
            fs::read_dir(dir)
                .map(|rd| {
                    rd.flatten()
                        .filter_map(|e| e.metadata().ok())
                        .filter(|m| m.is_file())
                        .map(|m| m.len() as i64)
                        .sum()
                })
                .unwrap_or(0)
        };
        let mut over = total(&self.proxy_dir) + total(&self.remux_dir) - limit;
        if over <= 0 {
            return;
        }
        for dir in [&self.proxy_dir, &self.remux_dir] {
            let mut files: Vec<(f64, PathBuf, i64)> = Vec::new();
            if let Ok(rd) = fs::read_dir(dir) {
                for e in rd.flatten() {
                    if let Ok(md) = e.metadata() {
                        if md.is_file() {
                            let mt = md
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map(|d| d.as_secs_f64())
                                .unwrap_or(0.0);
                            files.push((mt, e.path(), md.len() as i64));
                        }
                    }
                }
            }
            files.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            for (_, p, sz) in files {
                if over <= 0 {
                    break;
                }
                if fs::remove_file(&p).is_ok() {
                    over -= sz;
                }
            }
        }
    }
}

// 供 Store 备份还原用（已在上方实现为 Library 方法）
pub fn _unused(_: &HashMap<String, String>) {}
