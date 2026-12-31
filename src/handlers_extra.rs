use crate::handlers::{bad, err_json, ok_json, parse_body, parse_q, App};
use crate::library::Library;
use crate::media::RenameRuleOpts;
use crate::model::*;
use crate::parser;
use crate::rules::{validate_rule_set, RuleSet};
use crate::util::*;
use axum::body::Bytes;
use axum::extract::{Path as AxPath, RawQuery, State};
use axum::http::header::*;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::Router;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;

pub fn extra_routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/rules", get(h_rules_get).put(h_rules_save))
        .route("/api/rules/dryrun", post(h_rules_dryrun))
        .route("/api/rules/apply", post(h_rules_apply))
        .route("/api/rules/reset", post(h_rules_reset))
        .route("/api/rules/export", get(h_rules_export))
        .route("/api/rules/import", post(h_rules_save))
        .route("/api/duplicates/scan", post(h_dup_scan))
        .route("/api/duplicates/apply", post(h_dup_apply))
        .route("/api/rename/preview", post(h_rename_preview))
        .route("/api/rename/clean/apply", post(h_rename_apply))
        .route("/api/backups", get(h_backup_list).post(h_backup_create))
        .route("/api/backups/{name}", delete(h_backup_delete))
        .route("/api/backups/restore", post(h_backup_restore))
        .route("/api/cache", get(h_cache_get))
        .route("/api/cache/clear", post(h_cache_clear))
        .route("/api/settings/cache", get(h_cache_get).put(h_cache_settings))
        .route("/api/jobs", get(h_jobs_list))
        .route("/api/jobs/{id}", get(h_job_get))
        .route("/api/jobs/{id}/cancel", post(h_job_cancel))
        .route("/api/export", get(h_export_csv))
        .route("/api/health", get(h_health))
        .route("/api/stats", get(h_stats))
        .route("/api/transcode/candidates", get(h_transcode))
        .route("/api/quality/fix", post(h_quality_fix))
        .route("/api/authors", get(h_authors_list))
        .route("/api/authors/apply", post(h_authors_apply))
}

fn decode_rules(raw: &[u8]) -> Result<RuleSet, String> {
    if raw.is_empty() {
        return Err("empty body".into());
    }
    let v: Value = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
    let inner = match v.get("rules") {
        Some(r) if r.is_object() => r.clone(),
        _ => v,
    };
    serde_json::from_value::<RuleSet>(inner).map_err(|e| e.to_string())
}

async fn h_rules_get(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "rules": app.lib.store.get_rules()}))
}

async fn h_rules_save(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let mut rs = match decode_rules(&body) {
        Ok(v) => v,
        Err(e) => return bad(format!("invalid rules json: {}", e)),
    };
    if let Err(e) = validate_rule_set(&mut rs) {
        return bad(e);
    }
    if let Err(e) = app.lib.store.save_rules(&mut rs) {
        return bad(e);
    }
    let dry = app.lib.store.dry_run_rules(&rs);
    app.bump_ui();
    ok_json(json!({"ok": true, "rules": app.lib.store.get_rules(), "dryrun": dry, "version": app.lib.store.version()}))
}

async fn h_rules_dryrun(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let rs = if body.len() > 2 {
        decode_rules(&body).unwrap_or_else(|_| app.lib.store.get_rules())
    } else {
        app.lib.store.get_rules()
    };
    ok_json(serde_json::to_value(app.lib.store.dry_run_rules(&rs)).unwrap_or(json!({})))
}

async fn h_rules_apply(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let mut rs = if body.len() > 2 {
        match decode_rules(&body) {
            Ok(v) => v,
            Err(e) => return bad(format!("invalid rules json: {}", e)),
        }
    } else {
        app.lib.store.get_rules()
    };
    if let Err(e) = validate_rule_set(&mut rs) {
        return bad(e);
    }
    if let Err(e) = app.lib.create_backup("pre-rules", "") {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let total = app.lib.store.count() as i64;
    let st = app.lib.store.clone();
    let job = app.lib.jobs.start("rules", "Apply auto rules", total, true, Box::new(move |_cancel, set| {
        set(0, total, "applying");
        let cols: HashSet<String> = st.mu.read().unwrap().collections.iter().map(|c| c.name.clone()).collect();
        let report = st.apply_rules(&mut rs, &cols)?;
        set(total, total, "done");
        serde_json::to_value(report).map_err(|e| e.to_string())
    }));
    match job {
        Ok(j) => ok_json(json!({"ok": true, "job": j})),
        Err(e) => err_json(StatusCode::CONFLICT, e),
    }
}

async fn h_rules_reset(State(app): State<Arc<App>>) -> Response {
    let rs = app.lib.store.reset_rules();
    let dry = app.lib.store.dry_run_rules(&rs);
    app.bump_ui();
    ok_json(json!({"ok": true, "rules": rs, "dryrun": dry}))
}

async fn h_rules_export(State(app): State<Arc<App>>) -> Response {
    let raw = serde_json::to_vec_pretty(&app.lib.store.get_rules()).unwrap_or_default();
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
            (CONTENT_DISPOSITION, "attachment; filename=\"rules.json\"".to_string()),
        ],
        raw,
    )
        .into_response()
}

async fn h_dup_scan(State(app): State<Arc<App>>) -> Response {
    ok_json(app.lib.store.scan_duplicates())
}

async fn h_dup_apply(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let remove_ids: Vec<String> = v["remove_ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let mode = {
        let m = v["mode"].as_str().unwrap_or("");
        if m.is_empty() { "recycle".to_string() } else { m.to_string() }
    };
    if remove_ids.is_empty() {
        return bad("no files selected");
    }
    let resp = app.lib.store.scan_duplicates();
    let groups = resp["groups"].as_array().cloned().unwrap_or_default();
    let mut keep: HashSet<String> = HashSet::new();
    let mut group_of: HashSet<String> = HashSet::new();
    let mut group_items: Vec<(String, Vec<String>)> = Vec::new();
    for g in &groups {
        let gid = g["id"].as_str().unwrap_or("").to_string();
        if let Some(k) = g["keep_id"].as_str() {
            keep.insert(k.to_string());
        }
        let mut ids = Vec::new();
        for it in g["items"].as_array().cloned().unwrap_or_default() {
            if let Some(id) = it["id"].as_str() {
                group_of.insert(id.to_string());
                ids.push(id.to_string());
            }
        }
        group_items.push((gid, ids));
    }
    let remove: HashSet<String> = remove_ids.iter().filter(|x| !x.is_empty()).cloned().collect();
    for id in &remove {
        if keep.contains(id) {
            return bad(format!("refusing to remove kept file: {}", id));
        }
        if !group_of.contains(id) {
            return bad(format!("file not in duplicate groups: {}", id));
        }
    }
    for (gid, ids) in &group_items {
        if ids.iter().all(|id| remove.contains(id)) {
            return bad(format!("group would become empty: {}", gid));
        }
    }
    if let Err(e) = app.lib.create_backup("pre-dedup", "") {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let ids: Vec<String> = remove.into_iter().collect();
    let n = ids.len() as i64;
    let lib = app.lib.clone();
    let job = app.lib.jobs.start("dedup", "Deduplicate", n, true, Box::new(move |_cancel, set| {
        let (deleted, failed) = lib.delete_videos(&ids, &mode)?;
        set(n, n, "done");
        Ok(json!({"deleted": deleted.len(), "failed": failed}))
    }));
    match job {
        Ok(j) => ok_json(json!({"ok": true, "job": j})),
        Err(e) => err_json(StatusCode::CONFLICT, e),
    }
}

fn parse_opts(v: &Value) -> RenameRuleOpts {
    serde_json::from_value::<RenameRuleOpts>(v.clone()).unwrap_or_default().with_defaults()
}

async fn h_rename_preview(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let opts = parse_opts(&v["rules"]);
    let items = app.lib.preview_rename_clean(&ids, &opts);
    let ok_count = items.iter().filter(|i| i.status == "ok").count();
    let total = items.len();
    ok_json(json!({"ok": true, "items": items, "ok_count": ok_count, "total": total}))
}

async fn h_rename_apply(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let ids: Vec<String> = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let opts = parse_opts(&v["rules"]);
    let preview = app.lib.preview_rename_clean(&ids, &opts);
    let todo: Vec<(String, String)> = preview.into_iter().filter(|i| i.status == "ok").map(|i| (i.id, i.new_name)).collect();
    if todo.is_empty() {
        return bad("nothing to rename");
    }
    if let Err(e) = app.lib.create_backup("pre-rename", "") {
        return err_json(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let n = todo.len() as i64;
    let lib = app.lib.clone();
    let job = app.lib.jobs.start("rename", "Clean filenames", n, true, Box::new(move |cancel, set| {
        let mut failed: Vec<Value> = Vec::new();
        let mut renamed = 0i64;
        for (i, (id, new_name)) in todo.iter().enumerate() {
            if cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(json!({"renamed": renamed, "failed": failed}));
            }
            match lib.rename_video(id, new_name) {
                Ok(_) => renamed += 1,
                Err(e) => failed.push(json!({"id": id, "error": e})),
            }
            set((i + 1) as i64, n, new_name);
        }
        Ok(json!({"renamed": renamed, "failed": failed}))
    }));
    match job {
        Ok(j) => ok_json(json!({"ok": true, "job": j})),
        Err(e) => err_json(StatusCode::CONFLICT, e),
    }
}

// ---------- 系统 ----------

async fn h_backup_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "items": app.lib.list_backups()}))
}

async fn h_backup_create(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = parse_body(&body).unwrap_or(Value::Null);
    let label = v["label"].as_str().unwrap_or("").trim().to_string();
    match app.lib.create_backup("manual", &label) {
        Ok(info) => ok_json(json!({"ok": true, "item": info})),
        Err(e) => err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn h_backup_delete(State(app): State<Arc<App>>, AxPath(name): AxPath<String>) -> Response {
    match app.lib.delete_backup(&name) {
        Ok(()) => ok_json(json!({"ok": true})),
        Err(e) => bad(e),
    }
}

async fn h_backup_restore(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    if v["confirm"].as_str() != Some("RESTORE") {
        return bad("confirm must be RESTORE");
    }
    if !app.lib.jobs.active_write().is_empty() {
        return err_json(StatusCode::CONFLICT, format!("write job active: {}", app.lib.jobs.active_write()));
    }
    match app.lib.restore_backup(v["name"].as_str().unwrap_or("")) {
        Ok(res) => {
            app.bump_ui();
            ok_json(res)
        }
        Err(e) => bad(e),
    }
}

async fn h_cache_get(State(app): State<Arc<App>>) -> Response {
    let cs = app.lib.cache_stats();
    ok_json(json!({
        "ok": true, "proxy": cs["proxy"], "remux": cs["remux"], "thumbs": cs["thumbs"], "tmp": cs["tmp"],
        "max_gb": cs["max_gb"], "auto_evict": cs["auto_evict"],
    }))
}

async fn h_cache_settings(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let max_gb = v["max_gb"].as_f64().unwrap_or(0.0);
    let auto_evict = v["auto_evict"].as_bool().unwrap_or(false);
    match app.lib.set_cache_settings(max_gb, auto_evict) {
        Ok(()) => ok_json(json!({"ok": true, "max_gb": max_gb, "auto_evict": auto_evict})),
        Err(e) => bad(e),
    }
}

async fn h_cache_clear(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("bad request"),
    };
    let mut target = v["target"].as_str().unwrap_or("").to_string();
    let mut days = v["older_than_days"].as_i64().unwrap_or(0);
    if target == "old" {
        target = "proxy".into();
        if days <= 0 {
            days = 30;
        }
    }
    if target != "proxy" && target != "thumbs" && target != "tmp" {
        return bad("invalid target");
    }
    let (freed, removed) = app.lib.clear_cache(&target, days);
    app.bump_ui();
    ok_json(json!({"ok": true, "freed_bytes": freed, "removed": removed}))
}

async fn h_jobs_list(State(app): State<Arc<App>>) -> Response {
    ok_json(json!({"ok": true, "jobs": app.lib.jobs.list(), "active_write": app.lib.jobs.active_write()}))
}

async fn h_job_get(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    match app.lib.jobs.get(&id) {
        Some(j) => ok_json(json!({"ok": true, "job": j})),
        None => err_json(StatusCode::NOT_FOUND, "job not found"),
    }
}

async fn h_job_cancel(State(app): State<Arc<App>>, AxPath(id): AxPath<String>) -> Response {
    ok_json(json!({"ok": app.lib.jobs.cancel(&id)}))
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv_line(cells: &[String]) -> String {
    let mut line = cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",");
    line.push_str("\r\n");
    line
}

async fn h_export_csv(State(app): State<Arc<App>>, RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let sort_key = {
        let s = q_first(&q, "sort");
        if s.is_empty() { "name".to_string() } else { s }
    };
    let dir = if q_first(&q, "dir") == "desc" { "desc".to_string() } else { "asc".to_string() };
    let f = Filters::from_query(&q);
    let ids = app.lib.store.matching_ids(f, &sort_key, &dir);
    let mut out = String::from("\u{feff}");
    out.push_str(&csv_line(&[
        "id", "name", "title", "title_zh", "role", "author", "artist", "song", "quality", "width", "height", "duration",
        "size", "codec", "tags", "favorite", "status", "rating", "note", "path", "added", "last_played",
    ].iter().map(|s| s.to_string()).collect::<Vec<_>>()));
    for id in ids {
        let Some(v) = app.lib.store.get_video(&id) else { continue };
        let row: Vec<String> = vec![
            v.id.clone(), v.name.clone(), v.title.clone(), parser::title_zh_for(&v.title), v.role.clone(), v.author.clone(),
            v.artist.clone(), v.song.clone(), v.quality.clone(), v.w.to_string(), v.h.to_string(), format!("{:.1}", v.duration),
            v.size.to_string(), v.codec.clone(), v.tags.join("|"), v.favorite.to_string(), v.status.clone(), v.rating.to_string(),
            v.note.clone(), v.path.clone(), format!("{:.0}", v.added), format!("{:.0}", v.last_played),
        ];
        out.push_str(&csv_line(&row));
    }
    (
        StatusCode::OK,
        [
            (CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (CONTENT_DISPOSITION, "attachment; filename=\"video-library.csv\"".to_string()),
            (CACHE_CONTROL, "no-store".to_string()),
        ],
        out.into_bytes(),
    )
        .into_response()
}

async fn h_health(State(app): State<Arc<App>>) -> Response {
    let mut secs = app.lib.store.health_sections();
    let dup = app.lib.store.scan_duplicates();
    let clean_groups = dup["clean_groups"].as_i64().unwrap_or(0);
    let mut dup_sec = json!({
        "key": "dup", "group": "整理", "title": "重复文件", "count": clean_groups,
        "bytes": dup["savings_bytes"].as_i64().unwrap_or(0),
        "severity": if clean_groups > 0 { "warn" } else { "ok" }, "modal": "dupCleaner",
    });
    if clean_groups == 0 {
        dup_sec["severity"] = json!("ok");
    }
    secs.insert(0, dup_sec);
    let cs = app.lib.cache_stats();
    let cache_bytes = ["proxy", "remux", "thumbs", "tmp"].iter().map(|k| cs[*k]["bytes"].as_i64().unwrap_or(0)).sum::<i64>();
    let cache_count = ["proxy", "remux", "thumbs", "tmp"].iter().map(|k| cs[*k]["count"].as_i64().unwrap_or(0)).sum::<i64>();
    let max_gb = cs["max_gb"].as_f64().unwrap_or(0.0);
    let http_bytes = cs["proxy"]["bytes"].as_i64().unwrap_or(0) + cs["remux"]["bytes"].as_i64().unwrap_or(0);
    let cache_sev = if http_bytes > (max_gb * 1024.0 * 1024.0 * 1024.0) as i64 { "warn" } else { "info" };
    secs.push(json!({
        "key": "cache", "group": "存储", "title": "缓存占用", "count": cache_count, "bytes": cache_bytes,
        "severity": cache_sev, "modal": "cache",
    }));
    let plan = app.lib.store.plan_quality_fix();
    for s in secs.iter_mut() {
        if s["key"].as_str() == Some("quality_mismatch") {
            s["fixable"] = json!(plan["affected"].as_i64().unwrap_or(0));
            s["skipped"] = json!(plan["skipped"].as_i64().unwrap_or(0));
        }
    }
    ok_json(json!({"ok": true, "sections": secs, "generated_at": now_float()}))
}

async fn h_stats(State(app): State<Arc<App>>) -> Response {
    ok_json(app.lib.store.stats())
}

async fn h_transcode(State(app): State<Arc<App>>, RawQuery(raw): RawQuery) -> Response {
    let q = parse_q(&raw);
    let (items, total) = app.lib.transcode_candidates();
    if q_first(&q, "format") == "csv" {
        let mut out = String::from("\u{feff}");
        out.push_str(&csv_line(&["id", "name", "width", "height", "size_bytes", "est_save_bytes", "path"].iter().map(|s| s.to_string()).collect::<Vec<_>>()));
        for c in items {
            let row = vec![
                c["id"].as_str().unwrap_or("").to_string(),
                c["name"].as_str().unwrap_or("").to_string(),
                c["w"].as_i64().unwrap_or(0).to_string(),
                c["h"].as_i64().unwrap_or(0).to_string(),
                c["size"].as_i64().unwrap_or(0).to_string(),
                c["est_save"].as_i64().unwrap_or(0).to_string(),
                c["path"].as_str().unwrap_or("").to_string(),
            ];
            out.push_str(&csv_line(&row));
        }
        return (
            StatusCode::OK,
            [
                (CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
                (CONTENT_DISPOSITION, "attachment; filename=\"transcode-candidates.csv\"".to_string()),
            ],
            out.into_bytes(),
        )
            .into_response();
    }
    let count = items.len();
    ok_json(json!({"ok": true, "items": items, "count": count, "total_save": total}))
}

async fn h_quality_fix(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let dry_run = v["dry_run"].as_bool().unwrap_or(false);
    let confirm = v["confirm"].as_bool().unwrap_or(false);
    if dry_run || !confirm {
        let rep = app.lib.store.plan_quality_fix();
        return ok_json(json!({"ok": true, "dry_run": true, "report": rep, "version": app.lib.store.version()}));
    }
    let active = app.lib.jobs.active_write();
    if !active.is_empty() {
        return err_json(StatusCode::CONFLICT, format!("write job active: {}", active));
    }
    let plan = app.lib.store.plan_quality_fix();
    if plan["affected"].as_i64().unwrap_or(0) == 0 {
        return ok_json(json!({"ok": true, "dry_run": false, "report": plan, "version": app.lib.store.version()}));
    }
    let backup = match app.lib.create_backup("pre-quality-fix", "画质字段批量校正前") {
        Ok(b) => b,
        Err(e) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let (rep, ver) = app.lib.store.apply_quality_fix();
    app.bump_ui();
    ok_json(json!({"ok": true, "dry_run": false, "report": rep, "backup": backup.name, "version": ver}))
}

async fn h_authors_list(State(app): State<Arc<App>>) -> Response {
    ok_json(app.lib.store.authors_report())
}

async fn h_authors_apply(State(app): State<Arc<App>>, body: Bytes) -> Response {
    let v: Value = match parse_body(&body) {
        Ok(v) => v,
        Err(_) => return bad("请求格式错误"),
    };
    let action = v["action"].as_str().unwrap_or("");
    let from: Vec<String> = v["from"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
    let to = v["to"].as_str().unwrap_or("");
    let _ = app.lib.create_backup("pre-authors", "");
    match app.lib.store.authors_apply(action, &from, to) {
        Ok(res) => {
            app.bump_ui();
            ok_json(res)
        }
        Err(e) => bad(e),
    }
}

pub fn _unused(_: fn(&Library) -> i32) {}
