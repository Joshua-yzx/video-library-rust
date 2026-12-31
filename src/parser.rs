//! 文件名解析子系统。
//!
//! 从 Go 版移植而来，行为与以下 Go 源文件保持一致（一行为单位逐函数对照）：
//!   - `parse.go`     ：正则表、ParsedName 解析（parseFilenameV4）、qualityFromDims、分档、分面排序
//!   - `rolenorm.go`  ：角色文本归一（内嵌 role_map.json）
//!   - `author.go`    ：从父目录提取作者名
//!   - `titlezh.go`   ：标题中文译名（内嵌 title_zh.json / title_zh_words.json）
//!   - `workmonth.go` ：从父目录/文件名解析作品月份（YYYY-MM）
//!
//! 与 Go 的已知差异（均为有意的、影响面极小的改进）：
//!   - 正则中的 `\s`/`\d` 在 Go(RE2) 里是 ASCII 语义，这里 `\d` 已手写为 `[0-9]`，
//!     `\s` 保持 Rust regex 的 Unicode 语义（仅在全角空格等特殊空白上有差别）；
//!   - `\b` 统一写成 `(?-u:\b)` 以复刻 Go 的 ASCII 词边界语义。

use crate::model::{FacetItem, FinalFields, ParsedName, Video, PARSER_VERSION};
use regex::{Captures, Regex};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const VARIANT_ORDER: &[&str] = &["原版", "差分", "差分2", "纯舞"];
pub const QUALITY_ORDER: &[&str] = &["4320P", "2160P", "1440P", "1080P", "720P", "480P", "其它"];
#[allow(dead_code)] // 固定展示顺序（与前端一致），供上层分面/排序使用
pub const SIZE_ORDER: &[&str] = &["<100", "100-500", "500-1G", "1-2G", ">2G"];

const ROLE_MAP_JSON: &str = include_str!("../role_map.json");
const TITLE_ZH_JSON: &str = include_str!("../title_zh.json");
const TITLE_ZH_WORDS_JSON: &str = include_str!("../title_zh_words.json");

// ===========================================================================
// 通用小工具
// ===========================================================================

fn compile(pat: &str) -> Regex {
    // 全部是编译期常量正则；若写错属于程序 bug，直接 panic 暴露。
    Regex::new(pat).unwrap_or_else(|e| panic!("parser: invalid built-in regex {pat:?}: {e}"))
}

/// 等价 Go `strings.Join(strings.Fields(s), " ")`
fn join_fields(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 等价 Go `strings.Trim(s, cutset)`（cutset 为字符集合）
fn trim_chars<'a>(s: &'a str, cutset: &[char]) -> &'a str {
    s.trim_matches(|c| cutset.contains(&c))
}

fn cap<'a>(c: &'a Captures<'_>, i: usize) -> &'a str {
    c.get(i).map(|m| m.as_str()).unwrap_or("")
}

fn end_of(c: &Captures<'_>) -> usize {
    c.get(0).map(|m| m.end()).unwrap_or(0)
}

/// 等价 Go `strconv.Atoi` 失败返回 0 的用法
fn atoi(s: &str) -> i64 {
    s.parse::<i64>().unwrap_or(0)
}

fn append_unique(list: &mut Vec<String>, v: &str) {
    if !list.iter().any(|x| x == v) {
        list.push(v.to_string());
    }
}

fn contains_str(list: &[String], s: &str) -> bool {
    list.iter().any(|x| x == s)
}

fn clean_base(s: &str) -> String {
    let j = join_fields(s);
    trim_chars(&j, &[' ', '-', '_', '·']).to_string()
}

fn left_pad2(n: i64) -> String {
    if n < 10 {
        format!("0{}", n)
    } else {
        format!("{}", n)
    }
}

// ===========================================================================
// parse.go 的正则表
// ===========================================================================

struct ParseRe {
    variant: Regex,
    quality_token: Regex,
    k_quality: Regex,
    k60: Regex,
    cjk: Regex,
    kana: Regex,
    tag_any: Regex,
    tech_suffix: Regex,
    orient_note: Regex,
    role_stop: Regex,
    role_suffix: Regex,
    role_name: Regex,
    han_punct: Regex,
    han_alias: Regex,
    han_alias_full: Regex,
    has_alphanum: Regex,
    alpha_han_only: Regex,
    lead_group: Regex,
    bracket_prefix: Regex,
    non_mv: Regex,
    ignore_folder: Regex,
    skip_folder: Regex,
    date_prefix: Regex,
    dual_num: Regex,
    dot_dual_num: Regex,
    single_dot_num: Regex,
    single_space_nm: Regex,
    single_bare_num: Regex,
    dash_split_a: Regex,
    dash_split_b: Regex,
    dash_split_c: Regex,
    dash_split_cn: Regex,
    serial_folder: Regex,
    has_text: Regex,
    trail_bracket: Regex,
    comma_stop: Regex,
    descriptor: Regex,
    ascii_only: Regex,
    bracket_code: Regex,
    composite_tail: Regex,
    symbol_word: Regex,
    split_amp: Regex,
    pure_code: Regex,
    num_only_piece: Regex,
    latin_style: Regex,
    all_caps_code: Regex,
    latin_letter: Regex,
    bracket_folder: Regex,
}

static PARSE_RE: OnceLock<ParseRe> = OnceLock::new();

fn pre() -> &'static ParseRe {
    PARSE_RE.get_or_init(ParseRe::new)
}

impl ParseRe {
    fn new() -> ParseRe {
        ParseRe {
            variant: compile(r"^(?:原版|差分[0-9]*|纯舞)$"),
            quality_token: compile(r"^(?:[0-9]{3,4}[PpKk]|[248][Kk]|4K60FPS|4[Kk]\s*60帧?)$"),
            k_quality: compile(r"^([248])[Kk]$"),
            k60: compile(r"^4[Kk]\s*60帧?$|^4K60FPS$"),
            cjk: compile(r"\p{Han}"),
            kana: compile(r"[\p{Hiragana}\p{Katakana}]"),
            tag_any: compile(r"【([^【】]*)】|『([^『』]*)』"),
            tech_suffix: compile(r"(?i)[\s_\-\.]+(?:h\.?265|h\.?264|x265|x264|hevc|avc|10bit|8bit)\s*$"),
            orient_note: compile(r"(?i)^(?:vertical|portrait)\s*(?:screen|mode|video)?$|^竖屏$|^横屏$"),
            role_stop: compile(r"的|她|他|我|你|吗|呢|吧|了|之后|时候|工作|晚宴|偶遇|日常|自制|正常|竖屏|孕肚|^[0-9]+月$|^第"),
            role_suffix: compile(r"^(.{2,5}?)(?:孕肚|竖屏|正常|03|_[0-9]+)$"),
            role_name: compile(r"^[\p{Han}·]+$"),
            han_punct: compile(r"[A-Za-z0-9+_()（）]"),
            han_alias: compile(r"([\p{Han}])\s*\([^)]*\)(\s|$)"),
            han_alias_full: compile(r"([\p{Han}])\s*（[^）]*）(\s|$)"),
            has_alphanum: compile(r"[A-Za-z0-9\p{Hiragana}\p{Katakana}\p{Han}]"),
            alpha_han_only: compile(r"[^A-Za-z0-9\p{Han}]"),
            lead_group: compile(r"^\s*(?:\[[^\]]*\]|\([^)]*\)|（[^）]*）)\s+"),
            bracket_prefix: compile(r"^(?:\[[^\]]*\]|\([^)]*\)|（[^）]*）)\s+"),
            non_mv: compile(r"(?i)OVA|THE\s+ANIMATION|字幕|合集|第[0-9一二三四五六七八九十]+[話话巻卷集]|[＃#]\s*[0-9]|S[0-9]+E[0-9]+|中文字幕"),
            ignore_folder: compile(r"分集|合集|汇总|早期|后期|自制|滤镜|字幕|特典|预览|无修|ま|の|く|[0-9]+月"),
            skip_folder: compile(r"(?i)^(?:[0-9]{3,4}[PpKk]|[248][Kk]|1080|720|480|4K|8K|2K|[0-9]{1,2}|00|差分[0-9]*|纯舞|原版|视频|videos?|成品|导出|新建文件夹|mmd|dm|混剪|无衣|全裸|普通|横屏|竖屏)$|^#"),
            date_prefix: compile(r"^([0-9]{4})[.\-]([0-9]{1,2})[.\-]([0-9]{1,2})\s*(.+)$"),
            dual_num: compile(r"^([0-9]{1,2})[\-_]([0-9]{1,2})(?:[\.、]\s*|\s+|$)"),
            dot_dual_num: compile(r"^([0-9]{1,2})\.([0-9]{1,2})(?:\s+|$)"),
            single_dot_num: compile(r"^([0-9]{1,2})\s*[\.、]\s*"),
            single_space_nm: compile(r"^([0-9]{1,2})\s+"),
            single_bare_num: compile(r"^([0-9]{1,2})$"),
            dash_split_a: compile(r"^(.+?)\s+[-–—]\s*(.+)$"),
            dash_split_b: compile(r"^(.+?)\s*[-–—]\s+(.+)$"),
            dash_split_c: compile(r"^([A-Za-z0-9][A-Za-z0-9()'&.!? ]*?)[-–—](.+)$"),
            dash_split_cn: compile(r"^([\p{Han}·]+)\s*[-–—]\s*([A-Za-z0-9].*)$"),
            serial_folder: compile(r"^(?:(?:19|20)[0-9]{2}(?:[-_.][0-9]{1,2}){0,2}|[0-9]{1,4}[-_][0-9]{0,2}|[0-9]{1,3})$"),
            has_text: compile(r"[A-Za-z\p{Hiragana}\p{Katakana}\p{Han}]"),
            trail_bracket: compile(r"\s*\[[^\]]*\]\s*$"),
            comma_stop: compile(r"[，。！？；：]"),
            descriptor: compile(r"完整|清凉|真空|混剪|瑟瑟|纯舞|穿衣|裸足|无口罩|束发|散发|正反面|双屏|番外|丝袜|圣诞|水果|无尾巴|大姐姐|死库水|含H|有H|特版|普通|无H|内衣|比基尼|果体|福利|版$|视角|警告|重置|高清|修复|自制|黑丝|透明|面纱|逆兔女|露娜|长发|短发|孕肚|白丝|猫耳|女仆|婚纱|常服|泳装|旗袍|JK|体操|肚兜|魅魔|修女|兔女|无衣|披发|全裸|晒痕|液体|正片"),
            ascii_only: compile(r"^[A-Za-z0-9 ._+\-]+$"),
            bracket_code: compile(r"ai配音|剧情|无修|重置|修复|滤镜|中字"),
            composite_tail: compile(r"^(.+?)\s+((?:[0-9]{3,4}[PpKk]|[248][Kk]|4[Kk]\s*60帧?|4K60FPS))$"),
            symbol_word: compile(r"[A-Za-z0-9\p{Han}]"),
            split_amp: compile(r"[&＆]"),
            pure_code: compile(r"^[0-9\-_]+$"),
            num_only_piece: compile(r"^[0-9]{1,2}\s*[\.、]?$"),
            latin_style: compile(r"(?i)(?:^(?:dark|mox|pixel|normal|nude|naked|cheongsam|lingerie|model|birthday|brithday|costume)$|(?-u:\b)(?:style|editing|version|mode|bunny|bikini|shorts|skirt|dress|costume|maid|nurse|suit|devil|lingerie|birthday|brithday)(?-u:\b)|^dance\s+from(?-u:\b)|^(?:mmd|kk)\s*[0-9]+$)"),
            all_caps_code: compile(r"^[A-Z0-9]{1,5}$"),
            latin_letter: compile(r"[A-Za-z]"),
            bracket_folder: compile(r"^(?:【[^【】]*】\s*)+$"),
        }
    }
}

// ===========================================================================
// rolenorm.go：角色归一
// ===========================================================================

struct RoleRe {
    role_colon_sp: Regex,
    role_dash_sp: Regex,
    role_spaces: Regex,
    role_paren_c: Regex,
    role_middle: Regex,
    role_level: Regex,
    role_paren_tail: Regex,
    role_under: Regex,
    role_dash_sep: Regex,
    role_desc_token: Regex,
    role_digit_only: Regex,
    role_fps: Regex,
    role_fps_combo: Regex,
    role_4k60: Regex,
    role_word: Regex,
    role_num_lv: Regex,
}

static ROLE_RE: OnceLock<RoleRe> = OnceLock::new();

fn role_re() -> &'static RoleRe {
    ROLE_RE.get_or_init(|| RoleRe {
        role_colon_sp: compile(r"\s*:\s*"),
        role_dash_sp: compile(r"\s*-\s*"),
        role_spaces: compile(r"\s+"),
        role_paren_c: compile(r"(?i)\s*[\(（]\s*c\s*[\)）]\s*$"),
        role_middle: compile(r"(?i)\s+middle\s*$"),
        role_level: compile(r"(?i)\s+lv\.?\s*[0-9]+\s*$"),
        role_paren_tail: compile(r"^(.*?)\s*[\(（]([^()（）]+)[\)）]\s*$"),
        role_under: compile(r"[_\s]+"),
        role_dash_sep: compile(r"\s*-\s*"),
        role_desc_token: compile(r"(?i)^(?:含H|有H|无H|竖屏|横屏|正常|孕肚|水果|纯舞)$"),
        role_digit_only: compile(r"^[0-9\s\-_./:]+$"),
        role_fps: compile(r"(?i)^(?:[0-9]{3,4}[pk]|[0-9]{1,2}[kK]|[0-9]{2,3}fps?)$"),
        role_fps_combo: compile(r"(?i)^(?:[0-9]{3,4}[pk]|[0-9]{1,2}[kK])\s*[/／]?\s*[0-9]{2,3}fps?$"),
        role_4k60: compile(r"(?i)^4k\s*[/／]?\s*60帧$"),
        role_word: compile(r"[A-Za-z0-9.\p{Han}]"),
        role_num_lv: compile(r"(?i)^lv\.?[0-9]+$|[0-9]+$"),
    })
}

const ROLE_NOISE_TOKENS: &[&str] = &[
    "mmd", "kk", "kk14", "4k", "8k", "2k", "1080p", "720p", "60fps", "120fps", "4k60fps", "nsfw",
    "sfw", "bd", "web", "dvd", "ova", "the", "and", "from", "only", "dance", "video", "ver", "full",
    "short",
];

#[derive(Deserialize, Default)]
struct RoleMapFile {
    #[serde(default)]
    aliases: HashMap<String, String>,
    #[serde(default)]
    games: HashMap<String, String>,
    #[serde(default)]
    groups: HashMap<String, String>,
    #[serde(default)]
    special: HashMap<String, Vec<String>>,
}

struct RoleData {
    aliases: HashMap<String, String>,
    games: HashMap<String, String>,
    groups: HashMap<String, String>,
    special: HashMap<String, (String, String)>,
    game_patterns: Vec<(Regex, &'static str)>,
}

static ROLE_DATA: OnceLock<RoleData> = OnceLock::new();

fn role_data() -> &'static RoleData {
    ROLE_DATA.get_or_init(|| {
        let mf: RoleMapFile = serde_json::from_str(ROLE_MAP_JSON).unwrap_or_default();
        let norm_map = |m: HashMap<String, String>| -> HashMap<String, String> {
            m.into_iter()
                .map(|(k, v)| (k.trim().to_lowercase(), v))
                .collect()
        };
        let mut special: HashMap<String, (String, String)> = HashMap::new();
        for (k, v) in mf.special {
            if v.len() >= 2 {
                special.insert(k.trim().to_lowercase(), (v[0].clone(), v[1].clone()));
            }
        }
        // 顺序与 Go(以及 Python 的 _GAME_PATTERNS) 保持一致：具体在前、笼统在后
        let game_patterns: Vec<(Regex, &'static str)> = vec![
            (compile(r"(?i)genshin\s*impact"), "原神"),
            (compile(r"(?i)(?-u:\b)genshin(?-u:\b)"), "原神"),
            (compile(r"(?i)honkai[\s\-_:：]*star[\s\-_:：]*rail"), "崩坏：星穹铁道"),
            (compile(r"(?i)(?-u:\b)star[\s\-_:：]*rail(?-u:\b)"), "崩坏：星穹铁道"),
            (compile(r"崩壊\s*[:：]?\s*スターレイル"), "崩坏：星穹铁道"),
            (compile(r"崩坏\s*[:：]?\s*星穹铁道|星穹铁道|星铁"), "崩坏：星穹铁道"),
            (compile(r"(?i)honkai\s*impact(?:\s*(?:3rd|3))?"), "崩坏3"),
            (compile(r"崩坏\s*3(?:rd)?"), "崩坏3"),
            (compile(r"(?i)azur\s*lane"), "碧蓝航线"),
            (compile(r"碧蓝航线"), "碧蓝航线"),
            (compile(r"(?i)wuthering\s*waves"), "鸣潮"),
            (compile(r"鸣潮"), "鸣潮"),
            (compile(r"(?i)zenless\s*zone\s*zero"), "绝区零"),
            (compile(r"绝区零"), "绝区零"),
            (compile(r"(?i)punishing\s*gray\s*raven"), "战双帕弥什"),
            (compile(r"战双帕弥什|战双"), "战双帕弥什"),
            (compile(r"(?i)blue\s*archive"), "蔚蓝档案"),
            (compile(r"蔚蓝档案|碧蓝档案"), "蔚蓝档案"),
            (compile(r"(?i)girls'?\s*frontline"), "少女前线"),
            (compile(r"少女前线"), "少女前线"),
            (compile(r"(?i)snowbreak"), "尘白禁区"),
            (compile(r"尘白禁区"), "尘白禁区"),
            (compile(r"(?i)arknights"), "明日方舟"),
            (compile(r"明日方舟"), "明日方舟"),
            (compile(r"(?i)(?-u:\b)nikke(?-u:\b)"), "胜利女神：妮姬"),
            (compile(r"胜利女神[:：]?妮姬"), "胜利女神：妮姬"),
            (compile(r"碧蓝"), "碧蓝航线"),
            (compile(r"崩坏"), "崩坏3"),
            (compile(r"原神"), "原神"),
        ];
        RoleData {
            aliases: norm_map(mf.aliases),
            games: norm_map(mf.games),
            groups: norm_map(mf.groups),
            special,
            game_patterns,
        }
    })
}

enum RoleRes {
    Role(String),
    Code(String),
}

/// normKey：归一化用于查表的 key——小写、统一全角符号、下划线视作空格、压缩空白。
fn norm_key(s: &str) -> String {
    let rre = role_re();
    let lower = s.to_lowercase();
    let mut t = String::with_capacity(lower.len());
    for c in lower.chars() {
        match c {
            '：' => t.push(':'),
            '＆' => t.push('&'),
            '\u{3000}' => t.push(' '),
            '–' | '—' => t.push('-'),
            '_' => t.push(' '),
            _ => t.push(c),
        }
    }
    let t = rre.role_spaces.replace_all(&t, " ");
    let t = t.trim().to_string();
    let t = rre.role_colon_sp.replace_all(&t, ":");
    let t = rre.role_dash_sp.replace_all(&t, "-");
    t.into_owned()
}

fn role_clean_name(s: &str) -> String {
    let t = role_re().role_spaces.replace_all(s, " ");
    trim_chars(&t, &[' ', '-', '_', '·']).to_string()
}

fn role_meaningful(tok: &str) -> bool {
    let rre = role_re();
    let t = role_clean_name(tok);
    if t.is_empty() || rre.role_digit_only.is_match(&t) {
        return false;
    }
    let low = norm_key(&t).replace(' ', "");
    if ROLE_NOISE_TOKENS.contains(&low.as_str()) {
        return false;
    }
    if rre.role_fps.is_match(&t) || rre.role_fps_combo.is_match(&t) || rre.role_4k60.is_match(&t) {
        return false;
    }
    rre.role_word.is_match(&t)
}

/// resolveRoleSimple：查表。`None` = 认不出；`Some(vec![])` = 噪声。
fn resolve_role_simple(tok: &str) -> Option<Vec<RoleRes>> {
    let k = norm_key(tok);
    if k.is_empty() {
        return Some(Vec::new());
    }
    let rd = role_data();
    if let Some((kind, val)) = rd.special.get(&k) {
        let res = if kind == "role" {
            RoleRes::Role(val.clone())
        } else {
            RoleRes::Code(val.clone())
        };
        return Some(vec![res]);
    }
    if let Some(v) = rd.games.get(&k) {
        return Some(vec![RoleRes::Code(v.clone())]);
    }
    if let Some(v) = rd.groups.get(&k) {
        return Some(vec![RoleRes::Code(v.clone())]);
    }
    if let Some(v) = rd.aliases.get(&k) {
        return Some(vec![RoleRes::Role(v.clone())]);
    }
    if role_re().role_digit_only.is_match(&k) {
        return Some(Vec::new());
    }
    None
}

fn strip_games_from(text: &str) -> (String, Vec<String>) {
    let mut out = text.to_string();
    let mut codes: Vec<String> = Vec::new();
    let rd = role_data();
    for _ in 0..3 {
        let mut changed = false;
        for (re, canon) in &rd.game_patterns {
            if let Some(m) = re.find(&out) {
                let mut n = String::with_capacity(out.len() + 1);
                n.push_str(&out[..m.start()]);
                n.push(' ');
                n.push_str(&out[m.end()..]);
                out = n.trim().to_string();
                if !contains_str(&codes, canon) {
                    codes.push((*canon).to_string());
                }
                changed = true;
                break;
            }
        }
        if !changed {
            break;
        }
    }
    (out, codes)
}

/// 等价 Go `strings.NewReplacer("：", ":", "＆", "&", "\u3000", " ", "_ ", " ")`（单遍替换）
fn replace_role_special_chars(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            '：' => out.push(':'),
            '＆' => out.push('&'),
            '\u{3000}' => out.push(' '),
            '_' if s[i + 1..].starts_with(' ') => {
                out.push(' ');
                it.next();
            }
            _ => out.push(c),
        }
    }
    out
}

struct NormCtx<'a> {
    roles: Vec<String>,
    codes: Vec<String>,
    add_code: &'a mut dyn FnMut(&str),
}

impl NormCtx<'_> {
    fn code(&mut self, c: &str) {
        if !c.is_empty() && !self.codes.iter().any(|x| x == c) {
            self.codes.push(c.to_string());
            (self.add_code)(c);
        }
    }

    fn role(&mut self, r: &str) {
        let r = role_clean_name(r);
        if !r.is_empty() && !self.roles.iter().any(|x| x == &r) {
            self.roles.push(r);
        }
    }

    fn add_res(&mut self, res: &[RoleRes]) {
        for rr in res {
            match rr {
                RoleRes::Role(v) => self.role(v),
                RoleRes::Code(v) => self.code(v),
            }
        }
    }

    fn process(&mut self, part: &str, depth: usize) {
        if depth > 4 {
            return;
        }
        let rre = role_re();
        let mut part = role_clean_name(part);
        if part.is_empty() {
            return;
        }
        part = rre.role_paren_c.replace_all(&part, "").trim().to_string();
        part = rre.role_middle.replace_all(&part, "").trim().to_string();
        part = trim_chars(&rre.role_level.replace_all(&part, ""), &[' ', '-', '_']).to_string();
        if part.is_empty() {
            return;
        }
        if let Some(res) = resolve_role_simple(&part) {
            self.add_res(&res);
            return;
        }
        if let Some(caps) = rre.role_paren_tail.captures(&part) {
            let outer = cap(&caps, 1).trim().to_string();
            let inner = cap(&caps, 2).trim().to_string();
            if !outer.is_empty() {
                self.process(&outer, depth + 1);
            }
            if let Some(res) = resolve_role_simple(&inner) {
                self.add_res(&res);
            } else if !pre().kana.is_match(&inner) {
                self.process(&inner, depth + 1);
            }
            return;
        }
        let (rest_raw, gcodes) = strip_games_from(&part);
        if !gcodes.is_empty() {
            for c in &gcodes {
                self.code(c);
            }
            let rest = role_clean_name(&rest_raw);
            if rest.is_empty() {
                return;
            }
            if let Some(res) = resolve_role_simple(&rest) {
                self.add_res(&res);
                return;
            }
            self.process(&rest, depth + 1);
            return;
        }
        if part.contains('_') {
            let segs: Vec<&str> = rre.role_under.split(&part).collect();
            let mut known_any = false;
            let mut unknowns: Vec<String> = Vec::new();
            for seg in segs {
                let seg = seg.trim();
                if seg.is_empty() {
                    continue;
                }
                if let Some(res) = resolve_role_simple(seg) {
                    self.add_res(&res);
                    known_any = true;
                } else {
                    if pre().kana.is_match(seg) || !role_meaningful(seg) {
                        continue;
                    }
                    unknowns.push(seg.to_string());
                }
            }
            if known_any {
                for seg in &unknowns {
                    let c = role_clean_name(seg);
                    self.role(&c);
                }
            } else if !unknowns.is_empty() {
                let c = role_clean_name(&unknowns.join(" "));
                self.role(&c);
            }
            return;
        }
        if rre.role_dash_sep.is_match(&part) {
            let sides: Vec<&str> = rre.role_dash_sep.split(&part).collect();
            let mut parsed: Vec<RoleRes> = Vec::new();
            let mut ok = sides.len() >= 2;
            for side in sides {
                let side = side.trim();
                if side.is_empty() {
                    continue;
                }
                if let Some(res) = resolve_role_simple(side) {
                    parsed.extend(res);
                } else if pre().cjk.is_match(side)
                    && !pre().kana.is_match(side)
                    && side.chars().count() <= 12
                {
                    parsed.push(RoleRes::Role(role_clean_name(side)));
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && !parsed.is_empty() {
                self.add_res(&parsed);
                return;
            }
        }
        // 中文 + 英文混排（如「布洛妮娅 Bronya」）：逐词解析后去重
        if pre().cjk.is_match(&part)
            && pre().latin_letter.is_match(&part)
            && part.contains(' ')
            && depth < 3
        {
            let mut word_parsed: Vec<RoleRes> = Vec::new();
            let mut ok = true;
            for tok in part.split_whitespace() {
                if rre.role_desc_token.is_match(tok) {
                    continue;
                }
                if let Some(res) = resolve_role_simple(tok) {
                    word_parsed.extend(res);
                } else if pre().cjk.is_match(tok)
                    && !pre().kana.is_match(tok)
                    && tok.chars().count() <= 12
                {
                    word_parsed.push(RoleRes::Role(role_clean_name(tok)));
                } else if rre.role_num_lv.is_match(tok) {
                    continue;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && !word_parsed.is_empty() {
                self.add_res(&word_parsed);
                return;
            }
        }
        if pre().kana.is_match(&part) || rre.role_desc_token.is_match(&part) {
            return;
        }
        if !role_meaningful(&part) {
            return;
        }
        let c = role_clean_name(&part);
        self.role(&c);
    }
}

/// normalizeRoleText：把候选角色文本归一成最终角色名（可含 & 连接多个角色）。
/// 游戏名/组合词通过 add_code 进入 variant_codes；认不出的英文名原样保留。
fn normalize_role_text(raw: &str, add_code: &mut dyn FnMut(&str)) -> String {
    let rre = role_re();
    let s = replace_role_special_chars(raw);
    let s = rre.role_spaces.replace_all(&s, " ");
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    if let Some((kind, val)) = role_data().special.get(&norm_key(s)) {
        let mut ctx = NormCtx {
            roles: Vec::new(),
            codes: Vec::new(),
            add_code,
        };
        if kind == "role" {
            ctx.role(val);
        } else {
            ctx.code(val);
        }
        return ctx.roles.join("&");
    }
    let mut ctx = NormCtx {
        roles: Vec::new(),
        codes: Vec::new(),
        add_code,
    };
    for piece in pre().split_amp.split(s) {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        if piece.contains("__") {
            for seg in piece.split("__") {
                ctx.process(seg, 0);
            }
        } else {
            ctx.process(piece, 0);
        }
    }
    ctx.roles.join("&")
}

/// canonicalRolePiece：对已生成的角色片段做最后归一；别名转中文；游戏/组合/纯数字丢弃。
fn canonical_role_piece(piece: &str) -> String {
    let p = role_clean_name(piece);
    if p.is_empty() {
        return String::new();
    }
    let k = norm_key(&p);
    let rd = role_data();
    if let Some(v) = rd.aliases.get(&k) {
        return v.clone();
    }
    if rd.games.contains_key(&k) {
        return String::new();
    }
    if rd.groups.contains_key(&k) {
        return String::new();
    }
    if role_re().role_digit_only.is_match(&k) {
        return String::new();
    }
    p
}

// ===========================================================================
// ParsedName 辅助操作
// ===========================================================================

fn add_code(out: &mut ParsedName, c: &str) {
    let c = join_fields(c);
    if !c.is_empty() {
        append_unique(&mut out.variant_codes, &c);
    }
}

fn add_bracket_role(out: &mut ParsedName, r: &str) {
    let r = join_fields(r);
    if !r.is_empty() {
        append_unique(&mut out.bracket_roles, &r);
    }
}

fn add_mark(out: &mut ParsedName, m: &str) {
    let m = m.trim();
    if m.is_empty() {
        return;
    }
    if !contains_str(&out.marks, m) && !contains_str(&out.ignored, m) {
        out.marks.push(m.to_string());
    }
}

fn add_flag(out: &mut ParsedName, f: &str) {
    let f = f.trim();
    if !f.is_empty() {
        append_unique(&mut out.flags, f);
    }
}

fn months_map(low: &str) -> Option<&'static str> {
    match low {
        "jan" => Some("Jan"),
        "feb" => Some("Feb"),
        "mar" => Some("Mar"),
        "apr" => Some("Apr"),
        "may" => Some("May"),
        "jun" => Some("Jun"),
        "jul" => Some("Jul"),
        "aug" => Some("Aug"),
        "sep" | "sept" => Some("Sep"),
        "oct" => Some("Oct"),
        "nov" => Some("Nov"),
        "dec" => Some("Dec"),
        _ => None,
    }
}

fn k_quality_name(k: &str) -> &'static str {
    match k {
        "2" => "1440P",
        "4" => "2160P",
        "8" => "4320P",
        _ => "",
    }
}

fn strip_tech(stem: &str) -> String {
    let re = pre();
    let mut s = stem.to_string();
    for _ in 0..3 {
        let start = match re.tech_suffix.find(&s) {
            Some(m) => m.start(),
            None => break,
        };
        let s2 = s[..start]
            .trim_end_matches(|c| c == ' ' || c == '\t')
            .to_string();
        if s2 == s {
            break;
        }
        s = s2;
    }
    s
}

// ===========================================================================
// 单词语义分类
// ===========================================================================

/// classifyRoleToken：把可能是角色名（含 & 组合）的词转成角色；描述词归入版本/风格代码。
fn classify_role_token(tok: &str, out: &mut ParsedName, quiet: bool) -> String {
    let re = pre();
    let mut roles: Vec<String> = Vec::new();
    for part in re.split_amp.split(tok) {
        let mut p = part.trim().to_string();
        if p.is_empty() {
            continue;
        }
        if re.descriptor.is_match(&p) {
            if p.chars().count() <= 24 {
                add_code(out, &p);
            } else if !quiet {
                add_mark(out, &p);
            }
            continue;
        }
        if !re.cjk.is_match(&p) {
            if re.ascii_only.is_match(&p) && p.chars().count() <= 24 {
                add_code(out, &p);
            } else if !quiet {
                add_mark(out, &p);
            }
            continue;
        }
        if re.han_punct.is_match(&p) {
            if re.bracket_code.is_match(&p) {
                add_code(out, &p);
            } else if !quiet {
                add_mark(out, &p);
            }
            continue;
        }
        if let Some(m) = re.role_suffix.captures(&p) {
            let g1 = cap(&m, 1).to_string();
            let suffix = p.strip_prefix(g1.as_str()).unwrap_or("").to_string();
            add_code(out, &suffix);
            p = g1;
        }
        if re.role_stop.is_match(&p)
            || p.chars().count() > 12
            || p.contains('.')
            || !re.role_name.is_match(&p)
        {
            if !quiet {
                add_mark(out, &p);
            }
            continue;
        }
        if !roles.iter().any(|x| x == &p) {
            roles.push(p);
        }
    }
    roles.join("&")
}

fn classify_latin_bracket(w: &str, out: &mut ParsedName) {
    let re = pre();
    let t = join_fields(w);
    if t.is_empty() {
        return;
    }
    if re.all_caps_code.is_match(&t) {
        if !role_data().aliases.contains_key(&norm_key(&t)) {
            add_code(out, &t);
            return;
        }
    }
    if re.latin_style.is_match(&t) {
        add_code(out, &t);
        return;
    }
    let mut codes: Vec<String> = Vec::new();
    let r = normalize_role_text(&t, &mut |c: &str| codes.push(c.to_string()));
    for c in &codes {
        add_code(out, c);
    }
    if !r.is_empty() {
        for part in r.split('&') {
            if !part.is_empty() {
                add_bracket_role(out, part);
            }
        }
        return;
    }
    if codes.is_empty() && t.to_lowercase() != "mmd" {
        add_code(out, &t);
    }
}

fn classify_word(w: &str, out: &mut ParsedName) {
    let re = pre();
    let w = w.trim();
    if w.is_empty() {
        return;
    }
    if re.quality_token.is_match(w) {
        if out.quality_name.is_empty() {
            if re.k60.is_match(w) {
                out.quality_name = "2160P".to_string();
            } else if let Some(mk) = re.k_quality.captures(w) {
                out.quality_name = k_quality_name(cap(&mk, 1)).to_string();
            } else {
                let cnt = w.chars().count();
                if cnt > 1 {
                    let up: String = w.chars().take(cnt - 1).collect::<String>().to_uppercase();
                    out.quality_name = format!("{}P", up);
                }
            }
        }
        return;
    }
    if re.variant.is_match(w) {
        if out.variant.is_empty() {
            out.variant = w.to_string();
        }
        return;
    }
    if re.orient_note.is_match(w) {
        append_unique(&mut out.ignored, w);
        return;
    }
    if !re.symbol_word.is_match(w) {
        add_flag(out, w);
        return;
    }
    let low = w.to_lowercase();
    if let Some(mon) = months_map(&low) {
        if out.batch.is_empty() {
            out.batch = mon.to_string();
        }
        return;
    }
    if re.kana.is_match(w) {
        add_mark(out, w);
        return;
    }
    if re.descriptor.is_match(w) {
        if w.chars().count() <= 24 {
            add_code(out, w);
        } else {
            add_mark(out, w);
        }
        return;
    }
    if re.cjk.is_match(w) {
        if let Some(g) = role_data().games.get(&norm_key(w)) {
            add_code(out, g);
            return;
        }
        let r = classify_role_token(w, out, false);
        for part in r.split('&') {
            if !part.is_empty() {
                add_bracket_role(out, part);
            }
        }
        return;
    }
    if low.contains("http") {
        add_mark(out, w);
        return;
    }
    classify_latin_bracket(w, out);
}

fn classify_head_phrase(head: &str, out: &mut ParsedName) {
    let re = pre();
    let parts: Vec<&str> = head.split_whitespace().collect();
    let mut i = 0usize;
    while i < parts.len() {
        let w = parts[i];
        if parts.len() > 1
            && re.cjk.is_match(w)
            && !re.descriptor.is_match(w)
            && !re.variant.is_match(w)
        {
            let mut j = i;
            while j + 1 < parts.len()
                && re.cjk.is_match(parts[j + 1])
                && !re.descriptor.is_match(parts[j + 1])
                && !re.variant.is_match(parts[j + 1])
            {
                j += 1;
            }
            let phrase = parts[i..=j].join(" ");
            classify_word(&phrase, out);
            i = j + 1;
            continue;
        }
        classify_word(w, out);
        i += 1;
    }
}

fn classify_bracket(tok: &str, out: &mut ParsedName) {
    let re = pre();
    let raw = tok.trim();
    if !raw.is_empty() {
        out.raw_marks.push(raw.to_string());
    }
    let replaced = raw.replace('\u{3000}', " ");
    let t = join_fields(&replaced);
    if t.is_empty() {
        return;
    }
    if let Some(caps) = re.composite_tail.captures(&t) {
        let head = cap(&caps, 1).trim().to_string();
        let tail = cap(&caps, 2).to_string();
        classify_word(&tail, out);
        classify_head_phrase(&head, out);
        return;
    }
    if re.latin_letter.is_match(&t) && (re.cjk.is_match(&t) || re.kana.is_match(&t)) {
        let words: Vec<&str> = t.split_whitespace().collect();
        let mut desc = false;
        for w in &words {
            if re.descriptor.is_match(w) || re.variant.is_match(w) || re.orient_note.is_match(w) {
                desc = true;
                break;
            }
        }
        if desc {
            for w in &words {
                classify_word(w, out);
            }
            return;
        }
        let mut codes: Vec<String> = Vec::new();
        let r = normalize_role_text(&t, &mut |c: &str| codes.push(c.to_string()));
        for c in &codes {
            add_code(out, c);
        }
        if !r.is_empty() {
            for part in r.split('&') {
                if !part.is_empty() {
                    add_bracket_role(out, part);
                }
            }
        } else if codes.is_empty() && re.kana.is_match(&t) {
            add_mark(out, &t);
        }
        return;
    }
    if t.contains(' ') && (re.cjk.is_match(&t) || re.kana.is_match(&t)) {
        for w in t.split_whitespace() {
            classify_word(w, out);
        }
        return;
    }
    classify_word(&t, out);
}

// ===========================================================================
// 角色汇总 / 兜底
// ===========================================================================

fn finalize_roles(out: &mut ParsedName) {
    let mut roles: Vec<String> = Vec::new();
    let mut src: Vec<String> = Vec::new();
    if !out.base_role.is_empty() {
        src.push(out.base_role.clone());
    }
    src.extend(out.bracket_roles.iter().cloned());
    for s0 in &src {
        for p in s0.split('&') {
            let cp = canonical_role_piece(p);
            if !cp.is_empty() && !roles.iter().any(|x| x == &cp) {
                roles.push(cp);
            }
        }
    }
    out.role = roles.join("&");
}

/// 剥离开头的中文游戏简称（战双 / 鸣潮 / 原神 ...），游戏名记入版本代码。
fn strip_leading_game_tokens<'a>(toks: &'a [&'a str], out: &mut ParsedName) -> &'a [&'a str] {
    let mut i = 0usize;
    while i < toks.len() {
        let w = toks[i];
        if pre().cjk.is_match(w) {
            if let Some(g) = role_data().games.get(&norm_key(w)) {
                add_code(out, g);
                i += 1;
                continue;
            }
        }
        break;
    }
    &toks[i..]
}

fn has_text_word(s: &str) -> bool {
    pre().has_text.is_match(s)
}

fn folder_context_ok(p: &ParsedName, dn: &str) -> bool {
    let re = pre();
    if re.serial_folder.is_match(dn.trim()) {
        return false;
    }
    if p.num.is_some() {
        return !p.role.is_empty() || (!p.artist.is_empty() && !p.song.is_empty());
    }
    if !p.artist.is_empty() && !p.song.is_empty() {
        return has_text_word(&p.artist) && has_text_word(&p.song);
    }
    false
}

fn clean_song(s: &str) -> String {
    let re = pre();
    let t = re.trail_bracket.replace(s, "");
    let t = clean_base(t.trim());
    let chs: Vec<char> = t.chars().collect();
    let t: String = if chs.len() >= 2
        && (chs[0] == '\'' || chs[0] == '"')
        && chs[chs.len() - 1] == chs[0]
    {
        chs[1..chs.len() - 1].iter().collect::<String>().trim().to_string()
    } else {
        t
    };
    if !has_text_word(&t) {
        return String::new();
    }
    t
}

fn apply_fallback(out: &mut ParsedName, parent_dirs: &[String]) {
    if parent_dirs.is_empty() {
        return;
    }
    let re = pre();
    let mut need_role = out.role.is_empty();
    let mut need_as = out.artist.is_empty() && out.song.is_empty();
    for d in parent_dirs {
        if d.is_empty() {
            continue;
        }
        let stripped = strip_tech(d);
        let dn = stripped.trim();
        if dn.is_empty() || re.ignore_folder.is_match(dn) || re.skip_folder.is_match(dn) {
            continue;
        }
        // 纯【主题/服装/活动】命名的目录只是标签，不提供角色/艺人/歌名
        if re.bracket_folder.is_match(dn) {
            continue;
        }
        let p = parse_filename(dn, &[]);
        let p_ok = !p.role.is_empty()
            || !p.artist.is_empty()
            || (!p.song.is_empty()
                && p.song.chars().count() >= 2
                && !re.variant.is_match(&p.song));
        if !p_ok {
            continue;
        }
        // 只接受“像 MV 命名”的父目录（编号开头，或 艺人 - 歌名）
        if !folder_context_ok(&p, dn) {
            continue;
        }
        let mut changed = false;
        if need_role && !p.role.is_empty() {
            out.role = p.role.clone();
            out.base_role = p.role.clone();
            need_role = false;
            changed = true;
        }
        if need_as {
            if !p.artist.is_empty() {
                out.artist = p.artist.clone();
                changed = true;
            }
            if !p.song.is_empty() && !re.variant.is_match(&p.song) {
                out.song = p.song.clone();
                changed = true;
            }
            if !p.artist.is_empty() || !p.song.is_empty() {
                need_as = false;
            }
        }
        for c in &p.variant_codes {
            append_unique(&mut out.variant_codes, c);
        }
        if !p.variant.is_empty() && out.variant.is_empty() {
            out.variant = p.variant.clone();
        }
        if changed {
            if !out.artist.is_empty() && !out.song.is_empty() {
                out.title = format!("{} - {}", out.artist, out.song);
            } else if !out.song.is_empty() {
                out.title = out.song.clone();
            } else if !out.artist.is_empty() {
                out.title = out.artist.clone();
            } else if !out.role.is_empty() {
                out.title = out.role.clone();
            }
        }
        if !need_role && !need_as {
            break;
        }
    }
    finalize_roles(out);
}

// ===========================================================================
// 主解析入口：parseFilenameV4
// ===========================================================================

pub fn parse_filename(stem: &str, parent_dirs: &[String]) -> ParsedName {
    let re = pre();
    let mut p = ParsedName {
        variant_codes: Vec::new(),
        flags: Vec::new(),
        marks: Vec::new(),
        ignored: Vec::new(),
        raw_marks: Vec::new(),
        ..Default::default()
    };
    let orig = strip_tech(stem);
    p.work_month = parse_work_month(parent_dirs, stem);

    // 1) 提取所有【…】/『…』标记，并把正文按标记切段
    let mut pieces: Vec<&str> = Vec::new();
    let mut pos = 0usize;
    for caps in re.tag_any.captures_iter(&orig) {
        let whole = match caps.get(0) {
            Some(m) => m,
            None => continue,
        };
        pieces.push(&orig[pos..whole.start()]);
        let tag = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        classify_bracket(tag, &mut p);
        pos = whole.end();
    }
    pieces.push(&orig[pos..]);

    let mut cand: Vec<String> = Vec::new();
    for piece in &pieces {
        let c = join_fields(piece);
        if !c.is_empty() && re.has_alphanum.is_match(&c) {
            cand.push(c);
        }
    }
    let mut rest = String::new();
    let mut extras: Vec<String> = Vec::new();
    if !cand.is_empty() {
        if re.num_only_piece.is_match(&cand[0]) && cand.len() > 1 {
            rest = format!("{} {}", cand[0], cand[1]).trim().to_string();
            extras = cand[2..].to_vec();
        } else {
            rest = cand[0].clone();
            extras = cand[1..].to_vec();
        }
    }
    for ex in &extras {
        let ex2 = trim_chars(ex, &[' ', '-', '_']);
        if ex2.is_empty() || ex2 == rest {
            continue;
        }
        if ex2.chars().count() <= 24 {
            add_code(&mut p, ex2);
        } else {
            add_mark(&mut p, ex2);
        }
    }

    // 2) 开头括号制作组（只用于解析判断，不丢标题）
    let base_full = rest.clone();
    let mut base0 = rest.clone();
    let mut lead_brackets = false;
    loop {
        let end = re.lead_group.find(&base0).map(|m| m.end());
        match end {
            Some(e) => {
                lead_brackets = true;
                base0 = base0[e..].trim().to_string();
            }
            None => break,
        }
    }

    // 3) 日期前缀
    let date_cap = re.date_prefix.captures(&base0).map(|m| {
        (
            cap(&m, 1).to_string(),
            cap(&m, 2).to_string(),
            cap(&m, 4).to_string(),
        )
    });
    if let Some((y, mo_s, rest_s)) = date_cap {
        let mo = atoi(&mo_s);
        p.batch = format!("{}.{}", y, left_pad2(mo));
        base0 = rest_s.trim().to_string();
    }

    // 4) 编号前缀：00-01 / 12.07 / 01. / 02 / 01（仅数字）
    let mut body = base0.clone();
    let mut num: Option<i64> = None;
    let dual = re
        .dual_num
        .captures(&body)
        .map(|m| (atoi(cap(&m, 1)), atoi(cap(&m, 2)), end_of(&m)));
    let dot_dual = re
        .dot_dual_num
        .captures(&body)
        .map(|m| (atoi(cap(&m, 1)), atoi(cap(&m, 2)), end_of(&m)));
    let single_dot = re
        .single_dot_num
        .captures(&body)
        .map(|m| (atoi(cap(&m, 1)), end_of(&m)));
    let single_sp = re
        .single_space_nm
        .captures(&body)
        .map(|m| (atoi(cap(&m, 1)), end_of(&m)));
    let bare = re
        .single_bare_num
        .captures(&body)
        .map(|m| atoi(cap(&m, 1)));
    if let Some((major, sub, end)) = dual {
        num = Some(if major > 0 { major * 100 + sub } else { sub });
        body = body[end..].trim().to_string();
    } else if let Some((major, sub, end)) = dot_dual {
        num = Some(if major > 0 { major * 100 + sub } else { sub });
        body = body[end..].trim().to_string();
    } else if let Some((n, end)) = single_dot {
        num = Some(n);
        body = body[end..].trim().to_string();
    } else if let Some((n, end)) = single_sp {
        num = Some(n);
        body = body[end..].trim().to_string();
    } else if let Some(n) = bare {
        num = Some(n);
        body = String::new();
    }
    let body = clean_base(&body);
    p.num = num;

    // 几乎无有效内容的名称
    let alpha = re.alpha_han_only.replace_all(&body, "").trim().to_string();
    if alpha.chars().count() < 2 {
        if !body.is_empty() {
            p.title = body.clone();
        } else {
            let c = clean_base(&orig);
            p.title = if !c.is_empty() { c } else { stem.to_string() };
        }
        finalize_roles(&mut p);
        if body.is_empty() {
            apply_fallback(&mut p, parent_dirs);
        }
        return p;
    }

    let bracket_prefix = re.bracket_prefix.is_match(&rest);
    let non_mv = bracket_prefix || re.kana.is_match(&base0) || re.non_mv.is_match(&base0);
    if non_mv {
        let c = clean_base(&base_full);
        p.title = if !c.is_empty() {
            c
        } else {
            let c2 = clean_base(&orig);
            if !c2.is_empty() {
                c2
            } else {
                stem.to_string()
            }
        };
        finalize_roles(&mut p);
        return p;
    }

    // 5) 去掉角色后的括号英文别名，但不破坏 (G)I-DLE
    let body_norm = re.han_alias.replace_all(&body, "$1$2").trim().to_string();
    let body_norm = re
        .han_alias_full
        .replace_all(&body_norm, "$1$2")
        .trim()
        .to_string();

    // 6) 拆分 艺人 - 歌名
    let mut left = String::new();
    let mut right = String::new();
    let mut has_dash = false;
    for dre in [
        &re.dash_split_a,
        &re.dash_split_b,
        &re.dash_split_cn,
        &re.dash_split_c,
    ] {
        if let Some(m) = dre.captures(&body_norm) {
            left = cap(&m, 1).trim().to_string();
            right = cap(&m, 2).trim().to_string();
            has_dash = true;
            break;
        }
    }

    let mut artist = String::new();
    let mut song = String::new();
    if has_dash {
        let left_joined = join_fields(&left);
        let left_clean = re.trail_bracket.replace(&left_joined, "").trim().to_string();
        let toks_all: Vec<&str> = left_clean.split_whitespace().collect();
        let toks: Vec<&str> = strip_leading_game_tokens(&toks_all, &mut p).to_vec();
        if !toks.is_empty() {
            let first = toks[0];
            let r = if re.cjk.is_match(first) {
                classify_role_token(first, &mut p, true)
            } else {
                String::new()
            };
            if !r.is_empty() && !re.pure_code.is_match(first) {
                p.base_role = r;
                artist = toks[1..].join(" ").trim().to_string();
            } else {
                artist = toks.join(" ");
            }
        }
        song = clean_song(&right);
    } else if !lead_brackets && !body.is_empty() {
        let toks_all: Vec<&str> = body.split_whitespace().collect();
        let toks: Vec<&str> = strip_leading_game_tokens(&toks_all, &mut p).to_vec();
        if !toks.is_empty() {
            let first = toks[0];
            let r = if re.cjk.is_match(first) {
                classify_role_token(first, &mut p, true)
            } else {
                String::new()
            };
            if p.bracket_roles.is_empty() {
                if !r.is_empty() && !re.comma_stop.is_match(first) {
                    if toks.len() > 1
                        && (first.chars().count() <= 4
                            || first.contains('&')
                            || first.contains('＆'))
                    {
                        p.base_role = r;
                        song = toks[1..].join(" ").trim().to_string();
                    } else if toks.len() == 1 {
                        p.base_role = r;
                        song = first.to_string();
                    }
                } else if toks.len() > 1 && r.is_empty() {
                    song = clean_song(&toks.join(" "));
                }
            } else {
                // 括号已给出角色（如【Yae Miko】絵…）：正文整体当歌名/标题，别再拆出假角色
                song = clean_song(&toks.join(" "));
            }
        }
    }
    p.artist = artist.trim().to_string();
    let song = clean_song(&song);
    p.song = song.trim().to_string();
    finalize_roles(&mut p);
    if !p.artist.is_empty() && !p.song.is_empty() {
        p.title = format!("{} - {}", p.artist, p.song);
    } else if !p.song.is_empty() {
        p.title = p.song.clone();
    } else if !p.artist.is_empty() {
        p.title = p.artist.clone();
    } else {
        let c = clean_base(&body);
        if !c.is_empty() {
            p.title = c;
        } else {
            let c2 = clean_base(&orig);
            p.title = if !c2.is_empty() { c2 } else { stem.to_string() };
        }
    }
    apply_fallback(&mut p, parent_dirs);
    p
}

// ===========================================================================
// finalizeParsed / qualityFromDims
// ===========================================================================

pub fn quality_from_dims(w: i64, h: i64) -> String {
    if w <= 0 || h <= 0 {
        return String::new();
    }
    if h >= 2000 {
        "2160P"
    } else if h >= 1300 {
        "1440P"
    } else if h >= 900 {
        "1080P"
    } else if h >= 650 {
        "720P"
    } else if h >= 400 {
        "480P"
    } else {
        "其它"
    }
    .to_string()
}

/// 结合实测宽高产出最终字段。
pub fn finalize_parsed(p: &ParsedName, w: i64, h: i64) -> FinalFields {
    let derived = quality_from_dims(w, h);
    let mut quality = p.quality_name.clone();
    if !derived.is_empty() && derived != "其它" {
        quality = derived;
    } else if quality.is_empty() {
        quality = if !derived.is_empty() { derived } else { "其它".to_string() };
    }
    let mut variant = p.variant.clone();
    if variant.is_empty() {
        variant = "原版".to_string();
    }
    FinalFields {
        num: p.num,
        role: p.role.clone(),
        artist: p.artist.clone(),
        song: p.song.clone(),
        title: p.title.clone(),
        quality,
        variant,
        batch: p.batch.clone(),
        work_month: p.work_month.clone(),
        variant_codes: p.variant_codes.clone(),
        flags: p.flags.clone(),
        marks: p.marks.clone(),
        ignored_marks: p.ignored.clone(),
        parser_ver: PARSER_VERSION,
    }
}

// ===========================================================================
// parentDirsOf（Windows 路径语义）
// ===========================================================================

#[derive(Debug, Clone)]
struct WinPath {
    /// 小写化的卷名：`c:` / `\\host\share` / ``
    vol: String,
    /// 是否根路径（卷后带 `\`，或 UNC）
    abs: bool,
    /// 清理后的路径分量（已去掉空分量与 `.`，并按词法折叠 `..`）
    parts: Vec<String>,
}

/// 返回 (规范化的卷名, 剩余部分的起始字节下标)。
/// 卷名形如 `c:`（盘符）或 `\\host\share`（UNC，多写的反斜杠会被折叠成两个）。
fn win_volume(s: &str) -> (String, usize) {
    let b = s.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return (s[..2].to_string(), 2);
    }
    if b.len() >= 2 && b[0] == b'\\' && b[1] == b'\\' {
        // UNC：\\host\share
        let mut starts: [usize; 2] = [0, 0];
        let mut ends: [usize; 2] = [0, 0];
        let mut count = 0usize;
        let mut idx = 2usize;
        while idx < b.len() && count < 2 {
            while idx < b.len() && b[idx] == b'\\' {
                idx += 1;
            }
            if idx >= b.len() {
                break;
            }
            let start = idx;
            while idx < b.len() && b[idx] != b'\\' {
                idx += 1;
            }
            starts[count] = start;
            ends[count] = idx;
            count += 1;
        }
        if count == 2 {
            let vol = format!("\\\\{}\\{}", &s[starts[0]..ends[0]], &s[starts[1]..ends[1]]);
            return (vol, ends[1]);
        }
        return (s.to_string(), s.len());
    }
    (String::new(), 0)
}

fn parse_win_path(p: &str) -> WinPath {
    let s: String = p
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect();
    let (vol_raw, rest_start) = win_volume(&s);
    let vol = vol_raw.to_lowercase();
    let rest = &s[rest_start..];
    let is_unc = vol_raw.starts_with("\\\\");
    let abs = is_unc || rest.starts_with('\\');
    let mut parts: Vec<String> = Vec::new();
    for comp in rest.split('\\') {
        match comp {
            "" | "." => {}
            ".." => match parts.last() {
                Some(last) if last != ".." => {
                    parts.pop();
                }
                Some(_) => parts.push("..".to_string()),
                None => {
                    if !abs {
                        parts.push("..".to_string());
                    }
                }
            },
            _ => parts.push(comp.to_string()),
        }
    }
    WinPath { vol, abs, parts }
}

/// 返回从最近到最远的父目录名（相对某个根目录）；不在根目录下则返回空。
///
/// 对应 Go `parentDirsOf`（filepath.Rel(rootPath, filepath.Dir(filePath)) 后倒序）。
/// 目录部分与 filepath.Dir 一致：路径以分隔符结尾时取 Clean(path)，否则取最后一个分量之前的部分再 Clean。
pub fn parent_dirs_of(file_path: &str, root_path: &str) -> Vec<String> {
    if root_path.trim().is_empty() {
        return Vec::new();
    }
    let root = parse_win_path(root_path);
    let s: String = file_path
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect();
    let (vol_raw, rest_start) = win_volume(&s);
    let vol_len = rest_start;
    let dir = if s.ends_with('\\') {
        // filepath.Dir：尾部是分隔符时取整条路径清洗
        parse_win_path(&s)
    } else {
        let bytes = s.as_bytes();
        let mut i = bytes.len() as isize - 1;
        while i >= vol_len as isize && bytes[i as usize] != b'\\' {
            i -= 1;
        }
        if i >= vol_len as isize {
            parse_win_path(&s[..=i as usize])
        } else {
            // 没有分隔符：Dir = "."（或 "c:."），没有任何目录分量
            WinPath {
                vol: vol_raw.to_lowercase(),
                abs: false,
                parts: Vec::new(),
            }
        }
    };

    if root.vol != dir.vol || root.abs != dir.abs {
        return Vec::new();
    }
    if root.parts.len() > dir.parts.len() {
        return Vec::new();
    }
    for i in 0..root.parts.len() {
        if root.parts[i].to_lowercase() != dir.parts[i].to_lowercase() {
            return Vec::new();
        }
    }
    let rel = &dir.parts[root.parts.len()..];
    if rel.is_empty() {
        return Vec::new();
    }
    // 复刻 Go `strings.HasPrefix(rel, "..")` 的判断（例如名为 `..foo` 的目录会被跳过）
    if rel[0].starts_with("..") {
        return Vec::new();
    }
    rel.iter().rev().cloned().collect()
}

// ===========================================================================
// workmonth.go：作品月份
// ===========================================================================

struct WmRe {
    yyyymm: Regex,
    year_dash: Regex,
    #[allow(dead_code)]
    year_cn: Regex, // Go 版定义了但 parseWorkMonth 未使用，这里保留仅为对照
    yymm: Regex,
    yymm_tag: Regex,
    file_tag: Regex,
}

static WM_RE: OnceLock<WmRe> = OnceLock::new();

fn wm_re() -> &'static WmRe {
    WM_RE.get_or_init(|| WmRe {
        yyyymm: compile(r"^((?:19|20)[0-9]{2})(0[1-9]|1[0-2])-?$"),
        year_dash: compile(r"^((?:19|20)[0-9]{2})[-_.](0?[1-9]|1[0-2])月?$"),
        year_cn: compile(r"^((?:19|20)[0-9]{2})年?(0?[1-9]|1[0-2])月$"),
        yymm: compile(r"^(2[0-9])(0[1-9]|1[0-2])$"),
        yymm_tag: compile(
            r"(?i)^(2[0-9])(0[1-9]|1[0-2])[-_](?:1080p?|720p?|4k|2k|h\.?265|hevc|avc)$",
        ),
        file_tag: compile(r"【(2[0-9])\.(0?[1-9]|1[0-2])】"),
    })
}

fn wm_valid_year(y: i64) -> bool {
    (2000..=2035).contains(&y)
}

fn wm_pair(year: i64, month: &str) -> String {
    if !wm_valid_year(year) {
        return String::new();
    }
    match month.trim().parse::<i64>() {
        Ok(n) if (1..=12).contains(&n) => format!("{:04}-{:02}", year, n),
        _ => String::new(),
    }
}

/// 依次从父目录（最近到最远）和文件名提取作品月份；失败返回空串。
pub fn parse_work_month(parent_dirs: &[String], stem: &str) -> String {
    let re = wm_re();
    for d in parent_dirs {
        let d = d.trim();
        if d.is_empty() || d.contains("整合") || d.contains("合集") || d.contains("汇总") {
            continue;
        }
        let m_yyyymm = re
            .yyyymm
            .captures(d)
            .map(|m| (atoi(cap(&m, 1)), cap(&m, 2).to_string()));
        if let Some((y, mo)) = m_yyyymm {
            let v = wm_pair(y, &mo);
            if !v.is_empty() {
                return v;
            }
        }
        let m_dash = re
            .year_dash
            .captures(d)
            .map(|m| (atoi(cap(&m, 1)), cap(&m, 2).to_string()));
        if let Some((y, mo)) = m_dash {
            let v = wm_pair(y, &mo);
            if !v.is_empty() {
                return v;
            }
        }
        let m_yymm = re
            .yymm
            .captures(d)
            .map(|m| (atoi(cap(&m, 1)), cap(&m, 2).to_string()));
        if let Some((yy, mo)) = m_yymm {
            let v = wm_pair(2000 + yy, &mo);
            if !v.is_empty() {
                return v;
            }
        }
        let m_tag = re
            .yymm_tag
            .captures(d)
            .map(|m| (atoi(cap(&m, 1)), cap(&m, 2).to_string()));
        if let Some((yy, mo)) = m_tag {
            let v = wm_pair(2000 + yy, &mo);
            if !v.is_empty() {
                return v;
            }
        }
    }
    let m_file = re
        .file_tag
        .captures(stem)
        .map(|m| (atoi(cap(&m, 1)), cap(&m, 2).to_string()));
    if let Some((yy, mo)) = m_file {
        let v = wm_pair(2000 + yy, &mo);
        if !v.is_empty() {
            return v;
        }
    }
    String::new()
}

// ===========================================================================
// author.go：作者提取
// ===========================================================================

struct AuthorRe {
    pack: Regex,
    tech: Regex,
    lead_h: Regex,
    paren: Regex,
    spaces: Regex,
    drive_only: Regex,
    capacity: Regex,
    date_tail: Regex,
    brackets: Regex,
}

static AUTHOR_RE: OnceLock<AuthorRe> = OnceLock::new();

fn author_re() -> &'static AuthorRe {
    AUTHOR_RE.get_or_init(|| AuthorRe {
        pack: compile(r"^#?[0-9]{4,}.*(?:整合|合集|打包|汇总)"),
        tech: compile(r"(?i)^(?:#?[0-9]{4,}.*|.*[_\-]h\.?26[45].*|[0-9]+_h[0-9]+|[0-9]{1,4}p)$"),
        lead_h: compile(r"^#\s*"),
        paren: compile(r"\s*[\(（][^()（）]*[\)）]\s*$"),
        spaces: compile(r"\s+"),
        drive_only: compile(r"^[A-Za-z]:$"),
        capacity: compile(r"\s*【[^】]*?[0-9]+(?:\.[0-9]+)?\s*[VGM]P?\s*】"),
        date_tail: compile(r"\s+[0-9]{4}[-./][0-9]{1,2}\s*$"),
        brackets: compile(r"[【】\[\]《》]"),
    })
}

const AUTHOR_GENERIC: &[&str] = &[
    "新建文件夹",
    "mmd",
    "视频",
    "videos",
    "video",
    "成品",
    "导出",
    "2560x1440",
    "1920x1080",
    "3840x2160",
    "1080p",
    "1440p",
    "2160p",
    "4k",
    "8k",
    "2k",
    "h265",
    "h264",
    "hevc",
    "kk",
    "nsfw",
    "sfw",
    "old",
    "新",
    "新建文件夹_h256",
    "新建文件夾",
    "real",
    "10g",
    "日本番号",
    "画质不好",
    "图包",
    "欧美无码",
    "vam",
    "零散--",
    "零散",
    "fc",
    "主播",
];

const AUTHOR_CATEGORY: &[&str] = &[
    "优", "剧情", "神作", "unknow", "unknown", "其他", "其它", "杂", "新", "暂存", "未分类", "待整理",
    "已整理",
];

const AUTHOR_BOUNDARY: &[&str] = &["dm", "分集", "4k分集", "合集", "合集汇总"];

const AUTHOR_ROOT_SKIP: &[&str] = &["", "\\", "/", "新建文件夹", "4k mmd"];

const AUTHOR_ALIASES: &[(&str, &str)] = &[
    ("baimi丶白米", "白米"),
    ("baimi", "白米"),
    ("白米", "白米"),
    ("心宿三", "心宿三kuon"),
];

/// 目录名里带广告/合集标记时统一归并到规范名（如「好想鼠 推特合集 32P+75V-1.83G」→ 好想鼠）
const AUTHOR_MERGE_BY_CONTAINS: &[(&str, &str)] = &[("好想鼠", "好想鼠")];

fn author_generic(low: &str) -> bool {
    AUTHOR_GENERIC.contains(&low)
}

fn author_category(low: &str) -> bool {
    AUTHOR_CATEGORY.contains(&low)
}

fn author_boundary(low: &str) -> bool {
    AUTHOR_BOUNDARY.contains(&low)
}

fn author_root_skip(low: &str) -> bool {
    AUTHOR_ROOT_SKIP.contains(&low)
}

fn author_alias(low: &str) -> Option<&'static str> {
    AUTHOR_ALIASES
        .iter()
        .find(|(k, _)| *k == low)
        .map(|(_, v)| *v)
}

pub fn clean_author_text(s: &str) -> String {
    let re = author_re();
    let s = s.trim();
    let s = re.lead_h.replace_all(s, "");
    let s = re.spaces.replace_all(&s, " ");
    s.trim().to_string()
}

fn author_name_from(raw: &str) -> String {
    let re = author_re();
    let name = clean_author_text(raw);
    let name = re.paren.replace_all(&name, "").trim().to_string();
    let name = re.capacity.replace_all(&name, "").into_owned();
    let name = re.date_tail.replace_all(&name, "").into_owned();
    let name = re.brackets.replace_all(&name, "").into_owned();
    let name = clean_author_text(&name);
    if name.is_empty() {
        return String::new();
    }
    let low = name.to_lowercase();
    if author_category(&low) || author_generic(&low) {
        return String::new();
    }
    if let Some(v) = author_alias(&low) {
        return v.to_string();
    }
    for (k, v) in AUTHOR_MERGE_BY_CONTAINS {
        if low.contains(k) {
            return (*v).to_string();
        }
    }
    name
}

/// filepath.Base（Windows 语义）：取最后一个路径分量（调用前已去掉尾部 `\` `/`）
fn win_base(p: &str) -> &str {
    let trimmed = p.trim_end_matches(|c| c == '\\' || c == '/');
    match trimmed.rsplit(|c| c == '\\' || c == '/').next() {
        Some(x) => x,
        None => trimmed,
    }
}

/// 从父目录（由近到远，与 parentDirsOf 一致）提取作者名；识别不到则用根目录名兜底（如 白米）。
pub fn extract_author(parent_dirs: &[String], root_path: &str) -> String {
    let re = author_re();
    for i in (0..parent_dirs.len()).rev() {
        let raw = parent_dirs[i].trim();
        if raw.is_empty() {
            continue;
        }
        let low = raw.to_lowercase();
        if author_generic(&low) {
            continue;
        }
        if author_boundary(&low) {
            break;
        }
        if re.pack.is_match(raw) {
            continue;
        }
        if re.tech.is_match(raw) {
            break;
        }
        if author_category(&clean_author_text(raw).to_lowercase()) {
            continue;
        }
        if raw.starts_with('#') && raw[1..].contains('#') {
            let mut names: Vec<String> = Vec::new();
            for x in raw.split('#') {
                if x.trim().is_empty() {
                    continue;
                }
                let n = author_name_from(x);
                if !n.is_empty() {
                    names.push(n);
                }
            }
            if !names.is_empty() {
                let joined = names.join(" / ");
                if let Some(v) = author_alias(&joined.to_lowercase()) {
                    return v.to_string();
                }
                return joined;
            }
            continue;
        }
        let name = author_name_from(raw);
        if !name.is_empty() {
            return name;
        }
    }
    if !root_path.is_empty() {
        let rp = root_path.trim_end_matches(|c| c == '\\' || c == '/');
        if rp.is_empty() || re.drive_only.is_match(rp) {
            return String::new();
        }
        let rn = win_base(rp);
        let low = rn.to_lowercase();
        if !rn.is_empty() && !author_root_skip(&low) && !author_generic(&low) {
            if let Some(v) = author_alias(&low) {
                return v.to_string();
            }
            return rn.to_string();
        }
    }
    String::new()
}

// ===========================================================================
// titlezh.go：标题中文译名
// ===========================================================================

struct TitleRe {
    word_token: Regex,
    suffix: Regex,
    brack: Regex,
    tail_no: Regex,
    no: Regex,
    date: Regex,
}

static TITLE_RE: OnceLock<TitleRe> = OnceLock::new();

fn title_re() -> &'static TitleRe {
    TITLE_RE.get_or_init(|| TitleRe {
        word_token: compile(r"[A-Za-z][A-Za-z0-9.]*"),
        suffix: compile(r"(?i)[\s_\-]*(?:nsfw|youtube|ytb|fix|half|cut\s*[0-9]+|prob[-_]?[0-9]+|part\s*[0-9]+|p[0-9]+|vertical|cam(?:era)?\s*[0-9]*|s)\s*$"),
        brack: compile(r"\s*[\(（]\s*[0-9]+\s*[\)）]\s*$"),
        tail_no: compile(r"\s*[_\-]\s*[0-9]+\s*$"),
        no: compile(r"(?i)^no\.?\s*[0-9]+\s+"),
        date: compile(r"^[0-9]{2,4}\s*[-. ]\s*(?:[0-9]{1,2}\s*[-. ]\s*)?"),
    })
}

struct TitleZhData {
    map: HashMap<String, String>,
    norm: HashMap<String, String>,
}

static TITLE_ZH: OnceLock<TitleZhData> = OnceLock::new();

fn title_zh_data() -> &'static TitleZhData {
    TITLE_ZH.get_or_init(|| {
        let map: HashMap<String, String> =
            serde_json::from_str(TITLE_ZH_JSON).unwrap_or_default();
        let mut norm: HashMap<String, String> = HashMap::new();
        for (k, v) in &map {
            let nk = norm_title_key(k);
            if !nk.is_empty() {
                norm.insert(nk, v.clone());
            }
        }
        TitleZhData { map, norm }
    })
}

struct TitleWords {
    pats: Vec<(Regex, String)>,
    single: HashMap<String, String>,
}

static TITLE_WORDS: OnceLock<TitleWords> = OnceLock::new();

fn title_words() -> &'static TitleWords {
    TITLE_WORDS.get_or_init(|| {
        let words: HashMap<String, String> =
            serde_json::from_str(TITLE_ZH_WORDS_JSON).unwrap_or_default();
        let mut single: HashMap<String, String> = HashMap::new();
        let mut keys: Vec<String> = Vec::new();
        for (k, v) in &words {
            if k.contains(' ') {
                keys.push(k.clone());
            } else {
                single.insert(k.to_lowercase(), v.clone());
            }
        }
        // 长词优先；等长按字节序（与 Go 的 len/字典序比较一致）
        keys.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        let mut pats: Vec<(Regex, String)> = Vec::new();
        for k in keys {
            let pat = format!("(?i){}", regex::escape(&k));
            if let Ok(re) = Regex::new(&pat) {
                if let Some(zh) = words.get(&k) {
                    pats.push((re, zh.clone()));
                }
            }
        }
        TitleWords { pats, single }
    })
}

fn norm_title_key(s: &str) -> String {
    let lower = s.trim().to_lowercase();
    let mut t = String::with_capacity(lower.len());
    for c in lower.chars() {
        match c {
            '’' | '‘' => t.push('\''),
            '\u{3000}' => t.push(' '),
            '-' => t.push(' '),
            _ => t.push(c),
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lookup_title_zh(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let d = title_zh_data();
    if let Some(v) = d.map.get(s) {
        return v.clone();
    }
    if let Some(v) = d.norm.get(&norm_title_key(s)) {
        return v.clone();
    }
    String::new()
}

/// 对未收录标题做词级替换：整词命中词表才替换（如 Tifa -> 蒂法、Doggy -> 后入）。
fn phrase_title_zh(s: &str) -> String {
    let tw = title_words();
    let mut changed = false;
    let mut cur = s.to_string();
    for (re, zh) in &tw.pats {
        if re.is_match(&cur) {
            cur = re.replace_all(&cur, zh.as_str()).into_owned();
            changed = true;
        }
    }
    let mut out = String::with_capacity(cur.len());
    let mut last = 0usize;
    for m in title_re().word_token.find_iter(&cur) {
        out.push_str(&cur[last..m.start()]);
        let tok = m.as_str();
        let key = tok.trim_end_matches('.').to_lowercase();
        if let Some(zh) = tw.single.get(&key) {
            changed = true;
            out.push_str(zh);
        } else {
            out.push_str(tok);
        }
        last = m.end();
    }
    out.push_str(&cur[last..]);
    if changed {
        out.trim().to_string()
    } else {
        String::new()
    }
}

/// 返回标题对应的中文译名；没有收录时返回空串。
/// 除了精确/忽略大小写匹配外，还会剥离 NSFW / Youtube / fix / 序号 等后缀再查。
pub fn title_zh_for(title: &str) -> String {
    if title.is_empty() {
        return String::new();
    }
    let v0 = lookup_title_zh(title);
    if !v0.is_empty() {
        return v0;
    }
    let tre = title_re();
    let mut cur = title.to_string();
    for _ in 0..6 {
        let next = tre.suffix.replace_all(&cur, "").into_owned();
        let next = tre.brack.replace_all(&next, "").into_owned();
        let next = tre.tail_no.replace_all(&next, "").into_owned();
        let next = tre.no.replace_all(&next, "").into_owned();
        let next = tre.date.replace_all(&next, "").into_owned();
        // Go: strings.TrimSpace(strings.Trim(next, "_- "))
        let next = next
            .trim_matches(|c| c == '-' || c == '_' || c == ' ')
            .trim()
            .to_string();
        if next.is_empty() || next == cur {
            break;
        }
        let v = lookup_title_zh(&next);
        if !v.is_empty() {
            return v;
        }
        cur = next;
    }
    phrase_title_zh(title)
}

pub fn title_sort_key(v: &Video) -> String {
    let z = title_zh_for(&v.title);
    if !z.is_empty() {
        return z;
    }
    v.title.clone()
}

// ===========================================================================
// 分档 / 分面排序
// ===========================================================================

pub fn fps_bucket(fps: f64) -> String {
    if fps >= 50.0 {
        "60"
    } else if fps >= 24.0 {
        "30"
    } else {
        "other"
    }
    .to_string()
}

pub fn duration_bucket(dur: f64) -> String {
    if dur < 60.0 {
        "<1"
    } else if dur < 180.0 {
        "1-3"
    } else if dur < 300.0 {
        "3-5"
    } else {
        ">5"
    }
    .to_string()
}

/// 按文件体积（字节）分档；阈值 100MB / 500MB / 1GB / 2GB（1024 进制）。
pub fn size_bucket(size: i64) -> String {
    const MB: i64 = 1024 * 1024;
    const GB: i64 = 1024 * MB;
    if size < 100 * MB {
        "<100"
    } else if size < 500 * MB {
        "100-500"
    } else if size < GB {
        "500-1G"
    } else if size < 2 * GB {
        "1-2G"
    } else {
        ">2G"
    }
    .to_string()
}

/// 固定顺序优先，其次数量降序，最后名称升序（与 Go sortFacetItems 一致）。
pub fn sort_facet_items(
    counter: &std::collections::HashMap<String, i64>,
    preferred: &[String],
) -> Vec<FacetItem> {
    let mut items: Vec<FacetItem> = counter
        .iter()
        .filter(|(_, c)| **c > 0)
        .map(|(k, c)| FacetItem {
            name: k.clone(),
            count: *c,
        })
        .collect();
    let mut order: HashMap<&str, usize> = HashMap::new();
    for (i, n) in preferred.iter().enumerate() {
        order.insert(n.as_str(), i);
    }
    let fallback = preferred.len();
    items.sort_by(|a, b| {
        let oi = order.get(a.name.as_str()).copied().unwrap_or(fallback);
        let oj = order.get(b.name.as_str()).copied().unwrap_or(fallback);
        oi.cmp(&oj)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.name.cmp(&b.name))
    });
    items
}

// ===========================================================================
// 测试
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn dirs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn strs(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // 期望值全部来自 Go 版未改动的 parseFilenameV4/finalizeParsed 实测输出（见 _parser_ref）。
    struct Case {
        stem: &'static str,
        dirs: &'static [&'static str],
        num: Option<i64>,
        role: &'static str,
        artist: &'static str,
        song: &'static str,
        title: &'static str,
        quality_name: &'static str,
        variant: &'static str,
        codes: &'static [&'static str],
        raw_marks: &'static [&'static str],
        marks: &'static [&'static str],
        ignored: &'static [&'static str],
        batch: &'static str,
        work_month: &'static str,
    }

    #[allow(clippy::too_many_arguments)]
    fn mk(
        stem: &'static str,
        d: &'static [&'static str],
        num: Option<i64>,
        role: &'static str,
        artist: &'static str,
        song: &'static str,
        title: &'static str,
        quality_name: &'static str,
        variant: &'static str,
        codes: &'static [&'static str],
        raw_marks: &'static [&'static str],
        marks: &'static [&'static str],
        ignored: &'static [&'static str],
        batch: &'static str,
        work_month: &'static str,
    ) -> Case {
        Case {
            stem,
            dirs: d,
            num,
            role,
            artist,
            song,
            title,
            quality_name,
            variant,
            codes,
            raw_marks,
            marks,
            ignored,
            batch,
            work_month,
        }
    }

    fn all_cases() -> Vec<Case> {
        vec![
            // 1. 编号 MV + 质量/版本标签
            mk(
                "01. 流萤【1080P】【差分】",
                &[],
                Some(1),
                "流萤",
                "",
                "流萤",
                "流萤",
                "1080P",
                "差分",
                &[],
                &["1080P", "差分"],
                &[],
                &[],
                "",
                "",
            ),
            // 2. 括号角色 + 含H
            mk(
                "【云堇 含H】01",
                &[],
                Some(1),
                "云堇",
                "",
                "",
                "【云堇 含H】01",
                "",
                "",
                &["含H"],
                &["云堇 含H"],
                &[],
                &[],
                "",
                "",
            ),
            // 3. 括号角色 + 中文歌名
            mk(
                "【云堇 含H】霓裳羽衣",
                &[],
                None,
                "云堇",
                "",
                "霓裳羽衣",
                "霓裳羽衣",
                "",
                "",
                &["含H"],
                &["云堇 含H"],
                &[],
                &[],
                "",
                "",
            ),
            // 4. 括号英文别名 -> 中文角色；假名标题判定为 non-MV
            mk(
                "【Yae Miko】絵描き歌",
                &[],
                None,
                "八重神子",
                "",
                "",
                "絵描き歌",
                "",
                "",
                &[],
                &["Yae Miko"],
                &[],
                &[],
                "",
                "",
            ),
            // 5. Artist - Song
            mk(
                "aespa - Next Level",
                &[],
                None,
                "",
                "aespa",
                "Next Level",
                "aespa - Next Level",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 6. 不破坏 (G)I-DLE
            mk(
                "(G)I-DLE - Queencard",
                &[],
                None,
                "",
                "(G)I-DLE",
                "Queencard",
                "(G)I-DLE - Queencard",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 7. 中文角色用 & 连接
            mk(
                "01. 流萤&知更鸟 - 星海",
                &[],
                Some(1),
                "流萤&知更鸟",
                "",
                "星海",
                "星海",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 8. 括号内全角 ＆ 连接 + 标签不被识别为质量
            mk(
                "【流萤＆知更鸟】星海 4K60FPS",
                &[],
                None,
                "流萤&知更鸟",
                "",
                "星海 4K60FPS",
                "星海 4K60FPS",
                "",
                "",
                &[],
                &["流萤＆知更鸟"],
                &[],
                &[],
                "",
                "",
            ),
            // 9. 父目录兜底：角色/歌名/月份/版本代码
            mk(
                "正片",
                &["2025-01", "01. 流萤 - 星海"],
                None,
                "流萤",
                "",
                "星海",
                "星海",
                "",
                "",
                &["正片"],
                &[],
                &[],
                &[],
                "",
                "2025-01",
            ),
            // 10. 纯数字文件名 + 无法识别的父目录
            mk(
                "02",
                &["2025-01", "【云堇】 - 霓裳"],
                Some(2),
                "",
                "",
                "",
                "02",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "2025-01",
            ),
            // 11. 技术后缀剥离 h265
            mk(
                "4K 流萤 01 1080p h265",
                &[],
                None,
                "",
                "",
                "4K 流萤 01 1080p",
                "4K 流萤 01 1080p",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 12. 12.07 双段编号
            mk(
                "12.07 布洛妮娅 星海 2160P",
                &[],
                Some(1207),
                "布洛妮娅",
                "",
                "星海 2160P",
                "星海 2160P",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 13. 00-01 双段编号
            mk(
                "00-01 托帕",
                &[],
                Some(1),
                "托帕",
                "",
                "托帕",
                "托帕",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 14. 日期前缀 -> batch
            mk(
                "2025-03-14 芙宁娜 - 星海",
                &[],
                None,
                "芙宁娜",
                "",
                "星海",
                "星海",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "2025.03",
                "",
            ),
            // 15. 几乎无有效内容
            mk(
                "#20260307整合",
                &[],
                None,
                "",
                "",
                "",
                "#20260307整合",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 16. 括号代码 KK 38
            mk(
                "【KK 38】镜流 跳舞",
                &[],
                None,
                "镜流",
                "",
                "跳舞",
                "跳舞",
                "",
                "",
                &["KK 38"],
                &["KK 38"],
                &[],
                &[],
                "",
                "",
            ),
            // 17. 角色 + 歌名
            mk(
                "流萤 01 星海",
                &[],
                None,
                "流萤",
                "",
                "01 星海",
                "01 星海",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 18. 单角色名 + 父目录月份
            mk(
                "流萤",
                &["2024", "作者A", "2025-03"],
                None,
                "流萤",
                "",
                "流萤",
                "流萤",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "2025-03",
            ),
            // 19. 英文艺人 - 英文歌名
            mk(
                "Furina - Dance from Genshin Impact",
                &[],
                None,
                "",
                "Furina",
                "Dance from Genshin Impact",
                "Furina - Dance from Genshin Impact",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 20. “&” 在空格后才出现：第一词按规则只取中文角色，余下归歌名
            mk(
                "01. 阿蕾奇诺 & 芙宁娜 双人舞",
                &[],
                Some(1),
                "阿蕾奇诺",
                "",
                "& 芙宁娜 双人舞",
                "& 芙宁娜 双人舞",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 21. 尾部 (1080P) 被 cleanSong 的尾括号规则去掉
            mk(
                "云堇 - 霓裳 (1080P)",
                &[],
                None,
                "云堇",
                "",
                "霓裳",
                "霓裳",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 22. 括号已给角色 -> 正文整体当标题
            mk(
                "【Nude】流萤 01",
                &[],
                None,
                "流萤",
                "",
                "",
                "流萤 01",
                "",
                "",
                &["Nude"],
                &["Nude"],
                &[],
                &[],
                "",
                "",
            ),
            // 23. 竖屏 -> ignored
            mk(
                "【流萤 竖屏】星海",
                &[],
                None,
                "流萤",
                "",
                "星海",
                "星海",
                "",
                "",
                &[],
                &["流萤 竖屏"],
                &[],
                &["竖屏"],
                "",
                "",
            ),
            // 24. 未收录的英文角色名原样保留
            mk(
                "【Tifa】Doggy style",
                &[],
                None,
                "Tifa",
                "",
                "Doggy style",
                "Doggy style",
                "",
                "",
                &[],
                &["Tifa"],
                &[],
                &[],
                "",
                "",
            ),
            // 25. 开头中文游戏简称 -> variant_codes
            mk(
                "星穹铁道 流萤 - 星海",
                &[],
                None,
                "流萤",
                "",
                "星海",
                "星海",
                "",
                "",
                &["崩坏：星穹铁道"],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 26. 全角冒号游戏名在括号里没查到表 -> marks
            mk(
                "【崩坏：星穹铁道】流萤-星海",
                &[],
                None,
                "",
                "",
                "",
                "流萤-星海",
                "",
                "",
                &[],
                &["崩坏：星穹铁道"],
                &["崩坏：星穹铁道"],
                &[],
                "",
                "",
            ),
            // 27. 4K + 纯舞
            mk(
                "01.流萤【4K】【60FPS】【纯舞】",
                &[],
                Some(1),
                "流萤",
                "",
                "流萤",
                "流萤",
                "2160P",
                "纯舞",
                &["60FPS"],
                &["4K", "60FPS", "纯舞"],
                &[],
                &[],
                "",
                "",
            ),
            // 28. 【原神】 -> 游戏代码
            mk(
                "【原神】云堇 01 霓裳",
                &[],
                None,
                "云堇",
                "",
                "01 霓裳",
                "01 霓裳",
                "",
                "",
                &["原神"],
                &["原神"],
                &[],
                &[],
                "",
                "",
            ),
            // 29. 尾部 (Official Video) 被去掉
            mk(
                "流萤 - 星海 (Official Video)",
                &[],
                None,
                "流萤",
                "",
                "星海",
                "星海",
                "",
                "",
                &[],
                &[],
                &[],
                &[],
                "",
                "",
            ),
            // 30. 假名使整个标题为 non-MV
            mk(
                "【碧蓝档案】白子&星野 夏の日",
                &[],
                None,
                "",
                "",
                "",
                "白子&星野 夏の日",
                "",
                "",
                &["蔚蓝档案"],
                &["碧蓝档案"],
                &[],
                &[],
                "",
                "",
            ),
        ]
    }

    #[test]
    fn parse_filename_matches_go_reference() {
        let cases = all_cases();
        assert_eq!(cases.len(), 30);
        for c in &cases {
            let d = dirs(c.dirs);
            let p = parse_filename(c.stem, &d);
            let ctx = format!("stem={:?} dirs={:?}", c.stem, c.dirs);
            assert_eq!(p.num, c.num, "num {ctx}");
            assert_eq!(p.role, c.role, "role {ctx}");
            assert_eq!(p.artist, c.artist, "artist {ctx}");
            assert_eq!(p.song, c.song, "song {ctx}");
            assert_eq!(p.title, c.title, "title {ctx}");
            assert_eq!(p.quality_name, c.quality_name, "quality_name {ctx}");
            assert_eq!(p.variant, c.variant, "variant {ctx}");
            assert_eq!(p.variant_codes, strs(c.codes), "variant_codes {ctx}");
            assert_eq!(p.raw_marks, strs(c.raw_marks), "raw_marks {ctx}");
            assert_eq!(p.marks, strs(c.marks), "marks {ctx}");
            assert_eq!(p.ignored, strs(c.ignored), "ignored {ctx}");
            assert_eq!(p.batch, c.batch, "batch {ctx}");
            assert_eq!(p.work_month, c.work_month, "work_month {ctx}");
        }
    }

    #[test]
    fn numbered_mv_basic() {
        let p = parse_filename("01. 流萤【1080P】【差分】", &[]);
        assert_eq!(p.num, Some(1));
        assert_eq!(p.role, "流萤");
        assert_eq!(p.variant, "差分");
        let fin = finalize_parsed(&p, 1920, 1080);
        assert_eq!(fin.quality, "1080P");
        assert_eq!(fin.variant, "差分");
        assert_eq!(fin.parser_ver, PARSER_VERSION);
    }

    #[test]
    fn finalize_quality_override_by_dims() {
        // 实测 1920x1080 覆盖解析出的 4K
        let p = parse_filename("【4K】流萤 01", &[]);
        assert_eq!(p.quality_name, "2160P");
        assert_eq!(finalize_parsed(&p, 1920, 1080).quality, "1080P");
        assert_eq!(finalize_parsed(&p, 3840, 2160).quality, "2160P");
        // dims 优先（即使解析出 8K，实测 1280x720 仍为 720P）
        let p8 = parse_filename("【8K】流萤 01", &[]);
        assert_eq!(p8.quality_name, "4320P");
        assert_eq!(finalize_parsed(&p8, 1280, 720).quality, "720P");
        // 无标签、dims 落到“其它”
        let plain = parse_filename("流萤 01", &[]);
        assert_eq!(plain.quality_name, "");
        assert_eq!(finalize_parsed(&plain, 0, 0).quality, "其它");
        assert_eq!(finalize_parsed(&plain, 1500, 600).quality, "480P");
        // 无标签、dims 有效
        let p1080 = parse_filename("【1080P】流萤 01", &[]);
        assert_eq!(finalize_parsed(&p1080, 0, 0).quality, "1080P");
        // variant 默认“原版”；向量克隆
        let f0 = finalize_parsed(&p1080, 0, 0);
        assert_eq!(f0.variant, "原版");
        assert_eq!(f0.parser_ver, 10);
    }

    #[test]
    fn quality_from_dims_table() {
        assert_eq!(quality_from_dims(0, 0), "");
        assert_eq!(quality_from_dims(1920, 1080), "1080P");
        assert_eq!(quality_from_dims(1280, 720), "720P");
        assert_eq!(quality_from_dims(2560, 1440), "1440P");
        assert_eq!(quality_from_dims(3840, 2160), "2160P");
        assert_eq!(quality_from_dims(640, 480), "480P");
        assert_eq!(quality_from_dims(320, 240), "其它");
        assert_eq!(quality_from_dims(100, 2000), "2160P");
        assert_eq!(quality_from_dims(2000, 100), "其它");
    }

    #[test]
    fn extract_author_cases() {
        assert_eq!(extract_author(&dirs(&["2025-01", "作者A"]), r"D:\视频"), "作者A");
        assert_eq!(extract_author(&dirs(&["2025-01", "作者A"]), ""), "作者A");
        assert_eq!(extract_author(&dirs(&["合集", "作者A"]), r"D:\视频"), "作者A");
        assert_eq!(extract_author(&dirs(&["作者A（合集）"]), r"D:\视频"), "作者A");
        assert_eq!(
            extract_author(&dirs(&["#作者A#作者B"]), r"D:\视频"),
            "作者A / 作者B"
        );
        assert_eq!(extract_author(&dirs(&["白米丶白米"]), r"D:\视频"), "白米丶白米");
        assert_eq!(
            extract_author(&dirs(&["好想鼠 推特合集 32P+75V-1.83G"]), r"D:\视频"),
            "好想鼠"
        );
        assert_eq!(extract_author(&dirs(&["2025-01"]), r"D:\视频\白米"), "白米");
        assert_eq!(extract_author(&dirs(&["2025-01"]), r"C:\"), "");
        assert_eq!(
            extract_author(&dirs(&["新建文件夹"]), r"D:\视频\新建文件夹"),
            ""
        );
        assert_eq!(extract_author(&dirs(&["某作者 2025-09"]), r"D:\视频"), "某作者");
        assert_eq!(extract_author(&[], r"D:\视频\baimi"), "白米");
        assert_eq!(extract_author(&dirs(&["# 作者X"]), r"D:\视频"), "作者X");
        assert_eq!(
            extract_author(&dirs(&["1920x1080", "真作者"]), r"D:\视频"),
            "真作者"
        );
        assert_eq!(clean_author_text("  #  foo   bar  "), "foo bar");
        assert_eq!(author_name_from("【75V】某人（1.8G）"), "某人");
    }

    #[test]
    fn title_zh_cases() {
        assert_eq!(title_zh_for("Abracadabra"), "魔咒");
        assert_eq!(title_zh_for("AOA - Bing Bing"), "AOA - 转圈圈");
        assert_eq!(title_zh_for("(G)I-DLE - Queencard"), "(G)I-DLE - 女王牌");
        assert_eq!(title_zh_for("Acheron FULL"), "黄泉 完整版");
        assert_eq!(title_zh_for("Abracadabra NSFW"), "魔咒");
        assert_eq!(title_zh_for("ALIEN (2)"), "异类");
        assert_eq!(title_zh_for("ALIEN fix"), "异类");
        assert_eq!(title_zh_for("No.12 ALIEN"), "异类");
        assert_eq!(title_zh_for("ALIEN_part2"), "异类");
        assert_eq!(title_zh_for("Tifa Doggy"), "蒂法 后入");
        assert_eq!(title_zh_for("Dance from Genshin Impact"), "舞蹈 from 原神");
        assert_eq!(title_zh_for("unknown title xyz"), "");
        assert_eq!(title_zh_for(""), "");

        let mut v = Video::default();
        v.title = "Abracadabra".to_string();
        assert_eq!(title_sort_key(&v), "魔咒");
        v.title = "unknown title xyz".to_string();
        assert_eq!(title_sort_key(&v), "unknown title xyz");
    }

    #[test]
    fn work_month_cases() {
        let cases: Vec<(Vec<&str>, &str, &str)> = vec![
            (vec!["202603", "白米", "白米"], "04.布洛妮娅", "2026-03"),
            (vec!["202504-", "Specially mode", "1999"], "x", "2025-04"),
            (vec!["2025-01", "Exclusive gift"], "aespa - Next Level", "2025-01"),
            (vec!["2023.05", "Dalshabet"], "joker", "2023-05"),
            (vec!["2411"], "00-01 托帕", "2024-11"),
            (vec!["2024", "2411-1080p"], "file", "2024-11"),
            (vec!["8月", "糖霜o"], "【KK 38】", ""),
            (vec!["5月", "新建文件夹_h256"], "06.镜流", ""),
            (vec!["2025-04之前", "NSFW"], "abc", ""),
            (vec!["#20260307整合", "BAIMI丶白米", "2025", "202501"], "x", "2025-01"),
            (vec!["#20260307整合", "BAIMI丶白米"], "x", ""),
            (
                vec!["心宿三kuon", "2026-01"],
                "【26.01】『Columbina』 Do the Dance_NSFW",
                "2026-01",
            ),
            (vec!["Heart"], "【26.08】Remielle&Im Ill cut1", "2026-08"),
            (vec!["x"], "【99.99】bad", ""),
            // Go 版 reWMYearCN 定义了但未使用，所以“2025年3月”不识别
            (vec!["2025年3月"], "x", ""),
            (vec![" 2025_03 "], "x", "2025-03"),
        ];
        for (d, stem, want) in cases {
            let dv = dirs(&d);
            assert_eq!(parse_work_month(&dv, stem), want, "dirs={:?} stem={:?}", d, stem);
        }
    }

    #[test]
    fn parent_dirs_of_cases() {
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\2025-01\01. 流萤.mp4", r"D:\视频"),
            strs(&["2025-01", "作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\2025-01\01. 流萤.mp4", r"D:\视频\\"),
            strs(&["2025-01", "作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\01. 流萤.mp4", r"D:\视频"),
            Vec::<String>::new()
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\a\b\01. 流萤.mp4", r"D:\视频"),
            strs(&["b", "a"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\other\a.mp4", r"D:\视频"),
            Vec::<String>::new()
        );
        assert_eq!(parent_dirs_of(r"D:\视频", r"D:\视频"), Vec::<String>::new());
        assert_eq!(parent_dirs_of(r"C:\a\b\c.mp4", r"D:\a"), Vec::<String>::new());
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\2025-01\01. 流萤.mp4", ""),
            Vec::<String>::new()
        );
        assert_eq!(
            parent_dirs_of("D:/视频/作者A/2025-01/01. 流萤.mp4", r"D:\视频"),
            strs(&["2025-01", "作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\\作者A\.\2025-01\01. 流萤.mp4", r"D:\视频"),
            strs(&["2025-01", "作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\2025-01\..\01. 流萤.mp4", r"D:\视频"),
            strs(&["作者A"])
        );
        // 复刻 Go `HasPrefix(rel, "..")` 的行为
        assert_eq!(
            parent_dirs_of(r"D:\视频\..foo\01.mp4", r"D:\视频"),
            Vec::<String>::new()
        );
        assert_eq!(
            parent_dirs_of(r"relative\dir\01.mp4", "relative"),
            strs(&["dir"])
        );
        // 根目录大小写不敏感（与 Windows 上 Go filepath.Rel 行为一致）
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\01.mp4", r"d:\视频"),
            strs(&["作者A"])
        );
        // 尾部反斜杠路径 / 无文件名 / 末尾是 ".."、"." 的路径（与 filepath.Dir 一致）
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\", r"D:\视频"),
            strs(&["作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\..", r"D:\视频"),
            strs(&["作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A\.", r"D:\视频"),
            strs(&["作者A"])
        );
        assert_eq!(
            parent_dirs_of(r"D:\视频\作者A", r"D:\视频"),
            Vec::<String>::new()
        );
        // UNC 卷名（多余的反斜杠折叠为两个）
        assert_eq!(
            parent_dirs_of(
                r"\\\server\share\a\b\c.mp4",
                r"\\\server\share"
            ),
            strs(&["b", "a"])
        );
        assert_eq!(
            parent_dirs_of(r"\\server\share\a\b\c.mp4", r"\\other\share\a"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn bucket_cases() {
        assert_eq!(fps_bucket(0.0), "other");
        assert_eq!(fps_bucket(23.9), "other");
        assert_eq!(fps_bucket(24.0), "30");
        assert_eq!(fps_bucket(49.9), "30");
        assert_eq!(fps_bucket(50.0), "60");
        assert_eq!(fps_bucket(120.0), "60");

        assert_eq!(duration_bucket(0.0), "<1");
        assert_eq!(duration_bucket(59.9), "<1");
        assert_eq!(duration_bucket(60.0), "1-3");
        assert_eq!(duration_bucket(179.0), "1-3");
        assert_eq!(duration_bucket(180.0), "3-5");
        assert_eq!(duration_bucket(299.0), "3-5");
        assert_eq!(duration_bucket(300.0), ">5");

        const MB: i64 = 1024 * 1024;
        const GB: i64 = 1024 * MB;
        assert_eq!(size_bucket(0), "<100");
        assert_eq!(size_bucket(100 * MB - 1), "<100");
        assert_eq!(size_bucket(100 * MB), "100-500");
        assert_eq!(size_bucket(500 * MB), "500-1G");
        assert_eq!(size_bucket(GB), "1-2G");
        assert_eq!(size_bucket(2 * GB), ">2G");
        assert_eq!(SIZE_ORDER.len(), 5);
    }

    #[test]
    fn sort_facet_items_cases() {
        let mut cnt: HashMap<String, i64> = HashMap::new();
        for (k, c) in [
            ("b", 1i64),
            ("a", 1),
            ("c", 5),
            ("原版", 1),
            ("差分", 9),
            ("zero", 0),
            ("其它", 2),
        ] {
            cnt.insert(k.to_string(), c);
        }
        let names = |items: Vec<FacetItem>| -> Vec<String> {
            items.into_iter().map(|i| i.name).collect()
        };
        let pref = strs(VARIANT_ORDER);
        assert_eq!(
            names(sort_facet_items(&cnt, &pref)),
            strs(&["原版", "差分", "c", "其它", "a", "b"])
        );
        assert_eq!(
            names(sort_facet_items(&cnt, &[])),
            strs(&["差分", "c", "其它", "a", "b", "原版"])
        );
        let qpref = strs(QUALITY_ORDER);
        assert_eq!(
            names(sort_facet_items(&cnt, &qpref)),
            strs(&["其它", "差分", "c", "a", "b", "原版"])
        );
        let items = sort_facet_items(&cnt, &pref);
        assert_eq!(items[0].count, 1);
        assert_eq!(items[1].count, 9);
        assert_eq!(items.len(), 6); // zero 被过滤
    }

    #[test]
    fn orders_and_misc() {
        assert_eq!(VARIANT_ORDER, &["原版", "差分", "差分2", "纯舞"]);
        assert_eq!(
            QUALITY_ORDER,
            &["4320P", "2160P", "1440P", "1080P", "720P", "480P", "其它"]
        );
        assert_eq!(SIZE_ORDER, &["<100", "100-500", "500-1G", "1-2G", ">2G"]);
        // 空输入/异常输入不 panic
        let p = parse_filename("", &[]);
        assert_eq!(p.title, "");
        let p2 = parse_filename("【】", &[]);
        assert_eq!(p2.title, "【】");
        let p3 = parse_filename("01. 【　】", &dirs(&["", "  "]));
        assert_eq!(p3.num, Some(1));
        assert_eq!(p3.title, "01. 【 】");
        let _ = finalize_parsed(&p3, -1, -1);
        let _ = parse_work_month(&[], "");
        let _ = extract_author(&dirs(&["", ""]), "/");
        let _ = title_zh_for("###");
        assert_eq!(parse_filename("🎉🎉🎉", &[]).title, "🎉🎉🎉");
        let p4 = parse_filename("a\u{3000}b - c", &[]);
        assert_eq!(p4.artist, "a b");
        assert_eq!(p4.song, "c");
        assert_eq!(p4.title, "a b - c");
    }

    #[test]
    fn role_normalization_paths() {
        // 走 normalizeRoleText 的路径：括号英文角色（含全角空格/组合词）
        let p = parse_filename("【Firefly ＆ 知更鸟】星海", &[]);
        assert_eq!(p.role, "流萤&知更鸟");
        // 游戏名剥离 + 括号别名
        let p2 = parse_filename("【Genshin Impact 云堇】霓裳", &[]);
        assert_eq!(p2.role, "云堇");
        assert_eq!(p2.variant_codes, strs(&["原神"]));
        // 别名归一：拼音 -> 中文
        let p3 = parse_filename("【Yunjin】01", &[]);
        assert_eq!(p3.role, "云堇");
        assert_eq!(p3.num, Some(1));
        assert_eq!(p3.title, "【Yunjin】01");
        // 组合词 -> code；正文单词成为角色名
        let p4 = parse_filename("【girl group】某舞", &[]);
        assert_eq!(p4.variant_codes, strs(&["女团"]));
        assert_eq!(p4.role, "某舞");
        assert_eq!(p4.song, "某舞");
    }
}
