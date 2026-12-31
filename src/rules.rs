use crate::model::*;
use crate::store::*;
use crate::util::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;

pub const RULE_TYPE_PREFIX: &str = "类型｜";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct RuleSet {
    pub version: i32,
    pub rules: Vec<Rule>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub priority: i64,
    pub when: RuleWhen,
    #[serde(rename = "do")]
    pub action: RuleDo,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct RuleWhen {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path_contains_any: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub path_not_contains: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name_regex: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exts: Vec<String>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub min_w: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub max_w: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub current_tag: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct RuleDo {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub add_tags: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub auto_type: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exclusive: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub add_collection: String,
}

pub fn default_rule_set() -> RuleSet {
    RuleSet {
        version: 1,
        rules: vec![
            Rule {
                id: "auto-type".into(),
                name: "按路径识别类型（MMD/真人/里番/同人/写真）".into(),
                enabled: true,
                priority: 10,
                when: RuleWhen::default(),
                action: RuleDo { add_tags: vec![], auto_type: true, exclusive: RULE_TYPE_PREFIX.into(), add_collection: String::new() },
            },
            Rule {
                id: "subtitle-suffix".into(),
                name: "-C / -UC 后缀 → 字幕｜中文字幕".into(),
                enabled: true,
                priority: 20,
                when: RuleWhen { name_regex: r"(?i)(?:-C|-UC)(?:\b|【|\.)".into(), ..Default::default() },
                action: RuleDo { add_tags: vec!["字幕｜中文字幕".into()], ..Default::default() },
            },
            Rule {
                id: "uncensored-uc".into(),
                name: "-UC / -U 后缀 → 版本｜无码（推断，约 85% 把握）".into(),
                enabled: true,
                priority: 21,
                when: RuleWhen { name_regex: r"(?i)(?:-UC|-U)(?:\b|【|\.)".into(), ..Default::default() },
                action: RuleDo { add_tags: vec!["版本｜无码".into()], ..Default::default() },
            },
        ],
    }
}

pub fn load_rule_set(path: &std::path::Path) -> RuleSet {
    if let Ok(raw) = fs::read(path) {
        if let Ok(got) = serde_json::from_slice::<RuleSet>(&raw) {
            if !got.rules.is_empty() || got.version > 0 {
                return got;
            }
        }
    }
    default_rule_set()
}

pub fn validate_rule_set(rs: &mut RuleSet) -> Result<(), String> {
    let mut seen: HashSet<String> = HashSet::new();
    for r in rs.rules.iter_mut() {
        r.id = r.id.trim().to_string();
        if r.id.is_empty() {
            return Err("规则缺少 id".into());
        }
        if !seen.insert(r.id.clone()) {
            return Err(format!("规则 id 重复：{}", r.id));
        }
        if !r.when.name_regex.is_empty() {
            if let Err(e) = Regex::new(&r.when.name_regex) {
                return Err(format!("正则无效（{}）：{}", r.id, e));
            }
        }
        if r.action.add_tags.is_empty() && !r.action.auto_type && r.action.add_collection.is_empty() {
            return Err(format!("规则没有动作（{}）", r.id));
        }
        for t in &r.action.add_tags {
            clean_tag(t)?;
        }
    }
    rs.rules.sort_by_key(|r| r.priority);
    Ok(())
}

pub fn classify_type(path: &str) -> String {
    let p = path.replace('/', "\\").to_lowercase();
    let has = |subs: &[&str]| subs.iter().any(|s| p.contains(&s.to_lowercase()));
    if has(&["\\vam\\", "\\3d同人\\", "\\同人3d\\"]) {
        return "类型｜3D同人".into();
    }
    if has(&["\\mmd\\", "4k mmd\\", "\\白米", "\\心宿三", "maplehutcat"]) {
        return "类型｜MMD".into();
    }
    if has(&["\\dm\\", "\\画质不好", "\\里番"]) {
        return "类型｜里番动画".into();
    }
    if has(&["\\10g\\", "\\图包", "\\福利", "\\写真", "\\cos\\", "\\onlyfans", "\\fantia"]) {
        return "类型｜写真福利".into();
    }
    if has(&["日本番号", "\\real\\", "\\real", "欧美无码", "\\主播\\"]) {
        return "类型｜真人实拍".into();
    }
    String::new()
}

impl Rule {
    pub fn rule_match(&self, v: &Video, manual: &[String]) -> bool {
        let w = &self.when;
        if !w.path_contains_any.is_empty() {
            let p = v.path.replace('/', "\\").to_lowercase();
            let ok = w
                .path_contains_any
                .iter()
                .any(|sub| p.contains(&sub.replace('/', "\\").to_lowercase()));
            if !ok {
                return false;
            }
        }
        if !w.path_not_contains.is_empty() {
            let p = v.path.replace('/', "\\").to_lowercase();
            if w.path_not_contains
                .iter()
                .any(|sub| p.contains(&sub.replace('/', "\\").to_lowercase()))
            {
                return false;
            }
        }
        if !w.name_regex.is_empty() {
            match Regex::new(&w.name_regex) {
                Ok(re) => {
                    if !re.is_match(&v.name) {
                        return false;
                    }
                }
                Err(_) => return false,
            }
        }
        if !w.exts.is_empty() {
            let ok = w
                .exts
                .iter()
                .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&v.ext));
            if !ok {
                return false;
            }
        }
        if w.min_w > 0 && v.w < w.min_w {
            return false;
        }
        if w.max_w > 0 && v.w > w.max_w {
            return false;
        }
        if !w.current_tag.is_empty() && !contains_str(manual, &w.current_tag) {
            return false;
        }
        true
    }
}

impl RuleSet {
    pub fn eval_rules(&self, v: &Video, manual: &[String], existing_cols: &HashSet<String>) -> (Vec<String>, Vec<String>) {
        let mut rules = self.rules.clone();
        rules.sort_by_key(|r| r.priority);
        let manual_lower: HashSet<String> = manual.iter().map(|t| t.to_lowercase()).collect();
        let mut tags: Vec<String> = Vec::new();
        let mut cols: Vec<String> = Vec::new();

        fn add_auto(tags: &mut Vec<String>, manual: &[String], manual_occupied: bool, t: &str, exclusive: &str) {
            if !exclusive.is_empty() {
                let ex = exclusive.to_lowercase();
                if manual_occupied {
                    return;
                }
                let _ = manual;
                if tags
                    .iter()
                    .any(|a| a.to_lowercase().starts_with(&ex) && !a.eq_ignore_ascii_case(t))
                {
                    return;
                }
            }
            if tags.iter().any(|a| a.eq_ignore_ascii_case(t)) {
                return;
            }
            tags.push(t.to_string());
        }

        for r in &rules {
            if !r.enabled || !r.rule_match(v, manual) {
                continue;
            }
            let mut exclusive_occupied = false;
            if !r.action.exclusive.is_empty() {
                let ex = r.action.exclusive.to_lowercase();
                exclusive_occupied = manual.iter().any(|m| m.to_lowercase().starts_with(&ex));
            }
            if r.action.auto_type {
                let t = classify_type(&v.path);
                if !t.is_empty() && !manual_lower.contains(&t.to_lowercase()) {
                    add_auto(&mut tags, manual, exclusive_occupied, &t, &r.action.exclusive);
                }
            }
            for t in &r.action.add_tags {
                if let Ok(ct) = clean_tag(t) {
                    add_auto(&mut tags, manual, exclusive_occupied, &ct, &r.action.exclusive);
                }
            }
            if !r.action.add_collection.is_empty() {
                let mut name = r.action.add_collection.trim().to_string();
                if name.contains("{dir}") {
                    let dir = path_dir(&v.path);
                    name = name.replace("{dir}", &path_file_name(&dir));
                }
                if name.contains("{stem}") {
                    name = name.replace("{stem}", &file_stem(&v.name));
                }
                if !name.is_empty() && existing_cols.contains(&name) && !cols.contains(&name) {
                    cols.push(name);
                }
            }
        }
        (tags, cols)
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RuleDiff {
    pub id: String,
    pub name: String,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub tags_before: Vec<String>,
    pub tags_after: Vec<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct RuleDryRun {
    pub ok: bool,
    pub affected: i64,
    pub added_count: i64,
    pub removed_count: i64,
    pub rule_hits: HashMap<String, i64>,
    pub changed_tags: HashMap<String, i64>,
    pub samples: Vec<RuleDiff>,
    pub version: i32,
}

impl Store {
    pub fn get_rules(&self) -> RuleSet {
        self.rules.read().unwrap().clone()
    }

    pub fn save_rules(&self, rs: &mut RuleSet) -> Result<(), String> {
        validate_rule_set(rs)?;
        if rs.version <= 0 {
            rs.version = 1;
        }
        let raw = serde_json::to_vec_pretty(rs).map_err(|e| e.to_string())?;
        let tmp = self.rules_path.with_extension("json.tmp");
        fs::write(&tmp, raw).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.rules_path).map_err(|e| e.to_string())?;
        *self.rules.write().unwrap() = rs.clone();
        Ok(())
    }

    pub fn reset_rules(&self) -> RuleSet {
        let mut rs = default_rule_set();
        let _ = self.save_rules(&mut rs);
        rs
    }

    pub fn auto_apply_locked(&self, v: &mut Video, existing_cols: &HashSet<String>) {
        let rs = self.rules.read().unwrap().clone();
        let auto_old: HashSet<String> = v.auto_tags.iter().map(|t| t.to_lowercase()).collect();
        let manual: Vec<String> = v.tags.iter().filter(|t| !auto_old.contains(&t.to_lowercase())).cloned().collect();
        let (new_auto, new_cols) = rs.eval_rules(v, &manual, existing_cols);
        let ignored: HashSet<String> = v.auto_ignored.iter().map(|t| t.to_lowercase()).collect();
        let mut tags = manual;
        for t in &new_auto {
            if ignored.contains(&t.to_lowercase()) {
                continue;
            }
            tags = add_tag_unique(tags, t);
        }
        v.tags = tags;
        v.auto_tags = new_auto;
        v.auto_collections = new_cols;
        v.auto_ver = rs.version;
    }

    pub fn reconcile_auto_locked(&self, v: &mut Video, tags: &[String]) {
        if v.auto_tags.is_empty() && v.auto_ignored.is_empty() {
            return;
        }
        let present: HashSet<String> = tags.iter().map(|t| t.to_lowercase()).collect();
        let mut kept_auto = Vec::new();
        for a in &v.auto_tags {
            if present.contains(&a.to_lowercase()) {
                kept_auto.push(a.clone());
            }
        }
        let mut ignored: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for x in &v.auto_ignored {
            let lx = x.to_lowercase();
            if present.contains(&lx) {
                continue;
            }
            if seen.insert(lx) {
                ignored.push(x.clone());
            }
        }
        for a in &v.auto_tags {
            let la = a.to_lowercase();
            if present.contains(&la) {
                continue;
            }
            if seen.insert(la) {
                ignored.push(a.clone());
            }
        }
        v.auto_tags = kept_auto;
        v.auto_ignored = ignored;
    }

    pub fn apply_auto_locked_by_id(&self, id: &str) {
        let existing_cols: HashSet<String> = self.mu.read().unwrap().collections.iter().map(|c| c.name.clone()).collect();
        let mut st = self.mu.write().unwrap();
        if let Some(v) = st.videos.get_mut(id) {
            self.auto_apply_locked(v, &existing_cols);
        }
    }

    pub fn put_video(&self, mut v: Video, save_now: bool) {
        v.normalize();
        let existing_cols: HashSet<String> = self.mu.read().unwrap().collections.iter().map(|c| c.name.clone()).collect();
        let mut st = self.mu.write().unwrap();
        if !st.videos.contains_key(&v.id) {
            self.claim_orphan_locked(&mut st, &mut v);
        }
        self.auto_apply_locked(&mut v, &existing_cols);
        st.videos.insert(v.id.clone(), v);
        if save_now {
            st.version += 1;
            self.save_locked(&st);
        }
    }

    pub fn dry_run_rules(&self, rs: &RuleSet) -> RuleDryRun {
        let st = self.mu.read().unwrap();
        let existing_cols: HashSet<String> = st.collections.iter().map(|c| c.name.clone()).collect();
        let mut out = RuleDryRun {
            ok: true,
            affected: 0,
            added_count: 0,
            removed_count: 0,
            rule_hits: HashMap::new(),
            changed_tags: HashMap::new(),
            samples: Vec::new(),
            version: st.version,
        };
        for v in st.videos.values() {
            let auto_old: HashSet<String> = v.auto_tags.iter().map(|t| t.to_lowercase()).collect();
            let manual: Vec<String> = v.tags.iter().filter(|t| !auto_old.contains(&t.to_lowercase())).cloned().collect();
            let (new_auto, _) = rs.eval_rules(v, &manual, &existing_cols);
            for r in &rs.rules {
                if r.enabled && r.rule_match(v, &manual) {
                    *out.rule_hits.entry(r.id.clone()).or_insert(0) += 1;
                }
            }
            let ignored: HashSet<String> = v.auto_ignored.iter().map(|t| t.to_lowercase()).collect();
            let mut tags = manual.clone();
            for t in &new_auto {
                if ignored.contains(&t.to_lowercase()) {
                    continue;
                }
                tags = add_tag_unique(tags, t);
            }
            let before: HashSet<String> = v.tags.iter().map(|t| t.to_lowercase()).collect();
            let after: HashSet<String> = tags.iter().map(|t| t.to_lowercase()).collect();
            let mut added = Vec::new();
            let mut removed = Vec::new();
            for t in &tags {
                if !before.contains(&t.to_lowercase()) {
                    added.push(t.clone());
                    *out.changed_tags.entry(format!("+{}", t)).or_insert(0) += 1;
                }
            }
            for t in &v.tags {
                if !after.contains(&t.to_lowercase()) {
                    removed.push(t.clone());
                    *out.changed_tags.entry(format!("-{}", t)).or_insert(0) += 1;
                }
            }
            if !added.is_empty() || !removed.is_empty() || v.auto_tags != new_auto {
                out.affected += 1;
                out.added_count += added.len() as i64;
                out.removed_count += removed.len() as i64;
                if out.samples.len() < 20 {
                    out.samples.push(RuleDiff {
                        id: v.id.clone(),
                        name: v.name.clone(),
                        added,
                        removed,
                        tags_before: v.tags.clone(),
                        tags_after: tags,
                    });
                }
            }
        }
        out
    }

    pub fn apply_rules(&self, rs: &mut RuleSet, existing_cols: &HashSet<String>) -> Result<RuleDryRun, String> {
        self.save_rules(rs)?;
        let mut st = self.mu.write().unwrap();
        let mut report = RuleDryRun {
            ok: true,
            affected: 0,
            added_count: 0,
            removed_count: 0,
            rule_hits: HashMap::new(),
            changed_tags: HashMap::new(),
            samples: Vec::new(),
            version: 0,
        };
        let ids: Vec<String> = st.videos.keys().cloned().collect();
        let _ = existing_cols;
        let cols: HashSet<String> = st.collections.iter().map(|c| c.name.clone()).collect();
        for id in ids {
            let Some(v) = st.videos.get_mut(&id) else { continue };
            let before = v.tags.clone();
            self.auto_apply_locked(v, &cols);
            if before != v.tags {
                report.affected += 1;
                if report.samples.len() < 20 {
                    report.samples.push(RuleDiff {
                        id: v.id.clone(),
                        name: v.name.clone(),
                        added: vec![],
                        removed: vec![],
                        tags_before: before,
                        tags_after: v.tags.clone(),
                    });
                }
            }
        }
        st.version += 1;
        self.save_locked(&st);
        report.version = st.version;
        Ok(report)
    }
}
