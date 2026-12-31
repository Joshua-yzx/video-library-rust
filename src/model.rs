use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// 反序列化时把 JSON null 视作默认值（兼容 Go 的 nil slice / nil map 序列化为 null）。
pub fn null_to_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

pub const PARSER_VERSION: i32 = 10;
pub const DEFAULT_PAGE_SIZE: i64 = 48;
pub const MAX_PAGE_SIZE: i64 = 200;

// ---------------------------------------------------------------------------
// 核心数据结构（与 Go 版 library.json 完全兼容）
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SubTrack {
    pub idx: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub codec: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub lang: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "is_false")]
    pub forced: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub default: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ext: String,
}

pub fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Video {
    pub id: String,
    pub path: String,
    pub root_id: String,
    pub name: String,
    pub rel_dir: String,
    pub ext: String,
    pub num: Option<i64>,
    pub role: String,
    pub author: String,
    pub artist: String,
    pub song: String,
    pub title: String,
    pub quality: String,
    pub variant: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub variant_codes: Vec<String>,
    pub batch: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub work_month: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub flags: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub marks: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub ignored_marks: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub tags: Vec<String>,
    pub w: i64,
    pub h: i64,
    pub fps: f64,
    pub duration: f64,
    pub codec: String,
    pub codec_tag: String,
    pub size: i64,
    pub mtime: f64,
    pub added: f64,
    pub favorite: bool,
    pub status: String,
    pub progress: f64,
    pub play_count: i64,
    pub last_played: f64,
    pub thumb_ver: i64,
    pub probe_ok: bool,
    pub parser_ver: i32,
    pub proxy_ver: i64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_ignored: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_collections: Vec<String>,
    #[serde(skip_serializing_if = "is_zero_i32")]
    pub auto_ver: i32,
    #[serde(skip_serializing_if = "is_false")]
    pub watch_later: bool,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub watch_later_at: f64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub rating: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub watch_seconds: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub sub_tracks: Vec<SubTrack>,
    #[serde(skip)]
    pub dup_locked: bool,
}

pub fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}
pub fn is_zero_i64(v: &i64) -> bool {
    *v == 0
}
pub fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Video {
    fn default() -> Self {
        Video {
            id: String::new(),
            path: String::new(),
            root_id: String::new(),
            name: String::new(),
            rel_dir: String::new(),
            ext: String::new(),
            num: None,
            role: String::new(),
            author: String::new(),
            artist: String::new(),
            song: String::new(),
            title: String::new(),
            quality: String::new(),
            variant: String::new(),
            variant_codes: Vec::new(),
            batch: String::new(),
            work_month: String::new(),
            flags: Vec::new(),
            marks: Vec::new(),
            ignored_marks: Vec::new(),
            tags: Vec::new(),
            w: 0,
            h: 0,
            fps: 0.0,
            duration: 0.0,
            codec: String::new(),
            codec_tag: String::new(),
            size: 0,
            mtime: 0.0,
            added: 0.0,
            favorite: false,
            status: String::new(),
            progress: 0.0,
            play_count: 0,
            last_played: 0.0,
            thumb_ver: 0,
            probe_ok: false,
            parser_ver: 0,
            proxy_ver: 0,
            auto_tags: Vec::new(),
            auto_ignored: Vec::new(),
            auto_collections: Vec::new(),
            auto_ver: 0,
            watch_later: false,
            watch_later_at: 0.0,
            rating: 0,
            note: String::new(),
            watch_seconds: 0.0,
            sub_tracks: Vec::new(),
            dup_locked: false,
        }
    }
}

impl Video {
    pub fn normalize(&mut self) {
        if self.status.is_empty() {
            self.status = "unwatched".into();
        }
        if self.variant.is_empty() {
            self.variant = "原版".into();
        }
        if self.quality.is_empty() {
            self.quality = "其它".into();
        }
        if self.title.is_empty() {
            self.title = self.name.clone();
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Root {
    pub id: String,
    pub path: String,
    pub name: String,
    pub added: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SmartView {
    pub id: String,
    pub name: String,
    pub query: String,
    pub created: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub created: f64,
    #[serde(default, deserialize_with = "null_to_default")]
    pub video_ids: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct CollectionSummary {
    pub id: String,
    pub name: String,
    pub count: i64,
    pub watched: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cover_id: String,
    pub created: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct IgnoredItem {
    pub path: String,
    pub name: String,
    pub size: i64,
    pub added: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct StatsData {
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub daily: HashMap<String, f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct OrphanItem {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub collections: Vec<String>,
    pub name: String,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub size: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub w: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub h: i64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub duration: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_tags: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_ignored: Vec<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub favorite: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub progress: f64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub play_count: i64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub last_played: f64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub rating: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "is_false")]
    pub watch_later: bool,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub watch_later_at: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub missing_since: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct AuthorRules {
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub aliases: HashMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub hidden: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Storage {
    pub version: i32,
    #[serde(default, deserialize_with = "null_to_default")]
    pub roots: Vec<Root>,
    pub videos: BTreeMap<String, Video>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub smart_views: Vec<SmartView>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub collections: Vec<Collection>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub ignored: HashMap<String, IgnoredItem>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub cache_max_gb: f64,
    #[serde(skip_serializing_if = "is_false")]
    pub auto_evict: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<StatsData>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[serde(default, deserialize_with = "null_to_default")]
    pub orphans: Vec<OrphanItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author_rules: Option<AuthorRules>,
}

// ---------------------------------------------------------------------------
// 视图 / 响应模型
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
pub struct Item {
    #[serde(flatten)]
    pub video: Video,
    pub root_name: String,
    pub has_thumb: bool,
    pub portrait: bool,
    pub orientation: String,
    pub title_zh: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RootView {
    pub id: String,
    pub path: String,
    pub name: String,
    pub count: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct FacetItem {
    pub name: String,
    pub count: i64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct RootFacet {
    pub id: String,
    pub path: String,
    pub name: String,
    pub count: i64,
    pub dirs: Vec<FacetItem>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Facets {
    pub status: BTreeMap<String, i64>,
    pub fav: BTreeMap<String, i64>,
    pub role: Vec<FacetItem>,
    pub author: Vec<FacetItem>,
    pub work_month: Vec<FacetItem>,
    pub variant: Vec<FacetItem>,
    pub vcode: Vec<FacetItem>,
    pub quality: Vec<FacetItem>,
    pub orient: BTreeMap<String, i64>,
    pub fps: BTreeMap<String, i64>,
    pub codec: Vec<FacetItem>,
    pub ext: Vec<FacetItem>,
    pub dur: BTreeMap<String, i64>,
    pub size: BTreeMap<String, i64>,
    pub play: BTreeMap<String, i64>,
    pub tags: Vec<FacetItem>,
    pub untagged: i64,
    pub flags: Vec<FacetItem>,
    pub added: BTreeMap<String, i64>,
    pub last: BTreeMap<String, i64>,
    pub marks: i64,
    pub roots: Vec<RootFacet>,
}

impl Default for Facets {
    fn default() -> Self {
        let mut status = BTreeMap::new();
        for k in ["unwatched", "watching", "watched"] {
            status.insert(k.into(), 0);
        }
        let bm = |keys: &[&str]| -> BTreeMap<String, i64> {
            let mut m = BTreeMap::new();
            for k in keys {
                m.insert((*k).to_string(), 0);
            }
            m
        };
        Facets {
            status,
            fav: bm(&["1"]),
            role: vec![],
            author: vec![],
            work_month: vec![],
            variant: vec![],
            vcode: vec![],
            quality: vec![],
            orient: bm(&["landscape", "portrait"]),
            fps: bm(&["60", "30", "other"]),
            codec: vec![],
            ext: vec![],
            dur: bm(&["<1", "1-3", "3-5", ">5"]),
            size: bm(&["<100", "100-500", "500-1G", "1-2G", ">2G"]),
            play: bm(&["never", "played", "half", "many"]),
            tags: vec![],
            untagged: 0,
            flags: vec![],
            added: bm(&["today", "7d", "30d", "older"]),
            last: bm(&["7d", "30d", "older", "never"]),
            marks: 0,
            roots: vec![],
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct PageResult {
    pub ok: bool,
    pub total: i64,
    #[serde(rename = "totalBytes")]
    pub total_bytes: i64,
    pub page: i64,
    pub pages: i64,
    #[serde(rename = "pageSize")]
    pub page_size: i64,
    pub items: Vec<Item>,
    pub facets: Facets,
}

#[derive(Serialize, Clone, Debug)]
pub struct StateResp {
    pub version: i32,
    pub scanning: i64,
    pub thumbs_pending: i64,
    pub total: i64,
    pub total_bytes: i64,
    pub counts: BTreeMap<String, i64>,
    pub roots: Vec<RootView>,
    pub tags: Vec<FacetItem>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub smart_views: Vec<SmartView>,
    pub collections: Vec<CollectionSummary>,
    #[serde(rename = "mpv")]
    pub mpv: bool,
    #[serde(rename = "ffprobe")]
    pub ffprobe: bool,
    #[serde(rename = "ffmpeg")]
    pub ffmpeg: bool,
    pub ignored_count: i64,
    pub later_count: i64,
    #[serde(rename = "lan")]
    pub lan: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Filters {
    pub q: String,
    pub status: Vec<String>,
    pub fav: bool,
    pub roles: Vec<String>,
    pub authors: Vec<String>,
    pub work_months: Vec<String>,
    pub variants: Vec<String>,
    pub vcodes: Vec<String>,
    pub qualities: Vec<String>,
    pub orients: Vec<String>,
    pub fps: Vec<String>,
    pub codecs: Vec<String>,
    pub exts: Vec<String>,
    pub durs: Vec<String>,
    pub sizes: Vec<String>,
    pub plays: Vec<String>,
    pub tags: Vec<String>,
    pub tag_mode: String,
    pub flags: Vec<String>,
    pub untagged: bool,
    pub has_marks: bool,
    pub root: String,
    pub subs: Vec<String>,
    pub added: Vec<String>,
    pub last: Vec<String>,
    pub collection: String,
    pub later: bool,
    pub rating: i64,
    pub has_note: bool,
    pub quality_mismatch: bool,
    pub probe_failed: bool,
    pub no_thumb: bool,
    pub no_collection: bool,
    pub ads: bool,
    pub low_res: bool,
    pub h264_4k: bool,
    pub author_missing: bool,
    // 运行期字段（不来自 query）
    pub collection_ids: Option<HashSet<String>>,
    pub any_col_ids: Option<HashSet<String>>,
    pub collection_order: Option<HashMap<String, usize>>,
}

// ---------------------------------------------------------------------------
// 解析结果
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ParsedName {
    pub num: Option<i64>,
    pub role: String,
    pub artist: String,
    pub song: String,
    pub title: String,
    pub quality_name: String,
    pub variant: String,
    pub variant_codes: Vec<String>,
    pub batch: String,
    pub work_month: String,
    pub flags: Vec<String>,
    pub marks: Vec<String>,
    pub ignored: Vec<String>,
    pub raw_marks: Vec<String>,
    pub bracket_roles: Vec<String>,
    pub base_role: String,
}

#[derive(Clone, Debug, Default)]
pub struct FinalFields {
    pub num: Option<i64>,
    pub role: String,
    pub artist: String,
    pub song: String,
    pub title: String,
    pub quality: String,
    pub variant: String,
    pub batch: String,
    pub work_month: String,
    pub variant_codes: Vec<String>,
    pub flags: Vec<String>,
    pub marks: Vec<String>,
    pub ignored_marks: Vec<String>,
    pub parser_ver: i32,
}
