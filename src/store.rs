use crate::model::*;
use crate::parser;
use crate::rules::{load_rule_set, RuleSet};
use crate::util::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock, Weak};
use std::time::Duration;

pub struct Store {
    pub mu: RwLock<Storage>,
    pub file: PathBuf,
    pub thumb_dir: PathBuf,
    pub tmp_dir: PathBuf,
    pub data_dir: PathBuf,
    thumb_ok: RwLock<HashSet<String>>,
    dirty: AtomicBool,
    pub rules: RwLock<RuleSet>,
    pub rules_path: PathBuf,
    /// 启动时 library.json 存在但解析失败：为保护原文件，本次进程禁止覆盖写回。
    pub parse_failed: bool,
}

pub fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// 对提取出的作者名套用「作者归一」规则。
pub fn apply_author_rules(rules: Option<&AuthorRules>, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    let Some(r) = rules else {
        return raw.to_string();
    };
    let low = raw.to_lowercase();
    for h in &r.hidden {
        if h.trim().to_lowercase() == low {
            return String::new();
        }
    }
    if let Some(v) = r.aliases.get(raw) {
        return v.clone();
    }
    for (k, v) in &r.aliases {
        if k.to_lowercase() == low {
            return v.clone();
        }
    }
    raw.to_string()
}

pub fn apply_final(v: &mut Video, fin: &FinalFields) {
    v.num = fin.num;
    v.role = fin.role.clone();
    v.artist = fin.artist.clone();
    v.song = fin.song.clone();
    v.title = fin.title.clone();
    v.quality = fin.quality.clone();
    v.variant = fin.variant.clone();
    v.variant_codes = fin.variant_codes.clone();
    v.batch = fin.batch.clone();
    v.work_month = fin.work_month.clone();
    v.flags = fin.flags.clone();
    v.marks = fin.marks.clone();
    v.ignored_marks = fin.ignored_marks.clone();
    v.parser_ver = fin.parser_ver;
    if v.title.is_empty() {
        v.title = v.name.clone();
    }
}

pub fn display_root_name(r: &Root) -> String {
    let n = r.name.trim();
    if n.is_empty() || n == "\\" || n == "/" || n == "." {
        return r.path.clone();
    }
    n.to_string()
}

pub fn orient_of(v: &Video) -> String {
    if v.h > v.w && v.w > 0 {
        "portrait".into()
    } else {
        "landscape".into()
    }
}

pub fn contains_str(list: &[String], s: &str) -> bool {
    list.iter().any(|x| x == s)
}

pub fn intersect_str(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| contains_str(b, x))
}

pub fn play_match(v: &Video, p: &str) -> bool {
    match p {
        "never" => v.last_played == 0.0 && v.progress == 0.0,
        "played" => v.last_played > 0.0 || v.progress > 0.0,
        "half" => v.status == "watching",
        "many" => v.play_count >= 2,
        _ => false,
    }
}

pub fn added_match(added: f64, p: &str, now: f64, today_start: f64) -> bool {
    match p {
        "today" => added >= today_start,
        "7d" => added >= now - 7.0 * 86400.0,
        "30d" => added >= now - 30.0 * 86400.0,
        "older" => added < now - 30.0 * 86400.0,
        _ => false,
    }
}

pub fn last_match(last: f64, p: &str, now: f64) -> bool {
    match p {
        "never" => last == 0.0,
        "7d" => last > 0.0 && last >= now - 7.0 * 86400.0,
        "30d" => last > 0.0 && last >= now - 30.0 * 86400.0,
        "older" => last > 0.0 && last < now - 30.0 * 86400.0,
        _ => false,
    }
}

pub fn rel_dir_in_subs(subs: &[String], rel: &str) -> bool {
    let norm = |s: &str| s.replace('/', "\\").trim_matches('\\').to_string();
    let rel = norm(rel);
    for s in subs {
        let s = norm(s);
        if s.is_empty() {
            if rel.is_empty() {
                return true;
            }
            continue;
        }
        if rel == s {
            return true;
        }
        if rel.starts_with(&s) && rel.len() > s.len() && rel.as_bytes()[s.len()] == b'\\' {
            return true;
        }
    }
    false
}

impl Filters {
    pub fn from_query(q: &HashMap<String, Vec<String>>) -> Filters {
        let first = |k: &str, d: &str| -> String {
            let v = q_first(q, k);
            if v.is_empty() {
                d.to_string()
            } else {
                v
            }
        };
        let is_one = |k: &str| -> bool {
            let v = first(k, "");
            v == "1" || v == "true"
        };
        let mut status: Vec<String> = Vec::new();
        for s in q_many(q, "status") {
            if matches!(s.as_str(), "unwatched" | "watching" | "watched") {
                status.push(s);
            }
        }
        let mut exts = q_many(q, "ext");
        for e in exts.iter_mut() {
            *e = e.to_lowercase();
        }
        Filters {
            q: first("q", "").trim().to_string(),
            status,
            fav: is_one("fav"),
            roles: q_many(q, "role"),
            authors: q_many(q, "author"),
            work_months: q_many(q, "month"),
            variants: q_many(q, "variant"),
            vcodes: q_many(q, "vcode"),
            qualities: q_many(q, "quality"),
            orients: q_many(q, "orient"),
            fps: q_many(q, "fps"),
            codecs: q_many(q, "codec"),
            exts,
            durs: q_many(q, "dur"),
            sizes: q_many(q, "size"),
            plays: q_many(q, "play"),
            tags: q_many(q, "tag"),
            tag_mode: if first("tagMode", "all") == "any" { "any".into() } else { "all".into() },
            flags: q_many(q, "flag"),
            untagged: is_one("untagged"),
            has_marks: is_one("hasMarks"),
            root: first("root", ""),
            subs: q_many(q, "sub"),
            added: q_many(q, "added"),
            last: q_many(q, "last"),
            collection: first("collection", ""),
            later: first("later", "") == "1",
            rating: parse_int_default(&first("rating", "0"), 0),
            has_note: first("hasNote", "") == "1",
            quality_mismatch: first("qualityMismatch", "") == "1",
            probe_failed: first("probeFailed", "") == "1",
            no_thumb: first("noThumb", "") == "1",
            no_collection: first("noCollection", "") == "1",
            ads: first("ads", "") == "1",
            low_res: first("lowRes", "") == "1",
            h264_4k: first("h264_4k", "") == "1",
            author_missing: first("authorMissing", "") == "1",
            collection_ids: None,
            any_col_ids: None,
            collection_order: None,
        }
    }
}

impl Store {
    pub fn new(base_dir: &Path) -> std::io::Result<Arc<Store>> {
        let data_dir = base_dir.join("data");
        let thumb_dir = data_dir.join("thumbs");
        let tmp_dir = data_dir.join("tmp");
        for d in [&data_dir, &thumb_dir, &tmp_dir] {
            fs::create_dir_all(d)?;
        }
        let file = data_dir.join("library.json");
        let mut st: Storage = Storage::default();
        let mut parse_failed = false;
        if let Ok(raw) = fs::read(&file) {
            match serde_json::from_slice::<Storage>(&raw) {
                Ok(mut loaded) => {
                    if loaded.version < 1 {
                        loaded.version = 1;
                    }
                    for v in loaded.videos.values_mut() {
                        v.normalize();
                    }
                    st = loaded;
                }
                Err(e) => {
                    parse_failed = true;
                    // 解析失败时保留原始文件副本，避免后续以空库覆盖导致数据丢失
                    let stamp = format!("{:.0}", now_float());
                    let bak = file.with_extension(format!("json.unparsed-{}.bak", stamp));
                    let _ = fs::copy(&file, &bak);
                    eprintln!(
                        "[store] 解析 {} 失败: {}；已备份原文件到 {}，本次以空库启动（不会覆盖原库）",
                        file.display(),
                        e,
                        bak.display()
                    );
                }
            }
        }
        if st.version < 1 {
            st.version = 1;
        }
        let rules_path = data_dir.join("rules.json");
        let rules = load_rule_set(&rules_path);

        // 解析器迁移：按文件名 + 父目录上下文重算解析字段。
        let mut root_paths: HashMap<String, String> = HashMap::new();
        for r in &st.roots {
            root_paths.insert(r.id.clone(), r.path.clone());
        }
        let author_rules = st.author_rules.clone();
        let mut changed = false;
        for v in st.videos.values_mut() {
            if v.parser_ver >= PARSER_VERSION {
                continue;
            }
            let old_ver = v.parser_ver;
            let rp = root_paths.get(&v.root_id).cloned().unwrap_or_default();
            let stem = file_stem(&v.name);
            let parents = parser::parent_dirs_of(&v.path, &rp);
            let parsed = parser::parse_filename(&stem, &parents);
            let fin = parser::finalize_parsed(&parsed, v.w, v.h);
            if old_ver < 2 {
                let auto_raw: HashSet<String> = parsed.raw_marks.iter().map(|t| t.to_lowercase()).collect();
                v.tags.retain(|t| !auto_raw.contains(&t.to_lowercase()));
            }
            apply_final(v, &fin);
            let raw_author = parser::extract_author(&parents, &rp);
            v.author = apply_author_rules(author_rules.as_ref(), &raw_author);
            changed = true;
        }
        // 作品月份轻量回填
        for v in st.videos.values_mut() {
            if !v.work_month.is_empty() {
                continue;
            }
            let rp = root_paths.get(&v.root_id).cloned().unwrap_or_default();
            let stem = file_stem(&v.name);
            let wm = parser::parse_work_month(&parser::parent_dirs_of(&v.path, &rp), &stem);
            if !wm.is_empty() {
                v.work_month = wm;
                changed = true;
            }
        }
        if changed {
            st.version += 1;
            save_storage_file(&file, &st);
        }
        let mut thumb_set = HashSet::new();
        if let Ok(entries) = fs::read_dir(&thumb_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.ends_with(".jpg") && e.path().is_file() {
                    thumb_set.insert(name[..name.len() - 4].to_string());
                }
            }
        }
        let store = Arc::new(Store {
            mu: RwLock::new(st),
            file,
            thumb_dir,
            tmp_dir,
            data_dir,
            thumb_ok: RwLock::new(thumb_set),
            dirty: AtomicBool::new(false),
            rules: RwLock::new(rules),
            rules_path,
            parse_failed,
        });
        // 后台合并落盘（缩略图版本号等轻量改动）
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let weak = Arc::downgrade(&store);
            handle.spawn(async move {
                let mut iv = tokio::time::interval(Duration::from_secs(3));
                loop {
                    iv.tick().await;
                    let Some(s) = upgrade(&weak) else { break };
                    if s.dirty.swap(false, Ordering::SeqCst) {
                        let data = s.mu.read().unwrap();
                        s.save_locked(&data);
                    }
                }
            });
        }
        Ok(store)
    }

    pub fn save_locked(&self, st: &Storage) -> bool {
        if self.parse_failed {
            // 原库文件无法解析：拒绝写回，保护用户数据不被空库覆盖
            self.dirty.store(false, Ordering::SeqCst);
            return false;
        }
        save_storage_file(&self.file, st);
        self.dirty.store(false, Ordering::SeqCst);
        true
    }

    pub fn touch(&self) {
        let mut st = self.mu.write().unwrap();
        st.version += 1;
        self.save_locked(&st);
    }

    pub fn version(&self) -> i32 {
        self.mu.read().unwrap().version
    }

    pub fn count(&self) -> usize {
        self.mu.read().unwrap().videos.len()
    }

    // ---------- roots ----------

    pub fn add_root(&self, path: &str) -> Result<Root, String> {
        let p = abs_clean_path(path);
        if p.is_empty() || !Path::new(&p).is_dir() {
            return Err(format!("目录不存在：{}", p));
        }
        let id = root_id_of(&p);
        let name = {
            let base = path_file_name(&p);
            if base.is_empty() || base == "." {
                p.clone()
            } else {
                base
            }
        };
        let mut st = self.mu.write().unwrap();
        for r in &st.roots {
            if r.id == id || r.path.eq_ignore_ascii_case(&p) {
                return Ok(r.clone());
            }
        }
        let r = Root {
            id,
            path: p,
            name,
            added: now_float(),
        };
        st.roots.push(r.clone());
        st.version += 1;
        self.save_locked(&st);
        Ok(r)
    }

    pub fn get_root(&self, id: &str) -> Option<Root> {
        self.mu.read().unwrap().roots.iter().find(|r| r.id == id).cloned()
    }

    pub fn root_ids(&self) -> Vec<String> {
        self.mu.read().unwrap().roots.iter().map(|r| r.id.clone()).collect()
    }

    pub fn remove_root(&self, id: &str) -> Result<Vec<String>, String> {
        let mut st = self.mu.write().unwrap();
        let idx = st.roots.iter().position(|r| r.id == id).ok_or_else(|| "路径不存在".to_string())?;
        st.roots.remove(idx);
        let gone: Vec<String> = st.videos.iter().filter(|(_, v)| v.root_id == id).map(|(k, _)| k.clone()).collect();
        let gone_set: HashSet<String> = gone.iter().cloned().collect();
        st.videos.retain(|k, _| !gone_set.contains(k));
        for c in &mut st.collections {
            c.video_ids.retain(|x| !gone_set.contains(x));
        }
        st.version += 1;
        self.save_locked(&st);
        Ok(gone)
    }

    // ---------- videos ----------

    pub fn get_video(&self, id: &str) -> Option<Video> {
        self.mu.read().unwrap().videos.get(id).cloned()
    }

    pub fn video_ids_by_root(&self, root_id: &str) -> Vec<String> {
        self.mu
            .read()
            .unwrap()
            .videos
            .iter()
            .filter(|(_, v)| v.root_id == root_id)
            .map(|(k, _)| k.clone())
            .collect()
    }

    pub fn delete_video(&self, id: &str) {
        self.mu.write().unwrap().videos.remove(id);
    }

    pub fn set_favorite(&self, id: &str, val: bool) -> Result<i32, String> {
        let mut st = self.mu.write().unwrap();
        let v = st.videos.get_mut(id).ok_or_else(|| "视频不存在".to_string())?;
        v.favorite = val;
        st.version += 1;
        self.save_locked(&st);
        Ok(st.version)
    }

    pub fn set_checkin(&self, id: &str, val: bool) -> Result<i32, String> {
        let mut st = self.mu.write().unwrap();
        let v = st.videos.get_mut(id).ok_or_else(|| "视频不存在".to_string())?;
        if val {
            v.status = "watched".into();
            v.progress = v.duration;
        } else {
            v.status = "unwatched".into();
            v.progress = 0.0;
        }
        st.version += 1;
        self.save_locked(&st);
        Ok(st.version)
    }

    pub fn update_tags(
        &self,
        id: &str,
        add: &[String],
        remove: &[String],
        replace: Option<&[String]>,
    ) -> Result<(Vec<String>, i32), String> {
        let mut clean_add = Vec::new();
        for t in add {
            clean_add.push(clean_tag(t)?);
        }
        let clean_replace = match replace {
            Some(list) => {
                let mut v = Vec::new();
                for t in list {
                    v.push(clean_tag(t)?);
                }
                Some(v)
            }
            None => None,
        };
        let mut st = self.mu.write().unwrap();
        let v = st.videos.get_mut(id).ok_or_else(|| "视频不存在".to_string())?;
        let mut tags: Vec<String>;
        if let Some(rep) = &clean_replace {
            tags = Vec::new();
            for t in rep {
                tags = add_tag_unique(tags, t);
            }
        } else {
            tags = v.tags.clone();
            for t in &clean_add {
                tags = add_tag_unique(tags, t);
            }
            if !remove.is_empty() {
                let rm: HashSet<String> = remove.iter().map(|t| t.trim().to_lowercase()).collect();
                tags.retain(|x| !rm.contains(&x.to_lowercase()));
            }
        }
        v.tags = tags.clone();
        self.reconcile_auto_locked(v, &tags);
        st.version += 1;
        self.save_locked(&st);
        Ok((tags, st.version))
    }

    pub fn batch(&self, ids: &[String], action: &str, tag_inputs: &[String]) -> Result<(i64, i32), String> {
        let mut tags: Vec<String> = Vec::new();
        if action == "addTags" || action == "removeTags" {
            let mut seen: HashSet<String> = HashSet::new();
            for t in tag_inputs {
                let ct = clean_tag(t)?;
                if seen.insert(ct.to_lowercase()) {
                    tags.push(ct);
                }
            }
            if tags.is_empty() {
                return Err("请提供标签".into());
            }
        }
        match action {
            "addTags" | "removeTags" | "favorite" | "unfavorite" | "checkin" | "uncheckin" | "watchLater" | "unwatchLater" => {}
            _ => return Err(format!("不支持的批量操作：{}", action)),
        }
        let mut st = self.mu.write().unwrap();
        let mut affected = 0i64;
        let now = now_float();
        let mut to_reconcile: Vec<(String, Vec<String>)> = Vec::new();
        for id in ids {
            let Some(v) = st.videos.get_mut(id) else { continue };
            affected += 1;
            match action {
                "addTags" => {
                    for t in &tags {
                        v.tags = add_tag_unique(v.tags.clone(), t);
                    }
                    to_reconcile.push((id.clone(), v.tags.clone()));
                }
                "removeTags" => {
                    let rm: HashSet<String> = tags.iter().map(|t| t.to_lowercase()).collect();
                    v.tags.retain(|x| !rm.contains(&x.to_lowercase()));
                    to_reconcile.push((id.clone(), v.tags.clone()));
                }
                "favorite" => v.favorite = true,
                "unfavorite" => v.favorite = false,
                "checkin" => {
                    v.status = "watched".into();
                    v.progress = v.duration;
                }
                "uncheckin" => {
                    v.status = "unwatched".into();
                    v.progress = 0.0;
                }
                "watchLater" => {
                    v.watch_later = true;
                    v.watch_later_at = now;
                }
                "unwatchLater" => {
                    v.watch_later = false;
                    v.watch_later_at = 0.0;
                }
                _ => {}
            }
        }
        for (id, tg) in to_reconcile {
            if let Some(v) = st.videos.get_mut(&id) {
                self.reconcile_auto_locked(v, &tg);
            }
        }
        st.version += 1;
        self.save_locked(&st);
        Ok((affected, st.version))
    }

    pub fn tag_counter_locked(st: &Storage) -> HashMap<String, i64> {
        let mut cnt = HashMap::new();
        for v in st.videos.values() {
            for t in &v.tags {
                *cnt.entry(t.clone()).or_insert(0) += 1;
            }
        }
        cnt
    }

    pub fn tags_overview(&self) -> Vec<FacetItem> {
        let st = self.mu.read().unwrap();
        parser::sort_facet_items(&Self::tag_counter_locked(&st), &[])
    }

    pub fn rename_tag(&self, src: &str, dst: &str) -> Result<(bool, i32), String> {
        let src = src.split_whitespace().collect::<Vec<_>>().join(" ");
        if src.is_empty() {
            return Err("原标签名为空".into());
        }
        let dst = clean_tag(dst)?;
        let mut st = self.mu.write().unwrap();
        let mut hit = 0;
        let mut merged = false;
        let dst_low = dst.to_lowercase();
        let src_low = src.to_lowercase();
        for v in st.videos.values_mut() {
            let mut has_src = false;
            for t in &v.tags {
                let low = t.to_lowercase();
                if low == dst_low && low != src_low {
                    merged = true;
                }
                if low == src_low {
                    has_src = true;
                }
            }
            if !has_src {
                continue;
            }
            hit += 1;
            let mut next: Vec<String> = Vec::new();
            for t in &v.tags {
                let cand = if t.to_lowercase() == src_low { dst.clone() } else { t.clone() };
                next = add_tag_unique(next, &cand);
            }
            v.tags = next;
        }
        if hit == 0 {
            return Err(format!("标签不存在：{}", src));
        }
        st.version += 1;
        self.save_locked(&st);
        Ok((merged, st.version))
    }

    pub fn delete_tag(&self, name: &str) -> Result<(i64, i32), String> {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if name.is_empty() {
            return Err("标签名为空".into());
        }
        let low = name.to_lowercase();
        let mut st = self.mu.write().unwrap();
        let mut hit = 0i64;
        for v in st.videos.values_mut() {
            let before = v.tags.len();
            v.tags.retain(|t| t.to_lowercase() != low);
            if v.tags.len() != before {
                hit += 1;
            }
        }
        if hit == 0 {
            return Err(format!("标签不存在：{}", name));
        }
        st.version += 1;
        self.save_locked(&st);
        Ok((hit, st.version))
    }

    pub fn resolve_mark(&self, id: &str, mark: &str, action: &str) -> Result<i32, String> {
        let mark = mark.trim();
        let mut st = self.mu.write().unwrap();
        let v = st.videos.get_mut(id).ok_or_else(|| "视频不存在".to_string())?;
        v.marks.retain(|m| m != mark);
        match action {
            "tag" => {
                if !mark.is_empty() {
                    let ct = clean_tag(mark)?;
                    v.tags = add_tag_unique(v.tags.clone(), &ct);
                }
            }
            "variantCode" => {
                if !mark.is_empty() {
                    v.variant_codes = append_unique(v.variant_codes.clone(), mark);
                }
            }
            "batch" => {
                if !mark.is_empty() {
                    v.batch = mark.to_string();
                }
            }
            "ignore" => {
                if !mark.is_empty() {
                    v.ignored_marks = append_unique(v.ignored_marks.clone(), mark);
                }
            }
            _ => return Err("不支持的处理方式".into()),
        }
        st.version += 1;
        self.save_locked(&st);
        Ok(st.version)
    }

    pub fn update_progress(&self, id: &str, pos: f64, dur: f64, completed: bool) {
        let mut st = self.mu.write().unwrap();
        let Storage { videos, stats, version, .. } = &mut *st;
        let Some(v) = videos.get_mut(id) else { return };
        let dur = if dur <= 0.0 { v.duration } else { dur };
        let pos = pos.max(0.0);
        let pct = if dur > 0.0 { pos / dur } else { 0.0 };
        let old_pos = if v.status == "watched" { dur } else { v.progress };
        let delta = pos - old_pos;
        if delta > 0.0 && delta <= 60.0 {
            v.watch_seconds += delta;
            let sd = stats.get_or_insert_with(StatsData::default);
            *sd.daily.entry(local_date_string()).or_insert(0.0) += delta;
        }
        if pct >= 0.9 || (completed && dur > 0.0 && pct >= 0.85) {
            v.status = "watched".into();
            v.progress = dur;
        } else if pos >= 3.0 && v.status != "watched" {
            v.status = "watching".into();
            v.progress = pos;
        } else if v.status != "watched" {
            v.progress = pos;
        }
        if completed && pos >= 3.0 {
            v.play_count += 1;
        }
        v.last_played = now_float();
        *version += 1;
        self.save_locked(&st);
    }

    // ---------- 缩略图状态 ----------

    pub fn has_thumb(&self, id: &str) -> bool {
        self.thumb_ok.read().unwrap().contains(id)
    }

    pub fn has_thumb_ok(&self, id: &str) -> bool {
        self.has_thumb(id)
    }

    pub fn move_thumb_state(&self, old_id: &str, new_id: &str) {
        if old_id == new_id {
            return;
        }
        let mut set = self.thumb_ok.write().unwrap();
        if set.remove(old_id) {
            set.insert(new_id.to_string());
        } else {
            set.remove(new_id);
        }
    }

    pub fn forget_thumb(&self, id: &str) {
        self.thumb_ok.write().unwrap().remove(id);
    }

    pub fn thumb_done(&self, id: &str) {
        self.thumb_ok.write().unwrap().insert(id.to_string());
        let mut st = self.mu.write().unwrap();
        if let Some(v) = st.videos.get_mut(id) {
            v.thumb_ver += 1;
            st.version += 1;
            self.dirty.store(true, Ordering::SeqCst);
        }
    }

    // ---------- 视图 ----------

    fn item_locked(&self, v: &Video, roots: &HashMap<String, String>) -> Item {
        Item {
            video: v.clone(),
            root_name: roots.get(&v.root_id).cloned().unwrap_or_default(),
            has_thumb: self.has_thumb(&v.id),
            portrait: v.h > v.w && v.w > 0,
            orientation: orient_of(v),
            title_zh: parser::title_zh_for(&v.title),
        }
    }

    pub fn query_item(&self, id: &str) -> Option<Item> {
        let st = self.mu.read().unwrap();
        let v = st.videos.get(id)?;
        let roots: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
        Some(self.item_locked(v, &roots))
    }

    fn snapshot(&self) -> (Vec<Video>, Vec<Root>) {
        let st = self.mu.read().unwrap();
        let list: Vec<Video> = st.videos.values().cloned().collect();
        let mut roots: Vec<Root> = st.roots.clone();
        roots.sort_by(|a, b| a.added.partial_cmp(&b.added).unwrap_or(std::cmp::Ordering::Equal));
        (list, roots)
    }

    pub fn prepare_collection(&self, mut f: Filters) -> Filters {
        let st = self.mu.read().unwrap();
        let mut any: HashSet<String> = HashSet::new();
        for c in &st.collections {
            for id in &c.video_ids {
                any.insert(id.clone());
            }
        }
        f.any_col_ids = Some(any);
        if f.collection.is_empty() {
            return f;
        }
        let mut ids: Vec<String> = Vec::new();
        if let Some(c) = st.collections.iter().find(|c| c.id == f.collection) {
            ids = c.video_ids.iter().filter(|id| st.videos.contains_key(*id)).cloned().collect();
        }
        let mut cids = HashSet::new();
        let mut order = HashMap::new();
        for (i, id) in ids.into_iter().enumerate() {
            cids.insert(id.clone());
            order.insert(id, i);
        }
        f.collection_ids = Some(cids);
        f.collection_order = Some(order);
        f
    }

    pub fn match_v(&self, v: &Video, f: &Filters, skip: &str, now: f64, today_start: f64) -> bool {
        if !f.q.is_empty() {
            let hay = format!(
                "{} {} {} {} {} {} {} {} {} {}",
                v.name,
                v.title,
                parser::title_zh_for(&v.title),
                v.role,
                v.author,
                v.artist,
                v.song,
                v.rel_dir,
                v.tags.join(" "),
                v.marks.join(" ")
            )
            .to_lowercase();
            for part in f.q.to_lowercase().split_whitespace() {
                if !hay.contains(part) {
                    return false;
                }
            }
        }
        if skip != "status" && !f.status.is_empty() && !contains_str(&f.status, &v.status) {
            return false;
        }
        if skip != "fav" && f.fav && !v.favorite {
            return false;
        }
        if skip != "role" && !f.roles.is_empty() && !contains_str(&f.roles, &v.role) {
            return false;
        }
        if skip != "author" && !f.authors.is_empty() && !contains_str(&f.authors, &v.author) {
            return false;
        }
        if skip != "work_month" && !f.work_months.is_empty() {
            let mut ok = false;
            for m in &f.work_months {
                if v.work_month.is_empty() {
                    continue;
                }
                if &v.work_month == m || (m.len() == 4 && v.work_month.starts_with(&format!("{}-", m))) {
                    ok = true;
                    break;
                }
            }
            if !ok {
                return false;
            }
        }
        let orient = orient_of(v);
        if skip != "variant" && !f.variants.is_empty() && !contains_str(&f.variants, &v.variant) {
            return false;
        }
        if skip != "vcode" && !f.vcodes.is_empty() && !intersect_str(&v.variant_codes, &f.vcodes) {
            return false;
        }
        if skip != "quality" && !f.qualities.is_empty() && !contains_str(&f.qualities, &v.quality) {
            return false;
        }
        if skip != "orient" && !f.orients.is_empty() && !contains_str(&f.orients, &orient) {
            return false;
        }
        if skip != "fps" && !f.fps.is_empty() && !contains_str(&f.fps, &parser::fps_bucket(v.fps)) {
            return false;
        }
        let codec = if v.codec.is_empty() { "other".to_string() } else { v.codec.clone() };
        if skip != "codec" && !f.codecs.is_empty() && !contains_str(&f.codecs, &codec) {
            return false;
        }
        if skip != "ext" && !f.exts.is_empty() && !contains_str(&f.exts, &v.ext.to_lowercase()) {
            return false;
        }
        if skip != "dur" && !f.durs.is_empty() && !contains_str(&f.durs, &parser::duration_bucket(v.duration)) {
            return false;
        }
        if skip != "size" && !f.sizes.is_empty() && !contains_str(&f.sizes, &parser::size_bucket(v.size)) {
            return false;
        }
        if skip != "play" && !f.plays.is_empty() {
            if !f.plays.iter().any(|p| play_match(v, p)) {
                return false;
            }
        }
        if skip != "flags" && !f.flags.is_empty() && !intersect_str(&v.flags, &f.flags) {
            return false;
        }
        if skip != "tags" && skip != "untagged" {
            if !f.tags.is_empty() {
                let low: HashSet<String> = v.tags.iter().map(|t| t.to_lowercase()).collect();
                if f.tag_mode == "any" {
                    if !f.tags.iter().any(|t| low.contains(&t.to_lowercase())) {
                        return false;
                    }
                } else {
                    for t in &f.tags {
                        if !low.contains(&t.to_lowercase()) {
                            return false;
                        }
                    }
                }
            }
            if f.untagged && !v.tags.is_empty() {
                return false;
            }
        }
        if skip != "marks" && f.has_marks && v.marks.is_empty() {
            return false;
        }
        if skip != "root" {
            if !f.root.is_empty() && v.root_id != f.root {
                return false;
            }
            if !f.subs.is_empty() && !rel_dir_in_subs(&f.subs, &v.rel_dir) {
                return false;
            }
        }
        if skip != "added" && !f.added.is_empty() {
            if !f.added.iter().any(|p| added_match(v.added, p, now, today_start)) {
                return false;
            }
        }
        if skip != "collection" {
            if let Some(ids) = &f.collection_ids {
                if !ids.contains(&v.id) {
                    return false;
                }
            }
        }
        if skip != "last" && !f.last.is_empty() {
            if !f.last.iter().any(|p| last_match(v.last_played, p, now)) {
                return false;
            }
        }
        if f.later && !v.watch_later {
            return false;
        }
        if f.rating > 0 && v.rating < f.rating {
            return false;
        }
        if f.has_note && v.note.trim().is_empty() {
            return false;
        }
        if f.quality_mismatch && v.quality == parser::quality_from_dims(v.w, v.h) {
            return false;
        }
        if f.probe_failed && v.probe_ok {
            return false;
        }
        if f.no_thumb && self.has_thumb(&v.id) {
            return false;
        }
        if f.no_collection {
            if let Some(any) = &f.any_col_ids {
                if any.contains(&v.id) {
                    return false;
                }
            }
        }
        if f.ads && !has_ads_name(&v.name) {
            return false;
        }
        if f.low_res && !is_low_res(v.w, v.h) {
            return false;
        }
        if f.h264_4k && !is_4k_h264(v) {
            return false;
        }
        if f.author_missing && !v.author.trim().is_empty() {
            return false;
        }
        true
    }

    pub fn matching_ids(&self, f: Filters, sort_key: &str, dir: &str) -> Vec<String> {
        let (list, _) = self.snapshot();
        let now = now_float();
        let today_start = start_of_today(now);
        let f = self.prepare_collection(f);
        let mut matched: Vec<&Video> = list
            .iter()
            .filter(|v| self.match_v(v, &f, "", now, today_start))
            .collect();
        let desc = dir == "desc";
        if sort_key == "role" && f.collection_order.is_some() {
            let order = f.collection_order.clone().unwrap();
            let cmp = |a: &&Video, b: &&Video| collection_less(&order, a, b);
            if desc {
                matched.sort_by(|a, b| cmp(b, a));
            } else {
                matched.sort_by(cmp);
            }
        } else {
            let cmp = |a: &&Video, b: &&Video| less_video(sort_key, a, b);
            if desc {
                matched.sort_by(|a, b| cmp(b, a));
            } else {
                matched.sort_by(cmp);
            }
        }
        matched.iter().map(|v| v.id.clone()).collect()
    }

    pub fn query_page(&self, f: Filters, sort_key: &str, dir: &str, page: i64, page_size: i64) -> PageResult {
        let mut page = page.max(1);
        let mut page_size = page_size;
        if page_size <= 0 {
            page_size = DEFAULT_PAGE_SIZE;
        }
        if page_size > MAX_PAGE_SIZE {
            page_size = MAX_PAGE_SIZE;
        }
        let now = now_float();
        let today_start = start_of_today(now);
        let f = self.prepare_collection(f);
        let (list, roots) = self.snapshot();
        let root_names: HashMap<String, String> = roots.iter().map(|r| (r.id.clone(), r.name.clone())).collect();

        let mut matched: Vec<&Video> = Vec::new();
        let mut total_bytes: i64 = 0;
        for v in &list {
            if self.match_v(v, &f, "", now, today_start) {
                matched.push(v);
                if v.size > 0 {
                    total_bytes += v.size;
                }
            }
        }
        let desc = dir == "desc";
        if sort_key == "role" && f.collection_order.is_some() {
            let order = f.collection_order.clone().unwrap();
            if desc {
                matched.sort_by(|a, b| collection_less(&order, b, a));
            } else {
                matched.sort_by(|a, b| collection_less(&order, a, b));
            }
        } else if desc {
            matched.sort_by(|a, b| less_video(sort_key, b, a));
        } else {
            matched.sort_by(|a, b| less_video(sort_key, a, b));
        }
        let total = matched.len() as i64;
        let mut pages = 1i64;
        if total > 0 {
            pages = (total + page_size - 1) / page_size;
        }
        if page > pages {
            page = pages;
        }
        let start = (((page - 1) * page_size).max(0) as usize).min(matched.len());
        let end = ((page * page_size).max(0) as usize).min(matched.len());
        let mut items = Vec::with_capacity(end - start);
        for v in &matched[start..end] {
            items.push(Item {
                video: (*v).clone(),
                root_name: root_names.get(&v.root_id).cloned().unwrap_or_default(),
                has_thumb: self.has_thumb(&v.id),
                portrait: v.h > v.w && v.w > 0,
                orientation: orient_of(v),
                title_zh: parser::title_zh_for(&v.title),
            });
        }

        // ---- 分面统计 ----
        #[derive(Default)]
        struct Counter {
            status: BTreeMap<String, i64>,
            fav1: i64,
            role: HashMap<String, i64>,
            author: HashMap<String, i64>,
            month: HashMap<String, i64>,
            variant: HashMap<String, i64>,
            vcode: HashMap<String, i64>,
            quality: HashMap<String, i64>,
            orient: BTreeMap<String, i64>,
            fps: BTreeMap<String, i64>,
            codec: HashMap<String, i64>,
            ext: HashMap<String, i64>,
            dur: BTreeMap<String, i64>,
            size: BTreeMap<String, i64>,
            play: BTreeMap<String, i64>,
            tags: HashMap<String, i64>,
            untagged: i64,
            flags: HashMap<String, i64>,
            added: BTreeMap<String, i64>,
            last: BTreeMap<String, i64>,
            marks: i64,
            root_count: HashMap<String, i64>,
            root_dirs: HashMap<String, HashMap<String, i64>>,
        }
        impl Counter {
            fn new() -> Self {
                Counter {
                    status: [("unwatched", 0), ("watching", 0), ("watched", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    fav1: 0,
                    role: HashMap::new(),
                    author: HashMap::new(),
                    month: HashMap::new(),
                    variant: HashMap::new(),
                    vcode: HashMap::new(),
                    quality: HashMap::new(),
                    orient: [("landscape", 0), ("portrait", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    fps: [("60", 0), ("30", 0), ("other", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    codec: HashMap::new(),
                    ext: HashMap::new(),
                    dur: [("<1", 0), ("1-3", 0), ("3-5", 0), (">5", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    size: [("<100", 0), ("100-500", 0), ("500-1G", 0), ("1-2G", 0), (">2G", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    play: [("never", 0), ("played", 0), ("half", 0), ("many", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    tags: HashMap::new(),
                    untagged: 0,
                    flags: HashMap::new(),
                    added: [("today", 0), ("7d", 0), ("30d", 0), ("older", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    last: [("7d", 0), ("30d", 0), ("older", 0), ("never", 0)].iter().map(|(k, v)| (k.to_string(), *v)).collect(),
                    marks: 0,
                    root_count: HashMap::new(),
                    root_dirs: HashMap::new(),
                }
            }
            fn add(&mut self, k: &str, v: &Video, now: f64, today_start: f64) {
                match k {
                    "status" => *self.status.entry(v.status.clone()).or_insert(0) += 1,
                    "fav" => {
                        if v.favorite {
                            self.fav1 += 1
                        }
                    }
                    "role" => {
                        if !v.role.is_empty() {
                            *self.role.entry(v.role.clone()).or_insert(0) += 1
                        }
                    }
                    "author" => {
                        if !v.author.is_empty() {
                            *self.author.entry(v.author.clone()).or_insert(0) += 1
                        }
                    }
                    "work_month" => {
                        if !v.work_month.is_empty() {
                            *self.month.entry(v.work_month.clone()).or_insert(0) += 1
                        }
                    }
                    "variant" => *self.variant.entry(v.variant.clone()).or_insert(0) += 1,
                    "vcode" => {
                        for c in &v.variant_codes {
                            *self.vcode.entry(c.clone()).or_insert(0) += 1
                        }
                    }
                    "quality" => *self.quality.entry(v.quality.clone()).or_insert(0) += 1,
                    "orient" => *self.orient.entry(orient_of(v)).or_insert(0) += 1,
                    "fps" => *self.fps.entry(parser::fps_bucket(v.fps)).or_insert(0) += 1,
                    "codec" => {
                        let c = if v.codec.is_empty() { "other".into() } else { v.codec.clone() };
                        *self.codec.entry(c).or_insert(0) += 1
                    }
                    "ext" => *self.ext.entry(v.ext.to_lowercase()).or_insert(0) += 1,
                    "dur" => *self.dur.entry(parser::duration_bucket(v.duration)).or_insert(0) += 1,
                    "size" => *self.size.entry(parser::size_bucket(v.size)).or_insert(0) += 1,
                    "play" => {
                        for k in ["never", "played", "half", "many"] {
                            if play_match(v, k) {
                                *self.play.entry(k.to_string()).or_insert(0) += 1
                            }
                        }
                    }
                    "tags" => {
                        for t in &v.tags {
                            *self.tags.entry(t.clone()).or_insert(0) += 1
                        }
                        if v.tags.is_empty() {
                            self.untagged += 1;
                        }
                    }
                    "flags" => {
                        for fl in &v.flags {
                            *self.flags.entry(fl.clone()).or_insert(0) += 1
                        }
                    }
                    "added" => {
                        for k in ["today", "7d", "30d", "older"] {
                            if added_match(v.added, k, now, today_start) {
                                *self.added.entry(k.to_string()).or_insert(0) += 1
                            }
                        }
                    }
                    "last" => {
                        for k in ["7d", "30d", "older", "never"] {
                            if last_match(v.last_played, k, now) {
                                *self.last.entry(k.to_string()).or_insert(0) += 1
                            }
                        }
                    }
                    "marks" => {
                        if !v.marks.is_empty() {
                            self.marks += 1
                        }
                    }
                    "root" => {
                        if !v.root_id.is_empty() {
                            *self.root_count.entry(v.root_id.clone()).or_insert(0) += 1;
                            if !v.rel_dir.is_empty() {
                                *self
                                    .root_dirs
                                    .entry(v.root_id.clone())
                                    .or_default()
                                    .entry(v.rel_dir.clone())
                                    .or_insert(0) += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let all_keys = [
            "status", "fav", "role", "author", "work_month", "variant", "vcode", "quality", "orient", "fps",
            "codec", "ext", "dur", "size", "play", "tags", "flags", "added", "last", "marks", "root",
        ];
        let mut active_skips: Vec<&str> = Vec::new();
        if !f.status.is_empty() {
            active_skips.push("status");
        }
        if f.fav {
            active_skips.push("fav");
        }
        if !f.roles.is_empty() {
            active_skips.push("role");
        }
        if !f.authors.is_empty() {
            active_skips.push("author");
        }
        if !f.work_months.is_empty() {
            active_skips.push("work_month");
        }
        if !f.variants.is_empty() {
            active_skips.push("variant");
        }
        if !f.vcodes.is_empty() {
            active_skips.push("vcode");
        }
        if !f.qualities.is_empty() {
            active_skips.push("quality");
        }
        if !f.orients.is_empty() {
            active_skips.push("orient");
        }
        if !f.fps.is_empty() {
            active_skips.push("fps");
        }
        if !f.codecs.is_empty() {
            active_skips.push("codec");
        }
        if !f.exts.is_empty() {
            active_skips.push("ext");
        }
        if !f.durs.is_empty() {
            active_skips.push("dur");
        }
        if !f.sizes.is_empty() {
            active_skips.push("size");
        }
        if !f.plays.is_empty() {
            active_skips.push("play");
        }
        if !f.flags.is_empty() {
            active_skips.push("flags");
        }
        if !f.tags.is_empty() || f.untagged {
            active_skips.push("tags");
        }
        if f.has_marks {
            active_skips.push("marks");
        }
        if !f.root.is_empty() || !f.subs.is_empty() {
            active_skips.push("root");
        }
        if !f.added.is_empty() {
            active_skips.push("added");
        }
        if !f.last.is_empty() {
            active_skips.push("last");
        }
        let mut cnt = Counter::new();
        for v in &list {
            if self.match_v(v, &f, "", now, today_start) {
                for k in all_keys {
                    cnt.add(k, v, now, today_start);
                }
            } else {
                for skip in &active_skips {
                    if self.match_v(v, &f, skip, now, today_start) {
                        cnt.add(skip, v, now, today_start);
                    }
                }
            }
        }
        let mut work_month: Vec<FacetItem> = cnt
            .month
            .iter()
            .filter(|(_, c)| **c > 0)
            .map(|(k, c)| FacetItem { name: k.clone(), count: *c })
            .collect();
        work_month.sort_by(|a, b| b.name.cmp(&a.name));
        let mut roots_facets = Vec::new();
        for r in &roots {
            let dirs_map = cnt.root_dirs.get(&r.id).cloned().unwrap_or_default();
            roots_facets.push(RootFacet {
                id: r.id.clone(),
                path: r.path.clone(),
                name: display_root_name(r),
                count: *cnt.root_count.get(&r.id).unwrap_or(&0),
                dirs: parser::sort_facet_items(&dirs_map, &[]),
            });
        }
        let mut status = BTreeMap::new();
        status.insert("unwatched".into(), *cnt.status.get("unwatched").unwrap_or(&0));
        status.insert("watching".into(), *cnt.status.get("watching").unwrap_or(&0));
        status.insert("watched".into(), *cnt.status.get("watched").unwrap_or(&0));
        let mut fav = BTreeMap::new();
        fav.insert("1".into(), cnt.fav1);
        let facets = Facets {
            status,
            fav,
            role: parser::sort_facet_items(&cnt.role, &[]),
            author: parser::sort_facet_items(&cnt.author, &[]),
            work_month,
            variant: parser::sort_facet_items(&cnt.variant, &crate::parser::VARIANT_ORDER.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
            vcode: parser::sort_facet_items(&cnt.vcode, &[]),
            quality: parser::sort_facet_items(&cnt.quality, &crate::parser::QUALITY_ORDER.iter().map(|s| s.to_string()).collect::<Vec<_>>()),
            orient: cnt.orient,
            fps: cnt.fps,
            codec: parser::sort_facet_items(&cnt.codec, &[]),
            ext: parser::sort_facet_items(&cnt.ext, &[]),
            dur: cnt.dur,
            size: cnt.size,
            play: cnt.play,
            tags: parser::sort_facet_items(&cnt.tags, &[]),
            untagged: cnt.untagged,
            flags: parser::sort_facet_items(&cnt.flags, &[]),
            added: cnt.added,
            last: cnt.last,
            marks: cnt.marks,
            roots: roots_facets,
        };
        PageResult {
            ok: true,
            total,
            total_bytes,
            page,
            pages,
            page_size,
            items,
            facets,
        }
    }

    pub fn state(&self, mpv: bool, ffprobe: bool, ffmpeg: bool, scanning: i64, thumbs_pending: i64) -> StateResp {
        let st = self.mu.read().unwrap();
        let mut counts: BTreeMap<String, i64> = BTreeMap::new();
        counts.insert("all".into(), st.videos.len() as i64);
        counts.insert("fav".into(), 0);
        counts.insert("watched".into(), 0);
        counts.insert("watching".into(), 0);
        counts.insert("unwatched".into(), 0);
        counts.insert("later".into(), 0);
        let mut root_count: HashMap<String, i64> = HashMap::new();
        let mut total_bytes = 0i64;
        for v in st.videos.values() {
            if v.favorite {
                *counts.get_mut("fav").unwrap() += 1;
            }
            let s = if v.status.is_empty() { "unwatched" } else { &v.status };
            *counts.entry(s.to_string()).or_insert(0) += 1;
            if v.watch_later {
                *counts.get_mut("later").unwrap() += 1;
            }
            *root_count.entry(v.root_id.clone()).or_insert(0) += 1;
            if v.size > 0 {
                total_bytes += v.size;
            }
        }
        let mut root_views: Vec<RootView> = st
            .roots
            .iter()
            .map(|r| RootView {
                id: r.id.clone(),
                path: r.path.clone(),
                name: display_root_name(r),
                count: *root_count.get(&r.id).unwrap_or(&0),
            })
            .collect();
        root_views.sort_by(|a, b| a.name.cmp(&b.name));
        let tag_cnt = Self::tag_counter_locked(&st);
        let mut tags: Vec<FacetItem> = tag_cnt.into_iter().filter(|(_, c)| *c > 0).map(|(k, c)| FacetItem { name: k, count: c }).collect();
        tags.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
        let ignored_count = st.ignored.len() as i64;
        let later_count = *counts.get("later").unwrap_or(&0);
        let total = st.videos.len() as i64;
        let version = st.version;
        let smart_views = st.smart_views.clone();
        let cols = self.collections_locked(&st);
        StateResp {
            version,
            scanning,
            thumbs_pending,
            total,
            total_bytes,
            counts,
            roots: root_views,
            tags,
            smart_views,
            collections: cols,
            mpv,
            ffprobe,
            ffmpeg,
            ignored_count,
            later_count,
            lan: false,
        }
    }

    pub fn storage_stats(&self) -> serde_json::Value {
        let st = self.mu.read().unwrap();
        struct Agg {
            count: i64,
            bytes: i64,
            dirs: HashMap<String, (i64, i64)>,
        }
        let mut aggs: HashMap<String, Agg> = HashMap::new();
        let mut root_paths: HashMap<String, String> = HashMap::new();
        let mut root_names: HashMap<String, String> = HashMap::new();
        for r in &st.roots {
            root_paths.insert(r.id.clone(), r.path.clone());
            root_names.insert(r.id.clone(), display_root_name(r));
        }
        let mut total_bytes = 0i64;
        for v in st.videos.values() {
            let sz = v.size.max(0);
            total_bytes += sz;
            let a = aggs.entry(v.root_id.clone()).or_insert_with(|| Agg { count: 0, bytes: 0, dirs: HashMap::new() });
            a.count += 1;
            a.bytes += sz;
            let seg = {
                let t = v.rel_dir.trim_matches(|c| c == '\\' || c == '/');
                if t.is_empty() { "（根目录）".to_string() } else { t.to_string() }
            };
            let d = a.dirs.entry(seg).or_insert((0, 0));
            d.0 += 1;
            d.1 += sz;
        }
        let mut roots: Vec<serde_json::Value> = Vec::new();
        for (id, a) in aggs {
            let name = root_names.get(&id).cloned().unwrap_or_else(|| {
                if id.is_empty() { "未归属路径".into() } else { "已移除的路径".into() }
            });
            let mut dirs: Vec<(String, i64, i64)> = a.dirs.into_iter().map(|(n, (c, b))| (n, c, b)).collect();
            dirs.sort_by(|x, y| y.2.cmp(&x.2).then(y.1.cmp(&x.1)).then(x.0.cmp(&y.0)));
            let dirs: Vec<serde_json::Value> = dirs
                .into_iter()
                .map(|(n, c, b)| serde_json::json!({"name": n, "count": c, "bytes": b}))
                .collect();
            roots.push(serde_json::json!({
                "id": id, "path": root_paths.get(&id).cloned().unwrap_or_default(), "name": name,
                "count": a.count, "bytes": a.bytes, "dirs": dirs
            }));
        }
        roots.sort_by(|a, b| {
            let ab = a["bytes"].as_i64().unwrap_or(0);
            let bb = b["bytes"].as_i64().unwrap_or(0);
            bb.cmp(&ab).then_with(|| {
                let an = a["name"].as_str().unwrap_or("").to_lowercase();
                let bn = b["name"].as_str().unwrap_or("").to_lowercase();
                an.cmp(&bn)
            })
        });
        serde_json::json!({"ok": true, "totalCount": st.videos.len(), "totalBytes": total_bytes, "roots": roots})
    }

    pub fn reparse_all(&self) -> i64 {
        let mut st = self.mu.write().unwrap();
        let root_paths: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.path.clone())).collect();
        let author_rules = st.author_rules.clone();
        let ids: Vec<String> = st.videos.keys().cloned().collect();
        for id in &ids {
            let Some(v) = st.videos.get_mut(id) else { continue };
            let rp = root_paths.get(&v.root_id).cloned().unwrap_or_default();
            let parents = parser::parent_dirs_of(&v.path, &rp);
            let stem = file_stem(&v.name);
            let fin = parser::finalize_parsed(&parser::parse_filename(&stem, &parents), v.w, v.h);
            apply_final(v, &fin);
            let raw_author = parser::extract_author(&parents, &rp);
            v.author = apply_author_rules(author_rules.as_ref(), &raw_author);
            v.normalize();
        }
        let cols: HashSet<String> = st.collections.iter().map(|c| c.name.clone()).collect();
        for id in &ids {
            if let Some(v) = st.videos.get_mut(id) {
                self.auto_apply_locked(v, &cols);
            }
        }
        let n = ids.len() as i64;
        st.version += 1;
        self.save_locked(&st);
        n
    }
}

fn upgrade(weak: &Weak<Store>) -> Option<Arc<Store>> {
    weak.upgrade()
}

pub fn save_storage_file(file: &Path, st: &Storage) {
    let Ok(raw) = serde_json::to_vec(st) else { return };
    let tmp = file.with_extension("json.tmp");
    if fs::write(&tmp, &raw).is_ok() {
        let _ = fs::rename(&tmp, file);
    }
}

pub fn clean_tag(t: &str) -> Result<String, String> {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err("标签不能为空".into());
    }
    if t.chars().count() > 24 {
        return Err("标签最长 24 个字符".into());
    }
    Ok(t)
}

pub fn add_tag_unique(tags: Vec<String>, t: &str) -> Vec<String> {
    let low = t.to_lowercase();
    if tags.iter().any(|x| x.to_lowercase() == low) {
        return tags;
    }
    let mut tags = tags;
    tags.push(t.to_string());
    tags
}

pub fn append_unique(list: Vec<String>, v: &str) -> Vec<String> {
    if list.iter().any(|x| x == v) {
        list
    } else {
        let mut l = list;
        l.push(v.to_string());
        l
    }
}

// ---------- 排序比较 ----------

pub fn less_video(sort_key: &str, a: &Video, b: &Video) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let cmp_f = |x: f64, y: f64| x.partial_cmp(&y).unwrap_or(Ordering::Equal);
    match sort_key {
        "author" => {
            let a_nil = a.author.is_empty();
            let b_nil = b.author.is_empty();
            if a_nil != b_nil {
                return if a_nil { Ordering::Greater } else { Ordering::Less };
            }
            nat_compare(&a.author, &b.author).then_with(|| nat_compare(&a.name, &b.name))
        }
        "title" => nat_compare(&parser::title_sort_key(a), &parser::title_sort_key(b)),
        "duration" => cmp_f(a.duration, b.duration),
        "quality" => a.h.cmp(&b.h).then(a.w.cmp(&b.w)),
        "size" => a.size.cmp(&b.size),
        "added" => cmp_f(a.added, b.added),
        "work_month" => a.work_month.cmp(&b.work_month),
        "last_played" => cmp_f(a.last_played, b.last_played),
        "plays" => a.play_count.cmp(&b.play_count),
        "num" => {
            let a_nil = a.num.is_none();
            let b_nil = b.num.is_none();
            if a_nil != b_nil {
                return if a_nil { Ordering::Greater } else { Ordering::Less };
            }
            if let (Some(x), Some(y)) = (a.num, b.num) {
                if x != y {
                    return x.cmp(&y);
                }
            }
            nat_compare(&a.name, &b.name)
        }
        "name" => nat_compare(&a.name, &b.name),
        _ => {
            let a_nil = a.role.is_empty();
            let b_nil = b.role.is_empty();
            if a_nil != b_nil {
                return if a_nil { Ordering::Greater } else { Ordering::Less };
            }
            let c = nat_compare(&a.role, &b.role);
            if c != Ordering::Equal {
                return c;
            }
            let an = a.num.is_none();
            let bn = b.num.is_none();
            if an != bn {
                return if an { Ordering::Greater } else { Ordering::Less };
            }
            if let (Some(x), Some(y)) = (a.num, b.num) {
                if x != y {
                    return x.cmp(&y);
                }
            }
            nat_compare(&a.name, &b.name)
        }
    }
}

pub fn collection_less(order: &HashMap<String, usize>, a: &Video, b: &Video) -> std::cmp::Ordering {
    let oa = order.get(&a.id).copied().unwrap_or(1 << 30);
    let ob = order.get(&b.id).copied().unwrap_or(1 << 30);
    if oa != ob {
        return oa.cmp(&ob);
    }
    nat_compare(&a.name, &b.name)
}

// ---------- 广告名 / 低清 / 4K H264 判定 ----------

pub fn has_ads_name(name: &str) -> bool {
    let n = name.to_lowercase();
    const ADS: &[&str] = &[
        "最新地址", "永久地址", "发布页", "官网", "澳门", "葡京", "威尼斯", "彩金", "娱乐城", "博彩", "百家乐", "足球", "彩票",
        "加微信", "加v", "微信", "qq群", "telegram", "t.me", "tg频道", "app下载", "下载app", "点击进入", "http://", "https://", "www.",
    ];
    ADS.iter().any(|k| n.contains(k))
}

pub fn is_low_res(w: i64, h: i64) -> bool {
    let short = w.min(h);
    short > 0 && short < 720
}

pub fn is_4k_h264(v: &Video) -> bool {
    let c = v.codec.to_lowercase();
    (c.contains("h264") || c.contains("avc")) && (v.w >= 3800 || v.h >= 2000)
}

/// 当前时间的本地日期（供 handler 统计等使用）
pub fn today_string() -> String {
    local_date_string()
}
