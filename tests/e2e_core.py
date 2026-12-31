import json, time, urllib.request, urllib.error, os, sys

BASE = "http://127.0.0.1:8897"
ok = 0
fail = 0

def call(method, path, body=None, headers=None, raw=False):
    url = BASE + path
    data = None
    h = {"Content-Type": "application/json"}
    if headers: h.update(headers)
    if body is not None:
        data = json.dumps(body, ensure_ascii=False).encode("utf-8")
    req = urllib.request.Request(url, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            b = r.read()
            if raw:
                return r.status, b, dict(r.headers)
            try: return r.status, json.loads(b.decode("utf-8"))
            except Exception: return r.status, b.decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        b = e.read()
        try: return e.code, json.loads(b.decode("utf-8"))
        except Exception: return e.code, b.decode("utf-8", "replace")

def check(name, cond, extra=""):
    global ok, fail
    if cond:
        ok += 1
        print(f"PASS {name} {extra}")
    else:
        fail += 1
        print(f"FAIL {name} {extra}")

st, r = call("GET", "/api/state")
check("state-initial", st == 200 and r["total"] == 0, str(r.get("total")))

st, r = call("POST", "/api/roots", {"path": r"C:\Users\yzx\_vl_rust_e2e\media"})
check("add-root", st == 200 and r.get("ok"), str(r))

deadline = time.time() + 60
while time.time() < deadline:
    st, s = call("GET", "/api/state")
    if s.get("total") == 3 and s.get("scanning") == 0:
        break
    time.sleep(0.5)
check("scan-total-3", s.get("total") == 3, f"total={s.get('total')} scanning={s.get('scanning')} thumbs_pending={s.get('thumbs_pending')}")

# 等缩略图
deadline = time.time() + 60
while time.time() < deadline:
    st, s = call("GET", "/api/state")
    if s.get("thumbs_pending") == 0:
        break
    time.sleep(0.5)
st, vids = call("GET", "/api/videos?page=1&pageSize=10")
check("videos-list", st == 200 and vids.get("total") == 3 and len(vids.get("items", [])) == 3, str(vids.get("total")))
items = vids["items"]
for it in items:
    print("  item:", it["id"], it["name"], "| role:", it["role"], "| author:", it["author"], "| quality:", it["quality"], "| variant:", it["variant"], "| thumb:", it["has_thumb"], "| dur:", it["duration"])
check("all-have-thumb", all(i["has_thumb"] for i in items), str([i["has_thumb"] for i in items]))
check("parse-role", any(i["role"] == "流萤" for i in items) and any(i["role"] == "云堇" for i in items), str([i["role"] for i in items]))
check("parse-quality-by-dims", all(i["quality"] == "720P" for i in items), str([i["quality"] for i in items]))
check("author-from-folder", any(i["author"] == "白米" for i in items), str([i["author"] for i in items]))
by_role = {i["role"]: i for i in items if i["role"]}
fid = items[0]["id"]

st, b, hd = call("GET", f"/api/thumb/{fid}", raw=True)
hl = {k.lower(): v for k, v in hd.items()}
check("thumb-200-jpeg", st == 200 and b[:2] == b"\xff\xd8" and "image/jpeg" in hl.get("content-type", ""), f"status={st} bytes={len(b)} head={b[:4]!r} ct={hl.get('content-type')}")

st, b, hd = call("GET", f"/api/orig/{fid}", raw=True, headers={"Range": "bytes=0-99"})
hl = {k.lower(): v for k, v in hd.items()}
check("orig-range-206", st == 206 and len(b) == 100 and hl.get("content-range", "").startswith("bytes 0-99/"), f"status={st} len={len(b)} cr={hl.get('content-range')}")

st, r = call("POST", f"/api/videos/{fid}/favorite", {"value": True})
check("favorite", st == 200 and r.get("ok"), str(r))
st, s = call("GET", "/api/state")
check("state-fav-count", s.get("counts", {}).get("fav") == 1, str(s.get("counts")))

st, r = call("POST", f"/api/videos/{fid}/tags", {"add": ["测试标签", "e2e"]})
check("add-tags", st == 200 and "测试标签" in r.get("tags", []), str(r))
st, r = call("POST", f"/api/videos/{fid}/tags", {"remove": ["e2e"]})
check("remove-tags", st == 200 and "e2e" not in r.get("tags", []), str(r))

st, det = call("GET", f"/api/videos/{fid}")
dur = det["item"]["duration"]
st, r = call("POST", f"/api/videos/{fid}/progress", {"position": dur * 0.95, "duration": dur, "ended": True})
st, det = call("GET", f"/api/videos/{fid}")
check("progress-watched", det["item"]["status"] == "watched" and abs(det["item"]["progress"] - dur) < 0.01, f"status={det['item']['status']} progress={det['item']['progress']}")

st, r = call("POST", f"/api/videos/{fid}/meta", {"rating": 5, "note": "很好看"})
check("meta", st == 200 and r["item"]["rating"] == 5 and r["item"]["note"] == "很好看", str(r.get("ok")))

st, r = call("POST", "/api/collections", {"name": "测试合集", "ids": [i["id"] for i in items[:2]]})
check("collection-add", st == 200 and r["collection"]["added"] == 2, str(r))
cid = r.get("collection", {}).get("id")
st, r = call("POST", "/api/collections/add", {"id": cid, "ids": [items[2]["id"]]})
check("collection-add-items", st == 200 and r.get("added") == 1 and r.get("count") == 3, str(r))
st, r = call("POST", "/api/collections/reorder", {"name": "测试合集", "ids": [items[2]["id"], items[0]["id"], items[1]["id"]]})
check("collection-reorder", st == 200 and r.get("ok"), str(r))
st, r, _h = call("GET", "/api/collections/export.m3u?name=%E6%B5%8B%E8%AF%95%E5%90%88%E9%9B%86", raw=True)
check("collection-m3u", st == 200 and "#EXTM3U" in r.decode("utf-8"), str(r)[:40])
st, r = call("GET", f"/api/videos?collection={cid}&pageSize=10")
order_ids = [i["id"] for i in r.get("items", [])]
check("collection-filter-order", order_ids == [items[2]["id"], items[0]["id"], items[1]["id"]], str(order_ids))
st, r = call("POST", "/api/collections/rename", {"id": cid, "name": "改名合集"})
check("collection-rename", st == 200 and r.get("ok"), str(r))

st, r = call("POST", "/api/smartviews", {"name": "我的视图", "query": "fav=1"})
check("smartview-add", st == 200 and r.get("smart_view", {}).get("name") == "我的视图", str(r))
svid = r.get("smart_view", {}).get("id")
st, r = call("POST", "/api/smartviews/delete", {"id": svid})
check("smartview-delete", st == 200 and r.get("ok"), str(r))

st, r = call("GET", "/api/rules")
check("rules-get", st == 200 and len(r.get("rules", {}).get("rules", [])) >= 3, str(len(r.get("rules", {}).get("rules", []))))
st, r = call("POST", "/api/rules/dryrun", {})
check("rules-dryrun", st == 200 and r.get("ok"), str(r.get("affected")))
st, r = call("POST", "/api/rules/apply", {})
check("rules-apply-job", st == 200 and r.get("job", {}).get("status") == "running", str(r)[:120])
if st == 200:
    jid = r["job"]["id"]
    for _ in range(40):
        st2, jr = call("GET", f"/api/jobs/{jid}")
        if jr.get("job", {}).get("status") != "running":
            break
        time.sleep(0.25)
    check("rules-apply-done", jr.get("job", {}).get("status") == "done", str(jr.get("job", {}).get("status")))

st, r = call("POST", "/api/duplicates/scan")
check("dups-scan", st == 200 and r.get("ok") and "groups" in r, f"groups={len(r.get('groups', []))}")
st, r = call("GET", "/api/health")
check("health", st == 200 and len(r.get("sections", [])) >= 13, f"sections={len(r.get('sections', []))}")

st, r = call("GET", "/api/backups")
check("backups-list", st == 200 and r.get("ok"), f"n={len(r.get('items', []))}")
st, r = call("POST", "/api/backups", {"label": "e2e"})
check("backup-create", st == 200 and r.get("item", {}).get("name", "").endswith(".json.gz"), str(r)[:120])
bname = r.get("item", {}).get("name")

st, r = call("POST", "/api/rename/preview", {"ids": []})
check("rename-preview", st == 200 and r.get("ok"), f"items={r.get('total')} ok={r.get('ok_count')}")

st, r = call("POST", "/api/videos/batch", {"ids": [fid], "action": "watchLater"})
check("batch-watchLater", st == 200 and r.get("affected") == 1, str(r))
st, s = call("GET", "/api/state")
check("state-later-count", s.get("later_count") == 1, str(s.get("later_count")))

st, r = call("POST", f"/api/videos/{fid}/rename", {"name": "流萤 改名测试"})
check("rename", st == 200 and r.get("item", {}).get("name") == "流萤 改名测试.mp4", str(r)[:160])
new_id = r.get("item", {}).get("id")
if st == 200:
    np = r.get("item", {}).get("path", "")
    print("DEBUG new_path=", repr(np), "exists=", os.path.exists(np), "folder_list=", os.listdir(os.path.dirname(np)))
    check("rename-file-exists", os.path.exists(np), new_id)
    check("rename-keeps-tags", "测试标签" in r["item"].get("tags", []), str(r["item"].get("tags")))
    # 改回去，恢复后续测试环境
    st, r2 = call("POST", f"/api/videos/{new_id}/rename", {"name": items[0]["name"]})
    check("rename-back", st == 200 and r2.get("item", {}).get("id") == fid, str(r2)[:160])

# 仅从库中移除 + 恢复
st, r = call("POST", f"/api/videos/{fid}/delete", {"mode": "library"})
check("delete-library", st == 200 and r.get("deleted"), str(r))
st, s = call("GET", "/api/state")
check("state-after-delete", s.get("total") == 2 and s.get("ignored_count") == 1, f"total={s.get('total')} ignored={s.get('ignored_count')}")
st, r = call("GET", "/api/ignored")
check("ignored-list", st == 200 and r.get("total") == 1, str(r.get("total")))
st, r = call("POST", "/api/ignored/restore", {})
check("ignored-restore", st == 200 and r.get("restored") == 1, str(r))
deadline = time.time() + 30
while time.time() < deadline:
    st, s = call("GET", "/api/state")
    if s.get("total") == 3 and s.get("scanning") == 0:
        break
    time.sleep(0.4)
check("restore-rescan-total-3", s.get("total") == 3, f"total={s.get('total')} scanning={s.get('scanning')}")

st, r = call("GET", "/api/ids?pageSize=2&scope=page")
check("ids-page", st == 200 and r.get("total") == 2, str(r.get("total")))
st, r = call("GET", "/api/storage")
check("storage", st == 200 and r.get("totalCount") == 3 and r.get("totalBytes", 0) > 3000000, str(r)[:160])
st, r = call("GET", "/api/stats")
check("stats", st == 200 and r.get("ok") and r.get("total") == 3, str(r.get("total")))
st, r = call("GET", "/api/tags")
check("tags-list", st == 200 and r.get("ok"), str(len(r.get("tags", []))))
st, r = call("GET", "/api/authors")
check("authors", st == 200 and r.get("total", 0) >= 1, str(r.get("total")))
st, r = call("GET", f"/api/videos/{fid}/related")
check("related", st == 200 and r.get("ok"), str(len(r.get("groups", []))))
print("DEBUG fid=", repr(fid))
st, r = call("GET", f"/api/videos/{fid}/subs")
check("subs-list", st == 200 and r.get("ok"), str(r))
st, r, _h = call("GET", "/api/export", raw=True)
check("export-csv", st == 200 and "\ufeffid,name,title" in r.decode("utf-8"), str(len(r)))
st, r = call("GET", "/api/cache")
check("cache", st == 200 and r.get("ok"), str(r)[:80])
st, r = call("GET", "/api/jobs")
check("jobs-list", st == 200 and r.get("ok") and len(r.get("jobs", [])) >= 1, str(len(r.get("jobs", []))))
st, r = call("GET", "/api/marks")
check("marks", st == 200 and r.get("ok"), str(r))

print(f"\n==== RESULT: {ok} passed, {fail} failed ====")
sys.exit(0 if fail == 0 else 1)
