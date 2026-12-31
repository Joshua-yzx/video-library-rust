use crate::model::*;
use crate::parser;
use crate::store::*;
use crate::util::*;
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

pub fn rand_hex(n: usize) -> String {
    random_hex_token(n.max(1))
}

pub fn clean_display_name(name: &str, kind: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(format!("{}名称不能为空", kind));
    }
    if name.chars().count() > 40 {
        return Err(format!("{}名称最长 40 个字符", kind));
    }
    Ok(name)
}

// ---------------------------------------------------------------------------
// 智能视图
// ---------------------------------------------------------------------------

impl Store {
    pub fn smart_views(&self) -> Vec<SmartView> {
        self.mu.read().unwrap().smart_views.clone()
    }

    pub fn add_smart_view(&self, name: &str, query: &str) -> Result<SmartView, String> {
        let name = clean_display_name(name, "视图")?;
        let query = query.trim().to_string();
        let mut st = self.mu.write().unwrap();
        if st.smart_views.iter().any(|v| v.name == name) {
            return Err(format!("已存在同名智能视图：{}", name));
        }
        let sv = SmartView {
            id: format!("v{}", rand_hex(4)),
            name,
            query,
            created: now_float(),
        };
        st.smart_views.push(sv.clone());
        st.version += 1;
        self.save_locked(&st);
        Ok(sv)
    }

    pub fn delete_smart_view(&self, id: &str) -> Result<(), String> {
        let mut st = self.mu.write().unwrap();
        let Some(idx) = st.smart_views.iter().position(|v| v.id == id) else {
            return Err("智能视图不存在".into());
        };
        st.smart_views.remove(idx);
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// 合集
// ---------------------------------------------------------------------------

fn col_group_prefix(name: &str) -> String {
    match name.find("｜") {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => String::new(),
    }
}

fn col_group_rest(name: &str) -> String {
    match name.find("｜") {
        Some(i) if i > 0 => name[i + "｜".len()..].to_string(),
        _ => name.to_string(),
    }
}

impl Store {
    pub fn collections_locked(&self, st: &Storage) -> Vec<CollectionSummary> {
        let mut out = Vec::with_capacity(st.collections.len());
        for c in &st.collections {
            let mut cnt = 0i64;
            let mut watched = 0i64;
            let mut cover = String::new();
            for id in &c.video_ids {
                let Some(v) = st.videos.get(id) else { continue };
                cnt += 1;
                if v.status == "watched" {
                    watched += 1;
                }
                if cover.is_empty() && self.has_thumb(id) {
                    cover = id.clone();
                }
            }
            if cover.is_empty() {
                if let Some(first) = c.video_ids.first() {
                    cover = first.clone();
                }
            }
            out.push(CollectionSummary {
                id: c.id.clone(),
                name: c.name.clone(),
                count: cnt,
                watched,
                cover_id: cover,
                created: c.created,
            });
        }
        out
    }

    pub fn collections(&self) -> Vec<CollectionSummary> {
        let st = self.mu.read().unwrap();
        self.collections_locked(&st)
    }

    pub fn add_collection(&self, name: &str, ids: &[String]) -> Result<(Collection, i64), String> {
        let name = clean_display_name(name, "合集")?;
        let mut st = self.mu.write().unwrap();
        if st.collections.iter().any(|c| c.name == name) {
            return Err(format!("已存在同名合集：{}", name));
        }
        let valid: Vec<String> = valid_ids_locked(&st, ids);
        let col = Collection {
            id: format!("c{}", rand_hex(4)),
            name,
            created: now_float(),
            video_ids: valid.clone(),
        };
        st.collections.push(col.clone());
        st.version += 1;
        self.save_locked(&st);
        Ok((col, valid.len() as i64))
    }

    pub fn add_to_collection(&self, id: &str, ids: &[String]) -> Result<(i64, i64), String> {
        let mut st = self.mu.write().unwrap();
        let valid = valid_ids_locked(&st, ids);
        let valid_set: HashSet<String> = st.videos.keys().cloned().collect();
        let c = st.collections.iter_mut().find(|c| c.id == id).ok_or_else(|| "合集不存在".to_string())?;
        let mut exist: HashSet<String> = c.video_ids.iter().cloned().collect();
        let mut added = 0i64;
        for x in valid {
            if exist.insert(x.clone()) {
                c.video_ids.push(x);
                added += 1;
            }
        }
        let total = c.video_ids.iter().filter(|x| valid_set.contains(*x)).count() as i64;
        if added > 0 {
            st.version += 1;
            self.save_locked(&st);
        }
        Ok((added, total))
    }

    pub fn remove_from_collection(&self, id: &str, ids: &[String]) -> Result<i64, String> {
        let mut st = self.mu.write().unwrap();
        let c = st.collections.iter_mut().find(|c| c.id == id).ok_or_else(|| "合集不存在".to_string())?;
        let rm: HashSet<&String> = ids.iter().collect();
        let before = c.video_ids.len();
        c.video_ids.retain(|x| !rm.contains(x));
        let removed = (before - c.video_ids.len()) as i64;
        if removed > 0 {
            st.version += 1;
            self.save_locked(&st);
        }
        Ok(removed)
    }

    pub fn rename_collection(&self, id: &str, name: &str) -> Result<(), String> {
        let name = clean_display_name(name, "合集")?;
        let mut st = self.mu.write().unwrap();
        if st.collections.iter().any(|o| o.id != id && o.name == name) {
            return Err(format!("已存在同名合集：{}", name));
        }
        let c = st.collections.iter_mut().find(|c| c.id == id).ok_or_else(|| "合集不存在".to_string())?;
        c.name = name;
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }

    pub fn rename_collection_group(&self, group: &str, name: &str) -> Result<i64, String> {
        let group = group.trim();
        if group.is_empty() || group == "其他" {
            return Err("「其他」是没有前缀「｜」的合集自动归入的分组，请直接重命名合集".into());
        }
        let name = clean_display_name(name, "分组")?;
        if name.chars().count() > 20 {
            return Err("分组名称最长 20 个字符".into());
        }
        if name.contains('｜') || name.contains('|') {
            return Err("分组名称不能包含「｜」".into());
        }
        if name == group {
            return Ok(0);
        }
        let mut st = self.mu.write().unwrap();
        let targets: Vec<usize> = st
            .collections
            .iter()
            .enumerate()
            .filter(|(_, c)| col_group_prefix(&c.name) == group)
            .map(|(i, _)| i)
            .collect();
        if targets.is_empty() {
            return Err("分组不存在或该分组下暂无合集".into());
        }
        if st.collections.iter().any(|c| col_group_prefix(&c.name) == name) {
            return Err(format!("已存在同名分组：{}", name));
        }
        let mut used: HashSet<String> = st.collections.iter().map(|c| c.name.clone()).collect();
        let mut new_names = Vec::new();
        for &i in &targets {
            let nn = format!("{}｜{}", name, col_group_rest(&st.collections[i].name));
            if !used.insert(nn.clone()) {
                return Err(format!("合集名称冲突：{}", nn));
            }
            new_names.push(nn);
        }
        for (k, &i) in targets.iter().enumerate() {
            st.collections[i].name = new_names[k].clone();
        }
        st.version += 1;
        self.save_locked(&st);
        Ok(targets.len() as i64)
    }

    pub fn delete_collection(&self, id: &str) -> Result<(), String> {
        let mut st = self.mu.write().unwrap();
        let Some(idx) = st.collections.iter().position(|c| c.id == id) else {
            return Err("合集不存在".into());
        };
        st.collections.remove(idx);
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }

    pub fn reorder_collection(&self, id: &str, ids: &[String]) -> Result<(), String> {
        let mut st = self.mu.write().unwrap();
        let c = st.collections.iter_mut().find(|c| c.id == id).ok_or_else(|| "合集不存在".to_string())?;
        let mut given: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for x in ids {
            if c.video_ids.contains(x) && seen.insert(x.clone()) {
                given.push(x.clone());
            }
        }
        let mut out: Vec<String> = Vec::new();
        // 用给定顺序替换这些条目所在位置，其余保持不变
        if given.is_empty() {
            return Ok(());
        }
        let given_set: HashSet<&String> = given.iter().collect();
        let mut gi = 0;
        for x in &c.video_ids {
            if given_set.contains(x) {
                out.push(given[gi].clone());
                gi += 1;
            } else {
                out.push(x.clone());
            }
        }
        c.video_ids = out;
        st.version += 1;
        self.save_locked(&st);
        Ok(())
    }

    pub fn collection_item_ids(&self, cid: &str) -> Vec<String> {
        let st = self.mu.read().unwrap();
        match st.collections.iter().find(|c| c.id == cid) {
            Some(c) => c.video_ids.iter().filter(|id| st.videos.contains_key(*id)).cloned().collect(),
            None => Vec::new(),
        }
    }

    pub fn proxies_done(&self, id: &str) {
        let mut st = self.mu.write().unwrap();
        if let Some(v) = st.videos.get_mut(id) {
            v.proxy_ver += 1;
            st.version += 1;
            self.save_locked(&st);
        }
    }

    pub fn reset_proxy(&self, id: &str) {
        let mut st = self.mu.write().unwrap();
        if let Some(v) = st.videos.get_mut(id) {
            if v.proxy_ver != 0 {
                v.proxy_ver = 0;
                st.version += 1;
                self.save_locked(&st);
            }
        }
    }
}

fn valid_ids_locked(st: &Storage, ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for x in ids {
        if x.is_empty() || seen.contains(x) {
            continue;
        }
        if st.videos.contains_key(x) {
            seen.insert(x.clone());
            out.push(x.clone());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 待归类工作台
// ---------------------------------------------------------------------------

impl Store {
    pub fn marks_overview(&self) -> Vec<FacetItem> {
        let st = self.mu.read().unwrap();
        let mut cnt: HashMap<String, i64> = HashMap::new();
        for v in st.videos.values() {
            for m in &v.marks {
                *cnt.entry(m.clone()).or_insert(0) += 1;
            }
        }
        parser::sort_facet_items(&cnt, &[])
    }

    pub fn resolve_mark_all(&self, mark: &str, action: &str) -> Result<(i64, i32), String> {
        let mark = mark.trim();
        if mark.is_empty() {
            return Err("标记不能为空".into());
        }
        if !matches!(action, "tag" | "variantCode" | "batch" | "ignore") {
            return Err("不支持的处理方式".into());
        }
        let ct = if action == "tag" { clean_tag(mark)? } else { mark.to_string() };
        let mut st = self.mu.write().unwrap();
        let mut affected = 0i64;
        for v in st.videos.values_mut() {
            if !v.marks.iter().any(|m| m == mark) {
                continue;
            }
            affected += 1;
            v.marks.retain(|m| m != mark);
            match action {
                "tag" => v.tags = add_tag_unique(v.tags.clone(), &ct),
                "variantCode" => v.variant_codes = append_unique(v.variant_codes.clone(), mark),
                "batch" => v.batch = mark.to_string(),
                "ignore" => v.ignored_marks = append_unique(v.ignored_marks.clone(), mark),
                _ => {}
            }
        }
        if affected == 0 {
            return Err(format!("没有视频包含该标记：{}", mark));
        }
        st.version += 1;
        self.save_locked(&st);
        Ok((affected, st.version))
    }
}

// ---------------------------------------------------------------------------
// 评分/备注、统计、关联推荐
// ---------------------------------------------------------------------------

impl Store {
    pub fn set_meta(&self, id: &str, rating: Option<i64>, note: Option<&str>) -> Result<Item, String> {
        let mut st = self.mu.write().unwrap();
        {
            let v = st.videos.get_mut(id).ok_or_else(|| "video not found".to_string())?;
            if let Some(r) = rating {
                v.rating = r.clamp(0, 5);
            }
            if let Some(n) = note {
                let n = n.trim();
                v.note = n.chars().take(500).collect();
            }
        }
        st.version += 1;
        self.save_locked(&st);
        let roots: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
        let v = st.videos.get(id).unwrap();
        let item = Item {
            video: v.clone(),
            root_name: roots.get(&v.root_id).cloned().unwrap_or_default(),
            has_thumb: self.has_thumb(&v.id),
            portrait: v.h > v.w && v.w > 0,
            orientation: orient_of(v),
            title_zh: parser::title_zh_for(&v.title),
        };
        Ok(item)
    }

    pub fn health_sections(&self) -> Vec<serde_json::Value> {
        let st = self.mu.read().unwrap();
        let col_ids: HashSet<&String> = st.collections.iter().flat_map(|c| c.video_ids.iter()).collect();
        let mut m: HashMap<&str, (i64, i64)> = HashMap::new();
        let mut add = |k: &'static str, sz: i64| {
            let e = m.entry(k).or_insert((0, 0));
            e.0 += 1;
            e.1 += sz;
        };
        let mut fix = (0i64, 0i64);
        for v in st.videos.values() {
            let derived = parser::quality_from_dims(v.w, v.h);
            if v.quality != derived {
                add("quality_mismatch", v.size);
                if !derived.is_empty() && derived != "其它" {
                    fix.0 += 1;
                } else {
                    fix.1 += 1;
                }
            }
            if !v.probe_ok {
                add("probe_failed", v.size);
            }
            if !self.has_thumb(&v.id) {
                add("no_thumb", v.size);
            }
            if v.tags.is_empty() {
                add("untagged", 0);
            }
            if !v.tags.iter().any(|t| t.starts_with("类型｜")) {
                add("no_type", 0);
            }
            if !v.marks.is_empty() {
                add("marks", 0);
            }
            if has_ads_name(&v.name) {
                add("ads", v.size);
            }
            if !col_ids.contains(&v.id) {
                add("no_collection", 0);
            }
            if v.w > 0 && v.h > 0 && is_low_res(v.w, v.h) {
                add("low_res", v.size);
            }
            if is_4k_h264(v) {
                add("h264_4k", v.size);
            }
            if v.author.trim().is_empty() {
                add("author_missing", 0);
            }
        }
        let mk = |key: &str, group: &str, title: &str, sev: &str, params: Option<serde_json::Value>, modal: &str, extra: Option<serde_json::Value>| -> serde_json::Value {
            let (n, bytes) = m.get(key).copied().unwrap_or((0, 0));
            let severity = if n == 0 && sev == "warn" { "ok" } else { sev };
            let mut obj = serde_json::json!({
                "key": key, "group": group, "title": title, "count": n, "bytes": bytes, "severity": severity,
            });
            if let Some(p) = params {
                obj["params"] = p;
            }
            if !modal.is_empty() {
                obj["modal"] = serde_json::json!(modal);
            }
            if let Some(e) = extra {
                if let (Some(o), Some(ev)) = (obj.as_object_mut(), e.as_object()) {
                    for (k, v) in ev {
                        o.insert(k.clone(), v.clone());
                    }
                }
            }
            obj
        };
        vec![
            mk("quality_mismatch", "质量", "画质字段与实测不符", "warn", Some(serde_json::json!({"qualityMismatch": "1"})), "", Some(serde_json::json!({"fixable": fix.0, "skipped": fix.1}))),
            mk("probe_failed", "质量", "无法解码", "warn", Some(serde_json::json!({"probeFailed": "1"})), "", None),
            mk("no_thumb", "质量", "缺缩略图", "info", Some(serde_json::json!({"noThumb": "1"})), "", None),
            mk("untagged", "质量", "未打标签", "info", Some(serde_json::json!({"untagged": "1"})), "", None),
            mk("no_type", "质量", "未打类型标签", "warn", None, "rules", None),
            mk("marks", "质量", "待归类标记", "warn", Some(serde_json::json!({"hasMarks": "1"})), "", None),
            mk("ads", "质量", "广告或容量文件名", "warn", None, "renameClean", None),
            mk("no_collection", "整理", "未入任何合集", "info", Some(serde_json::json!({"noCollection": "1"})), "", None),
            mk("author_missing", "整理", "无作者", "info", Some(serde_json::json!({"authorMissing": "1"})), "", None),
            mk("low_res", "存储", "低清（低于 720P）", "info", Some(serde_json::json!({"lowRes": "1"})), "", None),
            mk("h264_4k", "存储", "4K H.264 转码候选", "info", None, "transcode", None),
        ]
    }

    pub fn stats(&self) -> serde_json::Value {
        let st = self.mu.read().unwrap();
        let today = local_date_string();
        let mut total_seconds = 0.0;
        let mut watched = 0i64;
        let mut watching = 0i64;
        let mut later = 0i64;
        let mut rated = 0i64;
        let mut rating_dist: BTreeMap<String, i64> = BTreeMap::new();
        let mut roles: HashMap<String, i64> = HashMap::new();
        let mut authors: HashMap<String, i64> = HashMap::new();
        let mut recent: Vec<&Video> = Vec::new();
        for v in st.videos.values() {
            total_seconds += v.watch_seconds;
            if v.watch_later {
                later += 1;
            }
            match v.status.as_str() {
                "watched" => watched += 1,
                "watching" => watching += 1,
                _ => {}
            }
            if v.rating > 0 {
                rated += 1;
                *rating_dist.entry(v.rating.to_string()).or_insert(0) += 1;
            }
            if !v.role.is_empty() {
                *roles.entry(v.role.clone()).or_insert(0) += 1;
            }
            if !v.author.is_empty() {
                *authors.entry(v.author.clone()).or_insert(0) += 1;
            }
            if v.last_played > 0.0 {
                recent.push(v);
            }
        }
        let mut today_seconds = 0.0;
        let mut daily: Vec<serde_json::Value> = Vec::new();
        if let Some(sd) = &st.stats {
            today_seconds = *sd.daily.get(&today).unwrap_or(&0.0);
            let mut keys: Vec<&String> = sd.daily.keys().collect();
            keys.sort();
            let start = keys.len().saturating_sub(30);
            for k in &keys[start..] {
                daily.push(serde_json::json!({"date": k, "seconds": sd.daily[*k]}));
            }
        }
        recent.sort_by(|a, b| b.last_played.partial_cmp(&a.last_played).unwrap_or(std::cmp::Ordering::Equal));
        let roots: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
        let recent_items: Vec<Item> = recent
            .iter()
            .take(12)
            .map(|v| Item {
                video: (*v).clone(),
                root_name: roots.get(&v.root_id).cloned().unwrap_or_default(),
                has_thumb: self.has_thumb(&v.id),
                portrait: v.h > v.w && v.w > 0,
                orientation: orient_of(v),
                title_zh: parser::title_zh_for(&v.title),
            })
            .collect();
        let top = |map: HashMap<String, i64>, n: usize| -> Vec<FacetItem> {
            let mut v: Vec<FacetItem> = map.into_iter().map(|(k, c)| FacetItem { name: k, count: c }).collect();
            v.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
            v.truncate(n);
            v
        };
        serde_json::json!({
            "ok": true, "total": st.videos.len(), "total_seconds": total_seconds, "today_seconds": today_seconds,
            "daily": daily, "watched": watched, "watching": watching, "later": later, "rated": rated,
            "rating_dist": rating_dist, "top_roles": top(roles, 10), "top_authors": top(authors, 10), "recent": recent_items,
        })
    }

    pub fn related(&self, id: &str) -> Vec<serde_json::Value> {
        let st = self.mu.read().unwrap();
        let Some(v) = st.videos.get(id) else { return vec![] };
        let roots: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.name.clone())).collect();
        let item_of = |o: &Video| Item {
            video: o.clone(),
            root_name: roots.get(&o.root_id).cloned().unwrap_or_default(),
            has_thumb: self.has_thumb(&o.id),
            portrait: o.h > o.w && o.w > 0,
            orientation: orient_of(o),
            title_zh: parser::title_zh_for(&o.title),
        };
        let mut groups: Vec<serde_json::Value> = Vec::new();
        // 同系列：同一子目录下的其它集
        let root_path = st.roots.iter().find(|r| r.id == v.root_id).map(|r| r.path.clone()).unwrap_or_default();
        let vdir = path_dir(&v.path);
        let mut same_folder = false;
        if !root_path.is_empty() {
            let rp = norm_path(&root_path);
            let vd = norm_path(&vdir);
            if vd != rp {
                let parent = path_dir(&vd);
                if parent != rp && !parent.is_empty() {
                    same_folder = true;
                }
            }
        }
        if same_folder {
            let mut list: Vec<&Video> = st
                .videos
                .values()
                .filter(|o| o.id != id && o.root_id == v.root_id && norm_path(&path_dir(&o.path)) == norm_path(&vdir))
                .collect();
            if !list.is_empty() {
                list.sort_by(|a, b| match (a.num, b.num) {
                    (Some(x), Some(y)) if x != y => x.cmp(&y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    _ => a.name.cmp(&b.name),
                });
                let base = path_file_name(&vdir);
                groups.push(serde_json::json!({
                    "key": "folder", "label": format!("同系列其他集：{}", base), "param": "q", "value": base,
                    "count": list.len(), "items": list.iter().map(|o| item_of(o)).collect::<Vec<_>>(),
                }));
            }
        }
        let mut defs: Vec<(&str, &str, &str, String)> = Vec::new();
        if !v.role.is_empty() {
            defs.push(("role", "同角色", "role", v.role.clone()));
        }
        if !v.author.is_empty() {
            defs.push(("author", "同作者", "author", v.author.clone()));
        }
        if !v.artist.is_empty() {
            defs.push(("artist", "同歌手", "artist", v.artist.clone()));
        }
        if !v.song.is_empty() && v.song != v.title {
            defs.push(("song", "同歌", "q", v.song.clone()));
        }
        for (key, label, param, value) in defs {
            let mut list: Vec<&Video> = st
                .videos
                .values()
                .filter(|o| {
                    if o.id == id {
                        return false;
                    }
                    match key {
                        "role" => o.role == v.role,
                        "author" => o.author == v.author,
                        "artist" => o.artist == v.artist,
                        "song" => o.song.eq_ignore_ascii_case(&v.song),
                        _ => false,
                    }
                })
                .collect();
            if list.is_empty() {
                continue;
            }
            list.sort_by(|a, b| (b.w * b.h).cmp(&(a.w * a.h)));
            let count = list.len();
            list.truncate(6);
            groups.push(serde_json::json!({
                "key": key, "label": format!("{}：{}", label, value), "param": param, "value": value,
                "count": count, "items": list.iter().map(|o| item_of(o)).collect::<Vec<_>>(),
            }));
        }
        groups
    }
}

// ---------------------------------------------------------------------------
// 画质校正 / 作者归一管理
// ---------------------------------------------------------------------------

impl Store {
    pub fn quality_fix_report(&self, st: &Storage) -> serde_json::Value {
        #[derive(Default)]
        struct G {
            from: String,
            to: String,
            count: i64,
            bytes: i64,
        }
        let mut groups: Vec<G> = Vec::new();
        let mut idx: HashMap<String, usize> = HashMap::new();
        let (mut total, mut affected, mut skipped, mut bytes) = (0i64, 0i64, 0i64, 0i64);
        for v in st.videos.values() {
            total += 1;
            let derived = parser::quality_from_dims(v.w, v.h);
            if derived.is_empty() || derived == "其它" {
                if v.quality != derived {
                    skipped += 1;
                }
                continue;
            }
            if v.quality == derived {
                continue;
            }
            let key = format!("{}\0{}", v.quality, derived);
            if let Some(&i) = idx.get(&key) {
                groups[i].count += 1;
                groups[i].bytes += v.size;
            } else {
                idx.insert(key, groups.len());
                groups.push(G { from: v.quality.clone(), to: derived.clone(), count: 1, bytes: v.size });
            }
            affected += 1;
            bytes += v.size;
        }
        groups.sort_by(|a, b| b.count.cmp(&a.count).then(a.from.cmp(&b.from)).then(a.to.cmp(&b.to)));
        let gv: Vec<serde_json::Value> = groups
            .iter()
            .map(|g| serde_json::json!({"from": g.from, "to": g.to, "count": g.count, "bytes": g.bytes}))
            .collect();
        serde_json::json!({"total": total, "affected": affected, "skipped": skipped, "bytes": bytes, "groups": gv})
    }

    pub fn plan_quality_fix(&self) -> serde_json::Value {
        let st = self.mu.read().unwrap();
        self.quality_fix_report(&st)
    }

    pub fn apply_quality_fix(&self) -> (serde_json::Value, i32) {
        let mut st = self.mu.write().unwrap();
        let rep = self.quality_fix_report(&st);
        let affected = rep["affected"].as_i64().unwrap_or(0);
        if affected > 0 {
            for v in st.videos.values_mut() {
                let derived = parser::quality_from_dims(v.w, v.h);
                if !derived.is_empty() && derived != "其它" && v.quality != derived {
                    v.quality = derived;
                }
            }
            st.version += 1;
            self.save_locked(&st);
        }
        let v = st.version;
        (rep, v)
    }

    pub fn authors_report(&self) -> serde_json::Value {
        let st = self.mu.read().unwrap();
        let mut map: HashMap<String, (i64, i64, String)> = HashMap::new();
        for v in st.videos.values() {
            if v.author.trim().is_empty() {
                continue;
            }
            let e = map.entry(v.author.clone()).or_insert((0, 0, v.name.clone()));
            e.0 += 1;
            e.1 += v.size;
            if e.2.is_empty() {
                e.2 = v.name.clone();
            }
        }
        let mut items: Vec<(String, i64, i64, String)> = map.into_iter().map(|(k, (c, b, s))| (k, c, b, s)).collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let items: Vec<serde_json::Value> = items
            .into_iter()
            .map(|(n, c, b, s)| serde_json::json!({"name": n, "count": c, "bytes": b, "sample": s}))
            .collect();
        let mut rules: Vec<serde_json::Value> = Vec::new();
        if let Some(ar) = &st.author_rules {
            let mut aliases: Vec<(&String, &String)> = ar.aliases.iter().collect();
            aliases.sort();
            for (from, to) in aliases {
                rules.push(serde_json::json!({"from": from, "to": to}));
            }
            for h in &ar.hidden {
                rules.push(serde_json::json!({"from": h, "hidden": true}));
            }
        }
        serde_json::json!({"total": items.len(), "items": items, "rules": rules})
    }

    /// action: merge / hide / restore / reset
    pub fn authors_apply(&self, action: &str, from: &[String], to: &str) -> Result<serde_json::Value, String> {
        let mut st = self.mu.write().unwrap();
        let before_rule_count;
        {
            let ar = st.author_rules.get_or_insert_with(AuthorRules::default);
            before_rule_count = ar.aliases.len() + ar.hidden.len();
            match action {
                "merge" => {
                    let to = to.trim();
                    if to.is_empty() {
                        return Err("目标作者不能为空".into());
                    }
                    for f in from {
                        let f = f.trim();
                        if f.is_empty() || f == to {
                            continue;
                        }
                        ar.hidden.retain(|h| !h.eq_ignore_ascii_case(f));
                        ar.aliases.insert(f.to_string(), to.to_string());
                        // 链式：把指向被合并名的规则也改指向新名
                        let keys: Vec<String> = ar.aliases.keys().cloned().collect();
                        for k in keys {
                            if let Some(v) = ar.aliases.get(&k) {
                                if v.eq_ignore_ascii_case(f) {
                                    ar.aliases.insert(k, to.to_string());
                                }
                            }
                        }
                    }
                    ar.aliases.insert(to.to_string(), to.to_string());
                }
                "hide" => {
                    for f in from {
                        let f = f.trim();
                        if f.is_empty() {
                            continue;
                        }
                        ar.aliases.retain(|k, _| !k.eq_ignore_ascii_case(f));
                        if !ar.hidden.iter().any(|h| h.eq_ignore_ascii_case(f)) {
                            ar.hidden.push(f.to_string());
                        }
                    }
                }
                "restore" => {
                    for f in from {
                        let f = f.trim();
                        ar.aliases.retain(|k, _| !k.eq_ignore_ascii_case(f));
                        ar.hidden.retain(|h| !h.eq_ignore_ascii_case(f));
                    }
                }
                "reset" => {
                    *ar = AuthorRules::default();
                }
                _ => return Err("不支持的操作".into()),
            }
            let empty = ar.aliases.is_empty() && ar.hidden.is_empty();
            if empty {
                st.author_rules = None;
            }
        }
        // 重算全部作者
        let root_paths: HashMap<String, String> = st.roots.iter().map(|r| (r.id.clone(), r.path.clone())).collect();
        let rules = st.author_rules.clone();
        let mut affected = 0i64;
        for v in st.videos.values_mut() {
            let rp = root_paths.get(&v.root_id).cloned().unwrap_or_default();
            let raw = parser::extract_author(&parser::parent_dirs_of(&v.path, &rp), &rp);
            let next = apply_author_rules(rules.as_ref(), &raw);
            if next != v.author {
                v.author = next;
                affected += 1;
            }
        }
        let ar = st.author_rules.clone();
        let after = ar.as_ref().map(|r| r.aliases.len() + r.hidden.len()).unwrap_or(0);
        st.version += 1;
        let version = st.version;
        self.save_locked(&st);
        Ok(serde_json::json!({
            "changed": after as i64 - before_rule_count as i64, "affected": affected, "version": version
        }))
    }
}

// ---------------------------------------------------------------------------
// 重复文件检测（精确 / 近似 / 多版本）
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub struct DupItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size: i64,
    pub w: i64,
    pub h: i64,
    pub duration: f64,
    pub codec: String,
    pub fps: f64,
    pub score: f64,
    pub has_thumb: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DupGroup {
    pub id: String,
    pub kind: String,
    pub key: String,
    pub keep_id: String,
    pub savings_bytes: i64,
    pub items: Vec<DupItem>,
}

fn dup_score(v: &Video) -> f64 {
    let bitrate = if v.duration > 0.0 { v.size as f64 * 8.0 / v.duration / 1e6 } else { 0.0 };
    let codec_bonus = if v.codec.eq_ignore_ascii_case("hevc") { 50.0 } else { 0.0 };
    (v.w as f64 * v.h as f64) / 1e6 * 1000.0 + bitrate * 200.0 + v.fps + codec_bonus + v.duration * 0.05
}

fn normalize_dup_name(name: &str) -> String {
    static RE_JUNK: OnceLock<Regex> = OnceLock::new();
    static RE_NONWORD: OnceLock<Regex> = OnceLock::new();
    static RE_ADS: OnceLock<Regex> = OnceLock::new();
    static RE_RESTAG: OnceLock<Regex> = OnceLock::new();
    let re_junk = RE_JUNK.get_or_init(|| {
        Regex::new(r"(?i)(?:\(|\[|【|（)?\s*(?:\d+\s*[vV]\s*(?:\d+(?:\.\d+)?\s*[gG])?|\d+(?:\.\d+)?\s*[gG]|copy|副本|最终版|高清|完整版|无修|中字)\s*(?:\)|\]|】|）)?").unwrap()
    });
    let re_nonword = RE_NONWORD.get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap());
    let re_ads = RE_ADS.get_or_init(|| {
        Regex::new(r"(?i)(?:最新地址|永久地址|发布页|加微信|加V|微信\d*|QQ群?\d*|telegram|t\.me/\S+|www\.\S+|https?://\S+)").unwrap()
    });
    let re_restag = RE_RESTAG.get_or_init(|| Regex::new(r"(?i)\b\d{3,4}[pP]|\b[248][kK]\b|\b\d+fps\b").unwrap());
    let mut stem = file_stem(name);
    stem = re_ads.replace_all(&stem, "").to_string();
    stem = re_restag.replace_all(&stem, " ").to_string();
    stem = re_junk.replace_all(&stem, " ").to_string();
    stem = stem.split_whitespace().collect::<Vec<_>>().join(" ");
    let stem = stem.trim().to_lowercase();
    re_nonword.replace_all(&stem, "").to_string()
}

impl Store {
    pub fn scan_duplicates(&self) -> serde_json::Value {
        let st = self.mu.read().unwrap();
        let list: Vec<&Video> = st.videos.values().collect();
        let mut resp_groups: Vec<DupGroup> = Vec::new();
        let mut used: HashSet<String> = HashSet::new();
        let mk_group = |kind: &str, key: String, vs: Vec<&Video>| -> DupGroup {
            let mut items: Vec<DupItem> = vs
                .iter()
                .map(|v| DupItem {
                    id: v.id.clone(),
                    name: v.name.clone(),
                    path: v.path.clone(),
                    size: v.size,
                    w: v.w,
                    h: v.h,
                    duration: v.duration,
                    codec: v.codec.clone(),
                    fps: v.fps,
                    score: dup_score(v),
                    has_thumb: self.has_thumb(&v.id),
                })
                .collect();
            items.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
            let keep = items.first().map(|x| x.id.clone()).unwrap_or_default();
            let savings: i64 = items.iter().filter(|x| x.id != keep).map(|x| x.size).sum();
            DupGroup { id: key.clone(), kind: kind.into(), key, keep_id: keep, savings_bytes: savings, items }
        };

        // exact：大小 + 时长（0.5s 内）
        let mut by_size: HashMap<i64, Vec<&Video>> = HashMap::new();
        for v in &list {
            if v.size > 0 && !used.contains(&v.id) {
                by_size.entry(v.size).or_default().push(v);
            }
        }
        let mut sizes: Vec<i64> = by_size.keys().cloned().collect();
        sizes.sort();
        for sz in sizes {
            let vs = &by_size[&sz];
            if vs.len() < 2 {
                continue;
            }
            let mut clusters: Vec<Vec<&Video>> = Vec::new();
            for v in vs {
                let mut placed = false;
                for c in clusters.iter_mut() {
                    if (c[0].duration - v.duration).abs() <= 0.5 || c[0].duration == 0.0 || v.duration == 0.0 {
                        c.push(v);
                        placed = true;
                        break;
                    }
                }
                if !placed {
                    clusters.push(vec![v]);
                }
            }
            for c in clusters {
                if c.len() < 2 {
                    continue;
                }
                let key = format!("exact-{}", sz);
                let g = mk_group("exact", key, c.clone());
                for v in c {
                    used.insert(v.id.clone());
                }
                resp_groups.push(g);
            }
        }
        // near：规范化文件名 + 时长相近
        let mut by_name: HashMap<String, Vec<&Video>> = HashMap::new();
        for v in &list {
            if used.contains(&v.id) {
                continue;
            }
            let k = normalize_dup_name(&v.name);
            if k.chars().count() >= 4 {
                by_name.entry(k).or_default().push(v);
            }
        }
        let mut names: Vec<String> = by_name.keys().cloned().collect();
        names.sort();
        for name in names {
            let vs = &by_name[&name];
            if vs.len() < 2 {
                continue;
            }
            let mut clusters: Vec<Vec<&Video>> = Vec::new();
            for v in vs {
                let mut placed = false;
                for c in clusters.iter_mut() {
                    if (c[0].duration - v.duration).abs() <= 2.0 || c[0].duration == 0.0 || v.duration == 0.0 {
                        c.push(v);
                        placed = true;
                        break;
                    }
                }
                if !placed {
                    clusters.push(vec![v]);
                }
            }
            for c in clusters {
                if c.len() < 2 {
                    continue;
                }
                let key = format!("near-{}", name);
                let g = mk_group("near", key, c.clone());
                for v in c {
                    used.insert(v.id.clone());
                }
                resp_groups.push(g);
            }
        }
        // version：同角色同编号的不同画质版本
        let mut by_series: HashMap<String, Vec<&Video>> = HashMap::new();
        for v in &list {
            if used.contains(&v.id) {
                continue;
            }
            if !v.role.is_empty() {
                if let Some(num) = v.num {
                    by_series.entry(format!("{}#{}", v.role, num)).or_default().push(v);
                }
            }
        }
        let mut sks: Vec<String> = by_series.keys().cloned().collect();
        sks.sort();
        for k in sks {
            let vs = &by_series[&k];
            if vs.len() < 2 {
                continue;
            }
            let key = format!("version-{}", k);
            let g = mk_group("version", key, vs.clone());
            resp_groups.push(g);
        }

        let mut totals: BTreeMap<String, i64> = BTreeMap::new();
        totals.insert("exact".into(), 0);
        totals.insert("near".into(), 0);
        totals.insert("version".into(), 0);
        let mut clean_groups = 0i64;
        let mut clean_files = 0i64;
        let mut savings = 0i64;
        let mut total_bytes = 0i64;
        for g in &resp_groups {
            *totals.entry(g.kind.clone()).or_insert(0) += 1;
            if g.kind != "version" {
                clean_groups += 1;
                clean_files += (g.items.len() as i64 - 1).max(0);
                savings += g.savings_bytes;
                total_bytes += g.items.iter().map(|i| i.size).sum::<i64>();
            }
        }
        serde_json::json!({
            "ok": true, "groups": resp_groups, "totals": totals, "clean_groups": clean_groups,
            "clean_files": clean_files, "savings_bytes": savings, "total_bytes": total_bytes,
        })
    }
}

// ---------------------------------------------------------------------------
// 已移出库（忽略列表） & 孤儿数据迁移
// ---------------------------------------------------------------------------

impl Store {
    pub fn is_ignored(&self, full_path: &str) -> bool {
        let key = norm_path(full_path);
        self.mu.read().unwrap().ignored.contains_key(&key)
    }

    pub fn list_ignored(&self) -> Vec<IgnoredItem> {
        let st = self.mu.read().unwrap();
        let mut out: Vec<IgnoredItem> = st.ignored.values().cloned().collect();
        out.sort_by(|a, b| b.added.partial_cmp(&a.added).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    pub fn restore_ignored(&self, paths: &[String]) -> Vec<String> {
        let mut st = self.mu.write().unwrap();
        let want: HashSet<String> = paths.iter().filter(|p| !p.trim().is_empty()).map(|p| norm_path(p)).collect();
        let keys: Vec<String> = st.ignored.keys().cloned().collect();
        let mut restored = Vec::new();
        for k in keys {
            if want.is_empty() || want.contains(&k) {
                if let Some(it) = st.ignored.remove(&k) {
                    restored.push(it.path);
                }
            }
        }
        if !restored.is_empty() {
            st.version += 1;
            self.save_locked(&st);
        }
        restored
    }

    /// 新文件入库时，尝试按「同名 + 同大小 + 同分辨率 + 时长差 ≤ 0.5s」继承失踪文件保留的用户数据。
    pub fn claim_orphan_locked(&self, st: &mut Storage, v: &mut Video) {
        let Some(idx) = st.orphans.iter().position(|o| {
            o.name.eq_ignore_ascii_case(&v.name)
                && o.size == v.size
                && (o.w == 0 || v.w == 0 || o.w == v.w)
                && (o.h == 0 || v.h == 0 || o.h == v.h)
                && (o.duration <= 0.0 || v.duration <= 0.0 || (o.duration - v.duration).abs() <= 0.5)
        }) else {
            return;
        };
        let o = st.orphans.remove(idx);
        if v.tags.is_empty() {
            v.tags = o.tags.clone();
        }
        if v.auto_tags.is_empty() {
            v.auto_tags = o.auto_tags.clone();
        }
        if v.auto_ignored.is_empty() {
            v.auto_ignored = o.auto_ignored.clone();
        }
        if o.favorite {
            v.favorite = true;
        }
        if !o.status.is_empty() && o.status != "unwatched" {
            v.status = o.status.clone();
            v.progress = o.progress;
        }
        v.play_count = v.play_count.max(o.play_count);
        v.last_played = v.last_played.max(o.last_played);
        if o.rating > 0 && v.rating == 0 {
            v.rating = o.rating;
        }
        if v.note.is_empty() {
            v.note = o.note.clone();
        }
        if o.watch_later {
            v.watch_later = true;
            v.watch_later_at = o.watch_later_at;
        }
        if !o.collections.is_empty() {
            for c in st.collections.iter_mut() {
                if o.collections.contains(&c.name) && !c.video_ids.contains(&v.id) {
                    c.video_ids.push(v.id.clone());
                }
            }
        }
    }

    /// 记录失踪文件（保留其用户数据以便后续迁移），最多保留 2000 条 / 30 天。
    pub fn record_orphan(&self, v: &Video, cols: Vec<String>) {
        let mut st = self.mu.write().unwrap();
        let now = now_float();
        st.orphans.retain(|o| now - o.missing_since <= 30.0 * 86400.0);
        if st.orphans.len() >= 2000 {
            st.orphans.remove(0);
        }
        if let Some(ex) = st.orphans.iter_mut().find(|o| o.id == v.id) {
            ex.missing_since = now;
            return;
        }
        st.orphans.push(OrphanItem {
            id: v.id.clone(),
            collections: cols,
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
    }
}
