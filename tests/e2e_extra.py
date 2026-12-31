import json, time, urllib.request, urllib.error, sys

BASE = "http://127.0.0.1:8897"
ok = fail = 0

def call(method, path, body=None, raw=False, headers=None):
    h = {"Content-Type": "application/json"}
    if headers: h.update(headers)
    data = json.dumps(body, ensure_ascii=False).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            b = r.read()
            if raw: return r.status, b, {k.lower(): v for k, v in r.headers.items()}
            return r.status, json.loads(b.decode())
    except urllib.error.HTTPError as e:
        b = e.read()
        try: return e.code, json.loads(b.decode())
        except Exception: return e.code, b.decode("utf-8", "replace")

def check(name, cond, extra=""):
    global ok, fail
    if cond: ok += 1; print("PASS", name, extra)
    else: fail += 1; print("FAIL", name, extra)

# rescan to pick up new files
st, r = call("POST", "/api/rescan", {})
check("rescan", st == 200 and r.get("ok"), str(r))
for _ in range(60):
    st, s = call("GET", "/api/state")
    if s["total"] == 4 and s["scanning"] == 0 and s["thumbs_pending"] == 0: break
    time.sleep(0.5)
check("total-4", s["total"] == 4, f"total={s['total']} scanning={s['scanning']} thumbs={s['thumbs_pending']}")

st, v = call("GET", "/api/videos?pageSize=10")
items = v["items"]
hevc = next((i for i in items if "HEVC" in i["name"]), None)
h264 = next((i for i in items if i["name"].startswith("01.")), None)
check("hevc-parsed", hevc is not None and hevc["codec"] == "hevc", str(hevc and hevc["codec"]))
check("h264-parsed", h264 is not None and h264["codec"] == "h264", str(h264 and h264["codec"]))

# 字幕：旁挂 srt
st, r = call("GET", f"/api/videos/{h264['id']}/subs")
tracks = r.get("tracks", [])
check("subs-sidecar-listed", st == 200 and any(t.get("source") == "ext" and t.get("ext") == ".srt" for t in tracks), str(tracks))
track = next((t for t in tracks if t.get("source") == "ext"), None)
if track:
    import urllib.parse
    st, b, hd = call("GET", f"/api/subtitle/{h264['id']}?track=" + urllib.parse.quote("ext:" + track["title"]), raw=True)
    check("subtitle-vtt", st == 200 and b"WEBVTT" in b and "text/vtt" in hd.get("content-type", ""), f"status={st} len={len(b)}")

# 代理转码（h264 也能跑通流程）
st, r = call("POST", f"/api/videos/{h264['id']}/proxy", {"reason": "test"})
check("proxy-ensure", st == 200 and r.get("status") in ("queued", "pending", "ready"), str(r))
deadline = time.time() + 120
status = r.get("status")
while time.time() < deadline:
    st, r = call("GET", f"/api/proxy/{h264['id']}/status")
    status = r.get("status")
    if status == "ready": break
    time.sleep(0.5)
check("proxy-ready", status == "ready", f"status={status} percent={r.get('percent')}")
st, b, hd = call("GET", f"/api/proxy/{h264['id']}", raw=True, headers={"Range": "bytes=0-1023"})
check("proxy-file", st == 206 and len(b) == 1024 and "video/mp4" in hd.get("content-type", ""), f"status={st} len={len(b)} ct={hd.get('content-type')}")

# 换封装（HEVC → hvc1）
st, r = call("POST", f"/api/videos/{hevc['id']}/remux", {})
check("remux-ensure", st == 200 and r.get("status") in ("queued", "pending", "ready"), str(r))
deadline = time.time() + 60
while time.time() < deadline:
    st, r = call("GET", f"/api/remux/{hevc['id']}/status")
    if r.get("status") == "ready": break
    time.sleep(0.4)
check("remux-ready", r.get("status") == "ready", str(r))
if r.get("status") == "ready":
    st, b, hd = call("GET", f"/api/remux/{hevc['id']}", raw=True, headers={"Range": "bytes=0-511"})
    check("remux-file", st == 206 and len(b) == 512 and b[4:8] == b"ftyp", f"status={st} len={len(b)}")

# 规则保存 / 校验 / 重置
st, r = call("GET", "/api/rules")
rs = r["rules"]
rs["rules"].append({"id": "e2e-rule", "name": "E2E", "enabled": True, "priority": 99, "when": {"name_regex": "HEVC"}, "do": {"add_tags": ["规则｜HEVC"]}})
st, r = call("PUT", "/api/rules", rs)
check("rules-save", st == 200 and any(x["id"] == "e2e-rule" for x in r["rules"]["rules"]) and r.get("dryrun", {}).get("ok"), str(st))
st, r = call("PUT", "/api/rules", {"rules": {"version": 1, "rules": [{"id": "bad", "enabled": True, "priority": 1, "when": {"name_regex": "("}, "do": {"add_tags": ["x"]}}]}})
check("rules-invalid-regex", st == 400, f"status={st} err={r.get('error') if isinstance(r, dict) else r}")
st, r = call("POST", "/api/rules/reset", {})
check("rules-reset", st == 200 and len(r["rules"]["rules"]) == 3, str(len(r.get("rules", {}).get("rules", []))))
st, r, _h = call("GET", "/api/rules/export", raw=True)
check("rules-export", st == 200 and b'"auto-type"' in r, str(len(r)))

# 画质校正（dry-run）
st, r = call("POST", "/api/quality/fix", {"dry_run": True})
check("quality-fix-dryrun", st == 200 and r.get("dry_run") is True and "report" in r, str(r.get("report", {}).get("total")))

# 作者管理
st, r = call("GET", "/api/authors")
check("authors-list", st == 200 and r.get("total", 0) >= 2, str(r.get("total")))
st, r = call("POST", "/api/authors/apply", {"action": "hide", "from": ["media"]})
check("authors-hide", st == 200 and r.get("affected", 0) >= 1, str(r))
st, r = call("POST", "/api/authors/apply", {"action": "reset"})
check("authors-reset", st == 200, str(r))

# 文件名清洗预览 + 应用
st, r = call("POST", f"/api/videos/{h264['id']}/rename", {"name": "www.ad.com@01. 流萤 1080P - Copy [1.5GB]"})
check("rename-with-ad", st == 200, str(st))
ad_id = r.get("item", {}).get("id")
st, r = call("POST", "/api/rename/preview", {"ids": [ad_id], "rules": {"strip_ads": True, "strip_capacity": True, "strip_platform": True, "norm_spaces": True, "strip_tech": True}})
its = r.get("items", [])
check("rename-preview-ok", st == 200 and len(its) == 1 and its[0]["status"] == "ok", str(its))
if its and its[0]["status"] == "ok":
    newname = its[0]["new_name"]
    check("rename-clean-content", "ad.com" not in newname and "1.5GB" not in newname, newname)
    st, r = call("POST", "/api/rename/clean/apply", {"ids": [ad_id], "rules": {"strip_ads": True, "strip_capacity": True, "strip_platform": True, "norm_spaces": True}})
    jid = r.get("job", {}).get("id")
    for _ in range(40):
        st2, jr = call("GET", f"/api/jobs/{jid}")
        if jr["job"]["status"] != "running": break
        time.sleep(0.25)
    check("rename-clean-apply", jr["job"]["status"] == "done" and jr["job"]["result"]["renamed"] == 1, str(jr["job"].get("result")))
    # 改回去
    st, v2 = call("GET", "/api/videos?pageSize=20&q=%E6%B5%81%E8%90%A4")
    cur = next((i for i in v2["items"] if i["name"] != h264["name"] and i["name"].startswith("01.")), None)
    if cur:
        call("POST", f"/api/videos/{cur['id']}/rename", {"name": "01. 流萤【1080P】【差分】AOA - Excuse me"})

# 备份创建 + 恢复
st, r = call("POST", "/api/backups", {"label": "extra"})
bname = r["item"]["name"]
check("backup-create", st == 200 and bname.endswith(".json.gz"), bname)
st, r = call("POST", "/api/backups/restore", {"name": bname, "confirm": "WRONG"})
check("backup-restore-needs-confirm", st == 400, str(st))
st, r = call("POST", "/api/backups/restore", {"name": bname, "confirm": "RESTORE"})
check("backup-restore", st == 200 and r.get("ok") and r.get("restored") == 4, str(r))
st, r = call("DELETE", f"/api/backups/{bname}")
check("backup-delete", st == 200 and r.get("ok"), str(r))

# 缓存设置与清理
st, r = call("PUT", "/api/settings/cache", {"max_gb": 10, "auto_evict": True})
check("cache-settings", st == 200 and r.get("max_gb") == 10 and r.get("auto_evict") is True, str(r))
st, r = call("POST", "/api/cache/clear", {"target": "proxy"})
check("cache-clear", st == 200 and r.get("removed", 0) >= 1, str(r))

# 待归类 / health 再次检查
st, r = call("GET", "/api/health")
check("health-after", st == 200 and any(s["key"] == "cache" for s in r["sections"]), str(len(r["sections"])))
st, r = call("GET", "/api/transcode/candidates")
check("transcode-candidates", st == 200 and r.get("ok"), str(r.get("count")))

print(f"\n==== EXTRA RESULT: {ok} passed, {fail} failed ====")
sys.exit(0 if fail == 0 else 1)
