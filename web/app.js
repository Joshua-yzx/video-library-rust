/* 视频库 v2 前端逻辑（Go / Python 两版后端共用同一套界面与 API 契约） */
(function () {
  'use strict';

  const $ = (s, el) => (el || document).querySelector(s);
  const $$ = (s, el) => Array.from((el || document).querySelectorAll(s));

  const LABELS = {
    status: { unwatched: '未看', watching: '观看中', watched: '已打卡' },
    orient: { landscape: '横屏', portrait: '竖屏' },
    fps: { '60': '60fps', '30': '30fps', other: '其它帧率' },
    dur: { '<1': '<1 分钟', '1-3': '1–3 分钟', '3-5': '3–5 分钟', '>5': '>5 分钟' },
    size: { '<100': '<100 MB', '100-500': '100–500 MB', '500-1G': '0.5–1 GB', '1-2G': '1–2 GB', '>2G': '>2 GB' },
    play: { never: '从未播放', played: '播放过', half: '看到一半', many: '播放 ≥2 次' },
    added: { today: '今天', '7d': '近 7 天', '30d': '近 30 天', older: '更早' },
    last: { '7d': '近 7 天', '30d': '近 30 天', older: '更早', never: '从未播放' },
    codec: { hevc: 'H.265', h264: 'H.264', av1: 'AV1', vp9: 'VP9', other: '其它' },
    ext: { mp4: 'MP4', mkv: 'MKV', mov: 'MOV', avi: 'AVI', webm: 'WEBM', flv: 'FLV', m4v: 'M4V', wmv: 'WMV', ts: 'TS', m2ts: 'M2TS', mpg: 'MPG', mpeg: 'MPEG', '3gp': '3GP' },
  };
  const PARAM_MAP = [
    ['status', 'status'], ['role', 'roles'], ['author', 'authors'], ['month', 'months'], ['variant', 'variants'], ['vcode', 'vcodes'],
    ['quality', 'qualities'], ['orient', 'orients'], ['fps', 'fps'], ['codec', 'codecs'],
    ['ext', 'exts'], ['dur', 'durs'], ['size', 'sizes'], ['play', 'plays'], ['tag', 'tags'], ['flag', 'flags'],
    ['added', 'added'], ['last', 'last'], ['sub', 'subs'],
  ];
  const ARRAY_KEYS = ['status', 'roles', 'authors', 'months', 'variants', 'vcodes', 'qualities', 'orients', 'fps', 'codecs', 'exts', 'durs', 'sizes', 'plays', 'tags', 'flags', 'added', 'last', 'subs'];
  const SORT_DEFAULT_DIR = { role: 'asc', author: 'asc', title: 'asc', duration: 'desc', quality: 'desc', size: 'desc', added: 'desc', work_month: 'desc', last_played: 'desc', plays: 'desc', num: 'asc', name: 'asc' };
  const PAGE_SIZES = [24, 48, 96];
  const ROLE_STEP = 60, AUTHOR_STEP = 40, VCODE_STEP = 24;
  const CARD_APPEND_BATCH = 12; // 结果集整体换新后，每帧追加的卡片数（首帧固定只渲染 8 张首行）
  /* 合集侧栏：按名称前缀「｜」动态分组折叠（任何前缀都是一组，无前缀归入「其他」）；
     已知前缀优先排序，其余按合集数降序；分组可改名（批量改组内合集前缀，见 renameColGroup） */
  const COL_GROUP_ORDER = ['主题', '歌曲', '歌手', '角色', '里番', '同人3D'];
  const COL_OTHER_KEY = '__other', COL_OTHER_LABEL = '其他';
  const COL_GROUP_MAX = 20;
  const COL_PREVIEW = 12, COL_SEARCH_LIMIT = 30, COL_POP_LIMIT = 40;
  /* 侧栏文件夹树：每层先显示前 12 个子文件夹 + 「展开其余 N 个」，子文件夹搜索最多列 30 条 */
  const SUB_PREVIEW = 12, SUB_SEARCH_LIMIT = 30;
  const COL_OPEN_KEY = 'vl-col-open';
  function loadColOpen() {
    try { const o = JSON.parse(localStorage.getItem(COL_OPEN_KEY) || '{}'); return o && typeof o === 'object' && !Array.isArray(o) ? o : {}; } catch (e) { return {}; }
  }
  const svg = (d, size) => `<svg viewBox="0 0 24 24" width="${size || 14}" height="${size || 14}" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const ICON_FOLDER = svg('<path d="M3.2 7.2a2 2 0 0 1 2-2h3.9l2 2.1h7.7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2H5.2a2 2 0 0 1-2-2z"/>', 13);
  const ICON_PLAY = '<svg viewBox="0 0 24 24" width="11" height="11" aria-hidden="true"><path d="M8.2 5.4v13.2a.8.8 0 0 0 1.23.67l10.4-6.6a.8.8 0 0 0 0-1.34L9.43 4.73A.8.8 0 0 0 8.2 5.4z" fill="currentColor"/></svg>';
  const ICON_STAR = svg('<path d="M12 3.7l2.55 5.17 5.7.83-4.12 4.02.97 5.68L12 16.73 6.9 19.4l.97-5.68L3.75 9.7l5.7-.83z"/>');
  const ICON_STAR_ON = '<svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true"><path d="M12 3.7l2.55 5.17 5.7.83-4.12 4.02.97 5.68L12 16.73 6.9 19.4l.97-5.68L3.75 9.7l5.7-.83z" fill="currentColor" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/></svg>';
  const ICON_CHECK = svg('<path d="M5 12.6l4.4 4.4L19 6.9"/>');
  const ICON_UNDO = svg('<path d="M8.2 5.4L4.6 9l3.6 3.6"/><path d="M4.9 9H14a5 5 0 0 1 0 10h-3.2"/>');
  const ICON_INFO = svg('<circle cx="12" cy="12" r="8.6"/><path d="M12 11v5"/><circle cx="11.95" cy="7.75" r=".95" fill="currentColor" stroke="none"/>');
  const ICON_PENCIL = svg('<path d="M4.2 19.8h4L19.3 8.7l-4-4L4.2 15.8v4z"/><path d="M13.4 6.6l4 4"/>', 12);

  function defaultFilters() {
    return { q: '', status: [], fav: false, roles: [], authors: [], months: [], variants: [], vcodes: [], qualities: [], orients: [], fps: [], codecs: [], exts: [], durs: [], sizes: [], plays: [], tags: [], tagMode: 'all', flags: [], root: '', subs: [], collection: '', added: [], last: [], untagged: false, hasMarks: false, later: false, rating: 0, hasNote: false, qualityMismatch: false, probeFailed: false, noThumb: false, noCollection: false, ads: false, lowRes: false, h264_4k: false, authorMissing: false };
  }

  /* 默认播放方式：page=页面内播放器 / mpv=mpv 独立窗口；记忆偏好（侧栏「默认播放」切换） */
  const PLAY_MODE_KEY = 'vl-playmode';
  function loadPlayMode() { try { return localStorage.getItem(PLAY_MODE_KEY) === 'mpv' ? 'mpv' : 'page'; } catch (e) { return 'page'; } }
  function playModeTitle() { return S.playMode === 'mpv' ? '用 mpv 播放（独立窗口）' : '页面内播放'; }

  const S = {
    state: null, facets: null, items: [], total: 0, totalBytes: 0, page: 1, pages: 1, pageSize: 48,
    sort: 'role', dir: 'asc', filters: defaultFilters(),
    batch: false, selected: new Set(), detail: null,
    filtersOpen: window.innerWidth >= 1280,
    facetOpen: {}, roleQuery: '', authorQuery: '', roleLimit: ROLE_STEP, authorLimit: AUTHOR_STEP,
    vcodeQuery: '', vcodeLimit: VCODE_STEP,
    facetScroll: 0, roleScroll: 0, authorScroll: 0, vcodeScroll: 0,
    stateVersion: -1, stateKey: '', listVersion: -1, facetsKey: '', seq: 0, loadTimer: null, autoTimer: null, lastAutoAt: 0, loading: false, ctrl: null,
    hdrH: 0,
    cards: new Map(), gridToken: 0,
    tp: { ids: [], anchor: null, open: false, mode: 'add' }, cp: { ids: [], anchor: null, open: false }, browse: null,
    player: { ids: [], idx: -1, id: null, item: null, pollTimer: null, token: 0, ended: false },
    playMode: loadPlayMode(),
    colOpen: loadColOpen(), colAutoId: '', colQuery: '', colPopQuery: '', colPick: { group: '', q: '' },
    subOpen: {}, subMore: {}, subQuery: '', subQueryRoot: null, subFocus: null,
  };

  /* ================= 浏览器/手机返回手势：逐层关闭浮层，而不是退出网站 =================
     任意弹窗、详情、浮层（标签/合集选择）、筛选底部面板、侧栏抽屉打开时，在历史里压一条占位；
     返回手势/返回键命中占位时只关最上层浮层，不重载列表、不丢滚动位置、不离开本站。 */
  let overlayHistArmed = false;      // 当前有浮层打开且历史占位已压入
  let overlayHistSuppressUntil = 0;  // 此时间点之前到达的 popstate 是程序自己回收占位引起的，直接吞掉
  let overlayHistCleanTimer = 0;     // 浮层全关后延迟回收占位的定时器
  // ---- 弹窗打开期间的滚动位置记忆（安卓全屏/移动端 overflow:hidden 可能把页面滚动重置到顶部）----
  let overlayScrollY = null;
  // 最近一次「用户主动滚动」的时间：wheel / 触摸 / 键盘 / 指针按下（含拖滚动条）。
  // 程序自己触发的 window.scrollTo 不计入，用于区分「用户滚走了」和「渲染把滚动夹掉了」。
  let lastUserScrollAt = 0;
  ['wheel', 'touchstart', 'touchmove', 'keydown', 'pointerdown', 'mousedown'].forEach(ev => {
    window.addEventListener(ev, () => { lastUserScrollAt = Date.now(); }, { passive: true, capture: true });
  });
  function overlayRememberScroll() {
    if (overlayScrollY == null) overlayScrollY = Math.max(0, window.scrollY || window.pageYOffset || 0);
  }
  function overlayRestoreScroll() {
    if (overlayScrollY == null) return;
    const y = overlayScrollY; overlayScrollY = null;
    const ua = lastUserScrollAt;
    const apply = () => {
      if (lastUserScrollAt !== ua) return; // 期间用户自己滚过 / 操作过：不再强行拉回
      if (Math.abs((window.scrollY || 0) - y) > 1) { try { window.scrollTo(0, y); } catch (e) { /* ignore */ } }
    };
    apply();
    try { requestAnimationFrame(apply); } catch (e) { /* ignore */ }
    setTimeout(apply, 100);
    setTimeout(apply, 280); // 兜底：安卓退出全屏 / 视口高度变化后的异步重排
  }
  function overlaySheetOpen() {
    return !!(S.filtersOpen && window.matchMedia('(max-width:1120px)').matches);
  }
  // 当前打开的所有浮层 → 按「最上层优先」给出关闭动作
  function overlayClosers() {
    const out = [];
    if (S.tp && S.tp.open) out.push(() => closeTagPop());
    if (S.cp && S.cp.open) out.push(() => closeColPop());
    const modals = $$('.modal.show');
    if (modals.length) out.push(() => closeModal(modals[modals.length - 1].id));
    if (overlaySheetOpen()) out.push(() => { S.filtersOpen = false; syncControls(); });
    const app = $('#app');
    if (app && app.classList.contains('mnav-open')) out.push(() => app.classList.remove('mnav-open'));
    return out;
  }
  // 浮层开/关后同步历史占位：只要有浮层开着就压一条（只压一条），全部关掉后延迟回收占位
  function syncOverlayHistory() {
    if (typeof S === 'undefined' || !S) return;
    const open = overlayClosers().length > 0;
    if (open) {
      if (overlayHistCleanTimer) { clearTimeout(overlayHistCleanTimer); overlayHistCleanTimer = 0; }
      if (!overlayHistArmed) {
        overlayHistArmed = true;
        try { history.pushState({ vlOverlay: 1 }, '', location.href); }
        catch (e) { overlayHistArmed = false; }
      }
      return;
    }
    if (!overlayHistArmed || overlayHistCleanTimer) return;
    // 浮层刚全部关闭：等一小会儿再回收占位。安卓全屏返回手势会先退出全屏（部分浏览器还会顺带做一次后退），
    // 等它处理完再看占位是否还在——若已被浏览器弹掉就直接收手，避免多退一步把列表退回顶部/离开当前筛选。
    overlayHistCleanTimer = setTimeout(() => {
      overlayHistCleanTimer = 0;
      if (!overlayHistArmed || overlayClosers().length) return;
      overlayHistArmed = false;
      const st = history.state;
      if (st && st.vlOverlay) {
        overlayHistSuppressUntil = Date.now() + 450; // 吞掉这次由我们触发的 popstate（及其余波），不重载列表、不跳回顶部
        try { history.back(); } catch (e) { /* ignore */ }
      }
    }, 140);
  }
  // 返回手势/返回键触发 popstate：命中占位就只关最上层浮层
  function onOverlayPopState() {
    if (Date.now() < overlayHistSuppressUntil) return true; // 自己回收占位引起的后退：只吞掉，不重载列表
    if (!overlayHistArmed) return false;
    overlayHistArmed = false;
    if (overlayHistCleanTimer) { clearTimeout(overlayHistCleanTimer); overlayHistCleanTimer = 0; }
    const closers = overlayClosers();
    if (!closers.length) return true; // 占位被弹掉但浮层已全关（例如程序刚关闭 + 浏览器联动后退）：只回收，不跳回顶部
    closers[0]();
    syncOverlayHistory(); // 还有叠着的浮层 → 再压一条，下次返回继续逐层关闭
    return true;
  }

  function esc(s) {
    return String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');
  }
  function fmtDur(sec) {
    sec = Math.max(0, Math.round(Number(sec) || 0));
    const h = Math.floor(sec / 3600), m = Math.floor(sec % 3600 / 60), s = sec % 60;
    return h > 0 ? h + ':' + String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0')
                 : m + ':' + String(s).padStart(2, '0');
  }
  function fmtMonth(m) {
    const p = String(m == null ? '' : m).split('-');
    return (p.length === 2 && p[0] && p[1]) ? (p[0] + '年' + parseInt(p[1], 10) + '月') : String(m || '');
  }
  function fmtSize(b) {
    b = Number(b) || 0;
    if (b <= 0) return '0 B';
    if (b >= 1099511627776) return (b / 1099511627776).toFixed(2) + ' TB';
    if (b >= 1073741824) return (b / 1073741824).toFixed(2) + ' GB';
    if (b >= 1048576) return (b / 1048576).toFixed(1) + ' MB';
    if (b >= 1024) return (b / 1024).toFixed(1) + ' KB';
    return Math.round(b) + ' B';
  }
  function fmtTime(ts) {
    if (!ts) return '—';
    const d = new Date(ts * 1000), p = n => String(n).padStart(2, '0');
    return d.getFullYear() + '-' + p(d.getMonth() + 1) + '-' + p(d.getDate()) + ' ' + p(d.getHours()) + ':' + p(d.getMinutes());
  }
  function toggleArr(arr, val) {
    const i = arr.indexOf(val);
    if (i >= 0) arr.splice(i, 1); else arr.push(val);
  }
  // 输入法组字（候选未上屏）期间不触发搜索/筛选/建议，compositionend 上屏后再处理一次
  function onImeInput(el, fn) {
    if (!el) return;
    let composing = false;
    el.addEventListener('compositionstart', () => { composing = true; });
    el.addEventListener('compositionend', () => { composing = false; fn(el.value); });
    el.addEventListener('input', e => {
      if (composing || e.isComposing) return;
      fn(el.value);
    });
  }
  // 键盘处理里跳过组字中的按键（Enter 选候选、Esc 取消候选时 keyCode 为 229）
  function isImeKey(e) { return e.isComposing || e.keyCode === 229; }

  let toastTimer = null;
  function toast(msg, isErr) {
    const el = $('#toast');
    el.textContent = msg;
    el.setAttribute('role', isErr ? 'alert' : 'status');
    el.setAttribute('aria-live', isErr ? 'assertive' : 'polite');
    el.className = 'toast show' + (isErr ? ' err' : '');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => { el.className = 'toast'; }, isErr ? 5000 : 2800);
  }

  async function api(url, opts) {
    const init = Object.assign({ headers: {} }, opts || {});
    if (init.body && typeof init.body !== 'string') {
      init.headers['Content-Type'] = 'application/json';
      init.body = JSON.stringify(init.body);
    }
    const r = await fetch(url, init);
    let j = null;
    try { j = await r.json(); } catch (e) { j = null; }
    if (!r.ok || (j && j.ok === false)) throw new Error((j && j.error) || ('HTTP ' + r.status));
    return j;
  }

  /* ================= 筛选状态 / URL hash ================= */
  function buildParams(includeList) {
    const f = S.filters, p = new URLSearchParams();
    if (f.q.trim()) p.set('q', f.q.trim());
    PARAM_MAP.forEach(([pk, key]) => { (f[key] || []).forEach(v => p.append(pk, v)); });
    if (f.fav) p.set('fav', '1');
    if (f.untagged) p.set('untagged', '1');
    if (f.hasMarks) p.set('hasMarks', '1');
    if (f.later) p.set('later', '1');
    if (f.rating > 0) p.set('rating', String(f.rating));
    if (f.hasNote) p.set('hasNote', '1');
    if (f.qualityMismatch) p.set('qualityMismatch', '1');
    if (f.probeFailed) p.set('probeFailed', '1');
    if (f.noThumb) p.set('noThumb', '1');
    if (f.noCollection) p.set('noCollection', '1');
    if (f.ads) p.set('ads', '1');
    if (f.lowRes) p.set('lowRes', '1');
    if (f.h264_4k) p.set('h264_4k', '1');
    if (f.authorMissing) p.set('authorMissing', '1');
    if (f.root) p.set('root', f.root);
    if (f.collection) p.set('collection', f.collection);
    if (f.tags.length) p.set('tagMode', f.tagMode);
    if (includeList) {
      p.set('sort', S.sort); p.set('dir', S.dir); p.set('page', S.page); p.set('pageSize', S.pageSize);
    }
    return p;
  }

  function parseParams(qs) {
    const f = defaultFilters();
    f.q = qs.get('q') || '';
    PARAM_MAP.forEach(([pk, key]) => { f[key] = qs.getAll(pk).map(x => x.trim()).filter(Boolean); });
    f.fav = qs.get('fav') === '1';
    f.untagged = qs.get('untagged') === '1';
    f.hasMarks = qs.get('hasMarks') === '1';
    f.later = qs.get('later') === '1';
    f.rating = parseInt(qs.get('rating') || '0', 10) || 0;
    f.hasNote = qs.get('hasNote') === '1';
    f.qualityMismatch = qs.get('qualityMismatch') === '1';
    f.probeFailed = qs.get('probeFailed') === '1';
    f.noThumb = qs.get('noThumb') === '1';
    f.noCollection = qs.get('noCollection') === '1';
    f.ads = qs.get('ads') === '1';
    f.lowRes = qs.get('lowRes') === '1';
    f.h264_4k = qs.get('h264_4k') === '1';
    f.authorMissing = qs.get('authorMissing') === '1';
    f.root = qs.get('root') || '';
    f.collection = qs.get('collection') || '';
    f.tagMode = qs.get('tagMode') === 'any' ? 'any' : 'all';
    S.filters = f;
    const sort = qs.get('sort');
    S.sort = (sort && sort in SORT_DEFAULT_DIR) ? sort : 'role';
    S.dir = qs.get('dir') === 'desc' ? 'desc' : 'asc';
    S.page = Math.max(1, parseInt(qs.get('page') || '1', 10) || 1);
    const ps = parseInt(qs.get('pageSize') || '48', 10);
    S.pageSize = PAGE_SIZES.includes(ps) ? ps : 48;
  }

  function syncHash(push) {
    const str = buildParams(true).toString();
    const url = location.pathname + location.search + (str ? '#' + str : '');
    // replace 时保留当前 history.state（vlOverlay 等标记），不能写成 null：否则浮层占位标记被清掉，
    // 之后回收占位时的 history.back() 会命中别的历史项触发 loadFromHash → 列表重载并跳回顶部。
    if (push) history.pushState(null, '', url); else history.replaceState(history.state, '', url);
  }

  function loadFromHash() {
    // 浏览器返回/前进命中历史项时：只有 hash 对应的筛选/排序/页码确实与当前不同才重载；
    // 相同则不重载、也不回顶（把当前浏览位置原样留住）。
    const prev = buildParams(true).toString();
    parseParams(new URLSearchParams(location.hash.replace(/^#/, '')));
    syncControls();
    if (buildParams(true).toString() === prev) return;
    scrollGridTop(true);
    loadVideos(true);
  }

  function syncControls() {
    const f = S.filters;
    const q = $('#q');
    if (document.activeElement !== q) q.value = f.q;
    $('#sortSel').value = S.sort;
    $('#pageSizeSel').value = String(S.pageSize);
    $('#btnDir').textContent = S.dir === 'desc' ? '↓' : '↑';
    $('#btnDir').title = S.dir === 'desc' ? '当前降序，点击切换升序' : '当前升序，点击切换降序';
    $('#btnBatch').classList.toggle('on', S.batch);
    $('#app').classList.toggle('filters-open', S.filtersOpen);
    renderFilterCount();
    syncActiveNav(); // 侧栏高亮统一跟状态走（历史返回/改 hash 后也能立刻对齐）
    syncOverlayHistory();
  }

  function activeFilterCount() {
    const f = S.filters;
    let n = f.q.trim() ? 1 : 0;
    ARRAY_KEYS.forEach(k => { n += (f[k] || []).length; });
    if (f.fav) n++;
    if (f.untagged) n++;
    if (f.hasMarks) n++;
    if (f.later) n++;
    if (f.rating > 0) n++;
    ['hasNote','qualityMismatch','probeFailed','noThumb','noCollection','ads','lowRes','h264_4k','authorMissing'].forEach(k => { if (f[k]) n++; });
    return n;
  }
  function renderFilterCount() {
    const n = activeFilterCount(), el = $('#filterCount');
    el.textContent = n;
    el.classList.toggle('zero', n === 0);
  }

  // 点击后立即给出视觉反馈（高亮/箭头/已选条件条），不等接口返回，响应感更快
  function syncActiveNav() {
    const preset = navPreset();
    $$('#nav .navi').forEach(b => b.classList.toggle('on', b.dataset.preset === preset));
    const qu = $('#quickUntagged'), qm = $('#quickMarks');
    if (qu) qu.classList.toggle('on', !!S.filters.untagged);
    if (qm) qm.classList.toggle('on', !!S.filters.hasMarks);
  }

  function applyFiltersChange() {
    S.page = 1;
    scrollGridTop(true);
    syncHash(false);
    syncActiveNav();
    syncControls();
    renderFilterbar();
    loadVideos(true);
    renderColList();
  }

  function clearFilters() {
    S.filters = defaultFilters();
    clearTimeout(qTimer); qInput.value = '';
    applyFiltersChange();
  }

  async function saveSmartView() {
    const q = buildParams(true).toString();
    const name = window.prompt('给当前筛选条件起个名字（保存为智能视图）：', '');
    if (name == null || !name.trim()) return;
    try {
      await api('/api/smartviews', { method: 'POST', body: { name: name.trim(), query: q } });
      toast('已保存智能视图：' + name.trim());
      refreshState();
    } catch (e) { toast('保存失败：' + e.message, true); }
  }

  /* ================= 加载列表 ================= */
  function renderSkeleton() {
    $('#empty').style.display = 'none';
    const grid = $('#grid');
    grid.style.display = 'grid';
    S.cards.clear();
    grid.innerHTML = Array(12).fill('<div class="skel"></div>').join('');
  }

  async function loadVideos(showSkeleton, light, silent) {
    const mySeq = ++S.seq;
    // 静默同步（后台轮询发现数据版本变了之后的刷新）：记下刷新前的滚动位置，
    // 渲染把滚动夹掉时原样恢复，用户正在浏览的位置不会莫名其妙跳回顶部。
    const yBefore = silent ? Math.max(0, window.scrollY || 0) : 0;
    const userAt = lastUserScrollAt;
    // 仅在首屏/空结果时展示骨架；已有卡片时保留旧内容 + 顶部细进度条，避免每次点击闪白
    if (showSkeleton && !S.items.length) renderSkeleton();
    if (S.ctrl) { try { S.ctrl.abort(); } catch (e) { /* ignore */ } }
    const ctrl = ('AbortController' in window) ? new AbortController() : null;
    S.ctrl = ctrl;
    setLoading(true);
    let res;
    try {
      res = await api('/api/videos?' + buildParams(true).toString(), ctrl ? { signal: ctrl.signal } : null);
    } catch (e) {
      if (e && e.name === 'AbortError') return;
      if (mySeq === S.seq) { setLoading(false); toast('加载失败：' + e.message, true); }
      return;
    }
    if (mySeq !== S.seq) return;
    setLoading(false);
    const pageChanged = res.page !== S.page;
    S.total = res.total; S.totalBytes = res.totalBytes || 0; S.page = res.page; S.pages = res.pages; S.pageSize = res.pageSize;
    S.items = res.items || [];
    S.facets = res.facets;
    S.listVersion = S.stateVersion;
    S.lastAutoAt = Date.now();
    if (light) renderListOnly();
    else if (silent) {
      // 只同步列表区（卡片原地对齐 + 页码 + 计数），不重建条件条 / 目录树；
      // 筛选面板仅在其分面数据（各项计数/可选项）真的变了才重建，避免每次静默同步都整块重绘。
      renderListOnly();
      renderQuickCounts();
      renderFilterCount();
      if (facetsSig(res.facets) !== S.facetsKey) renderFacet();
      keepScrollAfterRefresh(yBefore, userAt);
    } else renderAll();
    if (pageChanged) syncHash(false);
  }

  function facetsSig(fa) {
    try { return fa ? JSON.stringify(fa) : ''; } catch (e) { return ''; }
  }

  // 静默重建后兜底：如果用户在这期间没有动过滚动，而 scrollY 被渲染夹小了（文档瞬间变矮/布局重排），
  // 把它放回原处（文档确实变矮时最多回到新的可滚动上限）。
  function keepScrollAfterRefresh(y, userAt) {
    if (!y) return;
    const guard = () => {
      if (lastUserScrollAt !== userAt) return; // 用户自己滚动过 → 尊重用户
      const cur = window.scrollY || 0;
      if (cur >= y - 2) return;
      const maxY = Math.max(0, document.documentElement.scrollHeight - window.innerHeight);
      const target = Math.min(y, maxY);
      if (target > cur + 2) { try { window.scrollTo(0, target); } catch (e) { /* ignore */ } }
    };
    try { requestAnimationFrame(guard); } catch (e) { /* ignore */ }
    setTimeout(guard, 80);
    setTimeout(guard, 260);
  }

  // 仅列表变化（排序 / 翻页 / 每页条数）：筛选条件没变，分面与条件条内容不变，
  // 只需更新卡片区、页码与计数，跳过分面面板等整块重建，点击/翻页更快。
  function renderListOnly() {
    renderCards();
    renderPager();
    renderBatchBar();
    renderCountText();
    syncControls();
  }

  function viewChanged() {
    S.page = 1;
    scrollGridTop(true);
    syncHash(false);
    syncControls();
    loadVideos(true, true);
  }

  function renderAll() {
    renderCards();
    renderFacet();
    renderFilterbar();
    renderRootTree();
    renderPager();
    renderBatchBar();
    renderCountText();
    renderFilterCount();
    renderQuickCounts();
    syncControls();
  }

  function renderQuickCounts() {
    if (!S.facets) return;
    const u = $('#c-untagged'), m = $('#c-marks');
    if (u) u.textContent = S.facets.untagged != null ? S.facets.untagged : '0';
    if (m) m.textContent = S.facets.marks != null ? S.facets.marks : '0';
  }

  function renderCountText() {
    const el = $('#countText');
    const st = S.state;
    const libTxt = (st && st.total) ? '全库 ' + st.total + ' 部 · ' + fmtSize(st.total_bytes) : '';
    if (!S.total) {
      el.innerHTML = '共 <b>0</b> 部 · 占用 <b>0 B</b>' + (libTxt ? '（' + libTxt + '）' : '');
      return;
    }
    const from = (S.page - 1) * S.pageSize + 1, to = Math.min(S.total, S.page * S.pageSize);
    let h = '显示第 <b>' + from + '–' + to + '</b> 条 · 共 <b>' + S.total + '</b> 部 · 占用 <b>' + fmtSize(S.totalBytes) + '</b>';
    if (libTxt && st.total !== S.total) h += '（' + libTxt + '）';
    if (S.pages > 1) h += ' · 第 ' + S.page + ' / ' + S.pages + ' 页';
    el.innerHTML = h;
  }

  /* ================= 侧栏 ================= */
  function navPreset() {
    const f = S.filters;
    if (f.later && !f.status.length && !f.fav) return 'later';
    if (f.fav && !f.status.length && !f.later) return 'fav';
    if (!f.fav && !f.later && !f.untagged && !f.hasMarks && f.status.length === 1 && ['unwatched', 'watching', 'watched'].includes(f.status[0])) return f.status[0];
    if (!f.fav && !f.later && !f.status.length && !f.untagged && !f.hasMarks) return 'all';
    return '';
  }

  function setLoading(on) {
    S.loading = !!on;
    const app = $('#app'); if (app) app.classList.toggle('is-loading', !!on);
  }

  // 列表数据同步：列表版本（listVersion）落后于服务端版本时才刷新。
  // 扫描期间版本每 ~1 秒变化一次；轮询触发时主动限流（约 8 秒一次静默同步），
  // 并避开输入框/弹窗/正在加载，避免整页反复重建打断点击。
  function scheduleListSync(delay, forceReload) {
    clearTimeout(S.autoTimer);
    S.autoTimer = setTimeout(() => {
      if (!forceReload && S.stateVersion === S.listVersion) return;
      if (S.loading) { scheduleListSync(350, forceReload); return; }
      const ae = document.activeElement;
      if (ae && ['INPUT', 'TEXTAREA', 'SELECT'].includes(ae.tagName)) { scheduleListSync(1200, forceReload); return; }
      if ($$('.modal.show').length || S.tp.open || S.cp.open) { scheduleListSync(1500, forceReload); return; }
      loadVideos(false, false, !forceReload); // 静默同步：只原地更新卡片，不重建筛选面板，也不丢滚动位置
    }, delay);
  }

  async function refreshState(force, isPoll) {
    let st;
    try {
      st = await api('/api/state');
    } catch (e) {
      $('#scanText').textContent = '本地服务未连接';
      $('#scanText').className = 'scan-text';
      return;
    }
    // 状态内容完全一致（2 秒轮询大多数时候如此）→ 不重写侧栏/合集列表等 DOM，避免打断悬停、点击与滚动锚定
    let key = '';
    try { key = JSON.stringify(st); } catch (e) { key = ''; }
    const same = key && key === S.stateKey;
    if (!same) {
      S.stateKey = key;
      S.state = st;
      renderSidebar();
      renderScanText();
    }
    const changed = st.version !== S.stateVersion;
    if (isPoll) {
      // 轮询：8 秒限流窗口内的版本变化先「挂起」——不提前写回 S.stateVersion，
      // 下次轮询仍判定为 changed 再试，否则这一跳版本就永远不触发列表同步（列表会一直显示旧数据）。
      if (!changed) return;
      if (S.loading) { S.stateVersion = st.version; return; }
      if (S.listVersion === st.version) { S.stateVersion = st.version; return; }
      if (Date.now() - S.lastAutoAt < 8000) return;
      S.stateVersion = st.version;
      scheduleListSync(700, false);
    } else {
      S.stateVersion = st.version;
      if (!changed && !force) return;
      scheduleListSync(120, !!force);
    }
  }

  function renderSidebar() {
    const st = S.state; if (!st) return;
    const c = st.counts || {};
    $('#c-all').textContent = c.all || 0;
    $('#c-fav').textContent = c.fav || 0;
    const cl = $('#c-later'); if (cl) cl.textContent = c.later || 0;
    $('#c-unwatched').textContent = c.unwatched || 0;
    $('#c-watching').textContent = c.watching || 0;
    $('#c-watched').textContent = c.watched || 0;
    const preset = navPreset();
    $$('#nav .navi').forEach(b => b.classList.toggle('on', b.dataset.preset === preset));
    $('#quickUntagged').classList.toggle('on', !!S.filters.untagged);
    $('#quickMarks').classList.toggle('on', !!S.filters.hasMarks);
    if (S.facets) {
      $('#c-untagged').textContent = S.facets.untagged != null ? S.facets.untagged : '0';
      $('#c-marks').textContent = S.facets.marks != null ? S.facets.marks : '0';
    }
    $('#mpvDot').className = 'dot' + (st.mpv ? ' ok' : '');
    $('#ffDot').className = 'dot' + (st.ffprobe ? ' ok' : '');
    $('#mpvText').textContent = st.mpv ? 'mpv 已就绪（内置解码）' : '未检测到 mpv';
    $('#ffText').textContent = st.ffprobe ? 'ffprobe 已就绪' : '未检测到 ffprobe';
    const ignEl = $('#c-ignored'); if (ignEl) ignEl.textContent = st.ignored_count || 0;
    renderSideLists();
  }

  function renderSideLists() {
    const st = S.state; if (!st) return;
    const views = st.smart_views || [];
    const vl = $('#viewList');
    if (!views.length) vl.innerHTML = '<div class="root-empty">暂无。设置好筛选条件后，点条件条上的「另存为智能视图」</div>';
    else vl.innerHTML = views.map(v => `<div class="root-item" data-view-id="${esc(v.id)}" title="点击应用此智能视图：${esc(v.name)}"><span class="rname"><i class="ric">◈</i>${esc(v.name)}</span><button class="rdel" data-delview="${esc(v.id)}" title="删除智能视图">✕</button></div>`).join('');
    renderColList();
  }

  /* ================= 合集侧栏：分组折叠 / 重命名 / 搜索 / 选择器 ================= */
  function colSplit(name) { const s = String(name || ''); const i = s.indexOf('｜'); return i > 0 ? [s.slice(0, i), s.slice(i + 1)] : ['', s]; }
  function colGroupKey(name) { return colSplit(name)[0] || COL_OTHER_KEY; }
  function colGroupLabel(key) { return key === COL_OTHER_KEY ? COL_OTHER_LABEL : key; }
  function colShort(name) { const parts = colSplit(name); return parts[1] || parts[0]; }
  function colGroupsOf(cols) {
    const map = new Map();
    (cols || []).forEach(c => { const k = colGroupKey(c.name); if (!map.has(k)) map.set(k, []); map.get(k).push(c); });
    const out = [];
    map.forEach((items, name) => {
      items.sort((a, b) => (b.count || 0) - (a.count || 0) || String(colShort(a.name)).localeCompare(String(colShort(b.name)), 'zh'));
      out.push({ name: name, items: items });
    });
    const pin = k => { const i = COL_GROUP_ORDER.indexOf(k); return i < 0 ? COL_GROUP_ORDER.length : i; };
    out.sort((a, b) => {
      const ao = a.name === COL_OTHER_KEY, bo = b.name === COL_OTHER_KEY;
      if (ao !== bo) return ao ? 1 : -1;
      if (ao) return 0;
      const pa = pin(a.name), pb = pin(b.name);
      if (pa !== pb) return pa - pb;
      if (pa < COL_GROUP_ORDER.length) return 0;
      return (b.items.length - a.items.length) || String(a.name).localeCompare(String(b.name), 'zh');
    });
    return out;
  }
  function saveColOpen() { try { localStorage.setItem(COL_OPEN_KEY, JSON.stringify(S.colOpen)); } catch (e) { /* 隐私模式忽略 */ } }
  function toggleColGroup(g) {
    S.colOpen[g] = !S.colOpen[g]; saveColOpen(); renderColList();
    if (S.cp.open) renderColPopList();
  }
  function colGrpHeadHTML(key, count, open, cls) {
    const other = key === COL_OTHER_KEY, label = colGroupLabel(key);
    const tip = other ? '没有「｜」前缀的合集自动归入这里；重命名合集即可归组' : '点击折叠 / 展开；点右侧铅笔可重命名分组';
    const edit = other ? '' : `<button class="col-gedit" type="button" data-colgrpedit="${esc(key)}" title="重命名分组「${esc(label)}」" aria-label="重命名分组「${esc(label)}」">${ICON_PENCIL}</button>`;
    return `<button class="col-grp${cls ? ' ' + cls : ''}${other ? ' col-grp-other' : ''}${open ? ' open' : ''}" type="button" data-colgrp="${esc(key)}" aria-expanded="${open}" title="${tip}"><i class="col-chev" aria-hidden="true"></i><span class="col-gname">${esc(label)}</span><span class="col-gcount">${count}</span></button>${edit}`;
  }
  /* 重命名分组弹窗：校验 + 实时预览，保存时真实批量改写该组所有合集前缀；前后端同规则 */
  function colGrpLocalError(nn, cur) {
    if (!nn) return '请输入新的分组名称';
    if (nn.includes('｜') || nn.includes('|')) return '分组名称不能包含「｜」';
    if (Array.from(nn).length > COL_GROUP_MAX) return '分组名称最长 ' + COL_GROUP_MAX + ' 个字符';
    if (nn === cur) return '新名称与当前分组名相同';
    return '';
  }
  function colGrpSetError(msg) {
    const el = $('#colGrpErr'), row = $('#colGrpRow');
    if (el) { el.textContent = msg || ''; el.hidden = !msg; }
    if (row) row.classList.toggle('invalid', !!msg);
  }
  function colGrpSyncUI() {
    const E = S.colGrpEdit; if (!E) return;
    const inp = $('#colGrpInput');
    const raw = String(inp.value || '').replace(/\s+/g, ' ').trim();
    const prev = $('#colGrpPrev');
    if (prev) prev.textContent = (raw || '新名称') + '｜' + E.sample;
    const err = colGrpLocalError(raw, E.cur);
    colGrpSetError(err);
    const btn = $('#btnColGrpOk');
    if (btn) btn.disabled = !!err || !!E.busy;
  }
  function closeColGroupRename() {
    closeModal('modalColGroupRename');
    S.colGrpEdit = null;
  }
  function openColGroupRename(key) {
    if (key === COL_OTHER_KEY) { toast('「其他」是没有前缀「｜」的合集自动归入的分组，重命名合集即可归组', true); return; }
    const cols = (S.state && S.state.collections) || [];
    const grp = colGroupsOf(cols).find(x => x.name === key);
    if (!grp) { toast('分组不存在或该分组下暂无合集', true); return; }
    if (S.cp.open) closeColPop();
    const cur = colGroupLabel(key);
    const sample = colShort(grp.items[0].name);
    S.colGrpEdit = { key: key, cur: cur, count: grp.items.length, sample: sample, busy: false };
    $('#colGrpCur').textContent = cur;
    $('#colGrpCnt').textContent = '· ' + grp.items.length + ' 个合集';
    const inp = $('#colGrpInput');
    inp.value = cur;
    $('#colGrpPrev').textContent = cur + '｜' + sample;
    colGrpSetError('');
    const btn = $('#btnColGrpOk');
    btn.disabled = true;
    btn.textContent = '保存名称';
    openModal('modalColGroupRename');
    setTimeout(() => { inp.focus(); inp.select(); }, 30);
  }
  async function submitColGroupRename() {
    const E = S.colGrpEdit; if (!E || E.busy) return;
    const inp = $('#colGrpInput');
    const nn = String(inp.value || '').replace(/\s+/g, ' ').trim();
    const err = colGrpLocalError(nn, E.cur);
    if (err) { colGrpSetError(err); inp.focus(); return; }
    E.busy = true;
    const btn = $('#btnColGrpOk');
    btn.disabled = true;
    btn.textContent = '保存中…';
    colGrpSetError('');
    try {
      const res = await api('/api/collections/group-rename', { method: 'POST', body: { group: E.key, name: nn } });
      const key = E.key, cur = E.cur;
      if (Object.prototype.hasOwnProperty.call(S.colOpen, key)) { S.colOpen[nn] = S.colOpen[key]; delete S.colOpen[key]; saveColOpen(); }
      if (S.colPick.group === key) S.colPick.group = nn;
      closeColGroupRename();
      toast(`已将分组「${cur}」重命名为「${nn}」，同步更新 ${res.renamed} 个合集`);
      await refreshState(true);
      renderColPicker();
    } catch (e) {
      E.busy = false;
      btn.textContent = '保存名称';
      btn.disabled = false;
      colGrpSetError(e.message || '重命名失败');
      inp.focus();
    }
  }
  function colItemHTML(c, full) {
    const label = full ? c.name : colShort(c.name);
    const watched = c.watched || 0;
    const cnt = watched ? (watched + '/' + c.count) : c.count;
    return `<div class="root-item col-item${S.filters.collection === c.id ? ' on' : ''}" data-col-id="${esc(c.id)}" title="合集：${esc(c.name)}${c.count ? ' · 已看 ' + watched + ' / ' + c.count : ''}"><span class="rname"><i class="ric">▤</i>${esc(label)}</span><span class="rcount">${cnt}</span><button class="rdel" data-delcol="${esc(c.id)}" title="删除合集（不删除视频）">✕</button></div>`;
  }
  function renderColList() {
    const cl = $('#colList'); if (!cl) return;
    const cols = (S.state && S.state.collections) || [];
    const allBtn = $('#btnAllCols');
    if (allBtn) { allBtn.hidden = !cols.length; allBtn.textContent = cols.length ? '全部 ' + cols.length : '全部'; }
    if (!cols.length) { cl.innerHTML = '<div class="root-empty">暂无。在详情或批量栏点「＋ 合集」创建</div>'; return; }
    const q = (S.colQuery || '').trim().toLowerCase();
    if (q) {
      const hits = cols.filter(c => String(c.name).toLowerCase().includes(q));
      const shown = hits.slice(0, COL_SEARCH_LIMIT);
      cl.innerHTML = shown.length
        ? shown.map(c => colItemHTML(c, true)).join('') + (hits.length > shown.length ? `<div class="col-hint">匹配 ${hits.length} 个，仅显示前 ${shown.length} 个，再输入几个字缩小范围</div>` : '')
        : '<div class="root-empty">没有匹配的合集</div>';
      return;
    }
    const active = cols.find(c => c.id === S.filters.collection) || null;
    if (active) {
      const ag = colGroupKey(active.name);
      if (S.colAutoId !== active.id) {
        S.colAutoId = active.id;
        if (!S.colOpen[ag]) { S.colOpen[ag] = true; saveColOpen(); }
      }
    } else if (S.colAutoId) S.colAutoId = '';
    cl.innerHTML = colGroupsOf(cols).map(g => {
      const open = !!S.colOpen[g.name];
      let inner = '';
      if (open) {
        let shown = g.items.slice(0, COL_PREVIEW);
        if (active && colGroupKey(active.name) === g.name && !shown.some(x => x.id === active.id)) shown = shown.concat(active);
        inner = shown.map(c => colItemHTML(c, false)).join('');
        if (g.items.length > shown.length) inner += `<button class="col-more" type="button" data-colmore="${esc(g.name)}">查看全部 ${g.items.length} 个${esc(colGroupLabel(g.name))} →</button>`;
      }
      return `<div class="col-grp-wrap">${colGrpHeadHTML(g.name, g.items.length, open)}${inner ? `<div class="col-gitems">${inner}</div>` : ''}</div>`;
    }).join('');
  }
  function renderColPicker() {
    const list = $('#colPickList'); if (!list) return;
    const cols = (S.state && S.state.collections) || [];
    const g = S.colPick.group;
    const q = (S.colPick.q || '').trim().toLowerCase();
    const grp = g ? colGroupsOf(cols).find(x => x.name === g) : null;
    let items;
    if (g) items = grp ? grp.items.slice() : [];
    else items = cols.slice().sort((a, b) => (b.count || 0) - (a.count || 0) || String(a.name).localeCompare(String(b.name), 'zh'));
    if (q) items = items.filter(c => String(c.name).toLowerCase().includes(q));
    $('#colPickTitle').textContent = g ? `${colGroupLabel(g)} · 共 ${grp ? grp.items.length : 0} 个合集` : `全部合集 · 共 ${cols.length} 个`;
    const pinp = $('#colPickSearch');
    if (pinp) pinp.placeholder = g ? `在「${colGroupLabel(g)}」中搜索…` : '搜索全部合集…';
    const rb = $('#btnRenameColGrp');
    if (rb) { const can = !!g && g !== COL_OTHER_KEY && !!grp; rb.hidden = !can; rb.title = can ? `重命名分组「${colGroupLabel(g)}」` : ''; }
    list.innerHTML = items.length
      ? items.map(c => `<button type="button" class="colpick-item${S.filters.collection === c.id ? ' on' : ''}" data-pickcol="${esc(c.id)}" title="${esc(c.name)}"><span class="cp-name">${esc(c.name)}</span><span class="cp-count">${c.count}</span></button>`).join('')
      : '<div class="colpick-empty">没有匹配的合集</div>';
  }

  function renderScanText() {
    const st = S.state; if (!st) return;
    const el = $('#scanText');
    if (st.scanning > 0) { el.textContent = '正在扫描 ' + st.scanning + ' 个路径…'; el.className = 'scan-text working'; }
    else if (st.thumbs_pending > 0) { el.textContent = '缩略图生成中 × ' + st.thumbs_pending; el.className = 'scan-text working'; }
    else { el.textContent = ''; el.className = 'scan-text'; }
  }

  function currentRoots() {
    if (S.facets && S.facets.roots) return S.facets.roots;
    if (S.state && S.state.roots) return S.state.roots.map(r => Object.assign({ dirs: [] }, r));
    return [];
  }

  /* ================= 侧栏文件夹：折叠目录树 + 子树筛选 ================= */
  // 后端 facets.roots[].dirs 每项是「直属含视频的目录」的完整相对路径（F:\ 根下多达 1001 项）；
  // 平铺显示会把侧栏撑到几千像素且路径被截断。这里按 \ 拆成目录树：逐层折叠、每层最多先显示 12 个，
  // 点击目录名筛选整棵子树（含其所有子目录），点箭头只展开 / 折叠不筛选。
  function subNodeKey(rid, path) { return rid + '|' + (path || ''); } // Windows 目录名不含 |；不能用 NUL（HTML 属性会把它替换成 U+FFFD）

  // count = 整棵子树的视频数（含子目录）；own = 直属该目录的视频数（用于判断能否压缩中间层）。
  function buildSubTree(dirs) {
    const mk = (name, path) => ({ name: name, path: path, count: 0, own: 0, children: [], map: new Map() });
    const root = mk('', '');
    (dirs || []).forEach(d => {
      const cnt = Number(d && d.count) || 0;
      const parts = String((d && d.name) || '').split(/[\\/]+/).filter(Boolean);
      root.count += cnt;
      let node = root, path = '';
      parts.forEach(seg => {
        path = path ? path + '\\' + seg : seg;
        let ch = node.map.get(seg);
        if (!ch) { ch = mk(seg, path); node.map.set(seg, ch); node.children.push(ch); }
        ch.count += cnt;
        node = ch;
      });
      if (parts.length) node.own += cnt; else root.own += cnt;
    });
    const sortRec = n => {
      n.map = null;
      n.children.sort((a, b) => (b.count - a.count) || String(a.name).localeCompare(String(b.name), 'zh'));
      n.children.forEach(sortRec);
    };
    sortRec(root);
    return root;
  }

  // 单链压缩：没有直属视频且只有一个子目录的中间层并进下一层（筛父目录与筛子目录结果完全相同）；
  // 合并后的显示标签用「父\子」拼接避免同名子目录混淆，筛选路径仍用合并后最深的完整路径。
  function subCollapse(n) {
    let cur = n, label = n.name;
    while (cur.own === 0 && cur.children.length === 1) { cur = cur.children[0]; label += '\\' + cur.name; }
    return { name: cur.name, label: label, path: cur.path, count: cur.count, own: cur.own, children: cur.children };
  }

  // 选中的目录自动展开其所有祖先（保证高亮项与下级可见）；用户手动折叠后以 S.subOpen 的显式状态为准。
  function subAutoOpen(rid, subs) {
    const set = new Set();
    (subs || []).forEach(s => {
      const parts = String(s || '').split(/[\\/]+/).filter(Boolean);
      let p = '';
      parts.forEach(seg => { p = p ? p + '\\' + seg : seg; set.add(subNodeKey(rid, p)); });
    });
    return set;
  }

  // 子目录多选：再点已选项 = 取消；新选某目录时移除被它覆盖的子目录项与覆盖它的祖先项
  //（选中父目录后再点子目录 = 向下细化；点击其它目录 = 追加 OR）。
  function subSelectToggle(subs, path) {
    const i = subs.indexOf(path);
    if (i >= 0) { subs.splice(i, 1); return false; }
    for (let j = subs.length - 1; j >= 0; j--) {
      const s = subs[j];
      if (s && (s.indexOf(path + '\\') === 0 || path.indexOf(s + '\\') === 0)) subs.splice(j, 1);
    }
    subs.push(path);
    return true;
  }

  function subKidsHTML(rid, parent, auto) {
    const base = subCollapse(parent);
    const key = subNodeKey(rid, base.path);
    const kids = base.children.map(subCollapse);
    if (!kids.length) return '';
    const showAll = !!S.subMore[key];
    const list = showAll ? kids : kids.slice(0, SUB_PREVIEW);
    const subs = S.filters.subs;
    const rows = list.map(n => {
      const nk = subNodeKey(rid, n.path);
      const hasKids = n.children.length > 0;
      const ov = S.subOpen[nk];
      const isOpen = ov !== undefined ? !!ov : auto.has(nk);
      const sel = subs.includes(n.path);
      const tip = n.path + '（' + n.count + ' 部' + (hasKids ? '，含子文件夹' : '') + '；点击筛选 / 再点取消）';
      const tw = hasKids
        ? `<button class="ttw${isOpen ? ' open' : ''}" type="button" data-ttw="${esc(nk)}" aria-expanded="${isOpen}" aria-label="${isOpen ? '折叠' : '展开'}「${esc(n.label)}」的子文件夹" title="${isOpen ? '折叠' : '展开'}子文件夹"><i class="col-chev"></i></button>`
        : '<span class="ttw leaf" aria-hidden="true"></span>';
      const row = `<div class="tnode">${tw}<button class="subdir${sel ? ' on' : ''}" type="button" data-sub="${esc(n.path)}" title="${esc(tip)}" aria-pressed="${sel}"><span>${esc(n.label)}</span><i>${n.count}</i></button></div>`;
      return row + (hasKids && isOpen ? `<div class="subdirs tkids">${subKidsHTML(rid, n, auto)}</div>` : '');
    }).join('');
    const more = (!showAll && kids.length > list.length)
      ? `<button class="tmore" type="button" data-submore="${esc(key)}" title="显示这一层的全部 ${kids.length} 个子文件夹">展开其余 ${kids.length - list.length} 个子文件夹</button>` : '';
    return rows + more;
  }

  function subFlatCollect(n, out) {
    n.children.forEach(c => { out.push(c); subFlatCollect(c, out); });
    return out;
  }
  function subHiHTML(text, q) {
    const low = String(text).toLowerCase();
    let out = '', pos = 0, at = low.indexOf(q);
    if (at < 0) return esc(text);
    while (at >= 0) {
      out += esc(text.slice(pos, at)) + '<mark class="thl">' + esc(text.slice(at, at + q.length)) + '</mark>';
      pos = at + q.length; at = low.indexOf(q, pos);
    }
    return out + esc(text.slice(pos));
  }
  function subSearchHTML(rid, tree, q, subs) {
    const hits = subFlatCollect(tree, []).filter(c => c.path.toLowerCase().includes(q))
      .sort((a, b) => (b.count - a.count) || String(a.path).localeCompare(String(b.path), 'zh'));
    const shown = hits.slice(0, SUB_SEARCH_LIMIT);
    const rows = shown.map(c => {
      const sel = subs.includes(c.path);
      return `<button class="subdir${sel ? ' on' : ''}" type="button" data-sub="${esc(c.path)}" title="${esc(c.path)}（${c.count} 部，含子文件夹；点击筛选 / 再点取消）" aria-pressed="${sel}"><span>${subHiHTML(c.path, q)}</span><i>${c.count}</i></button>`;
    }).join('');
    const hint = hits.length > shown.length ? `<div class="col-hint">匹配 ${hits.length} 个文件夹，仅显示前 ${shown.length} 个，再输入几个字缩小范围</div>` : '';
    const body = shown.length ? rows + hint : '<div class="root-empty">没有匹配的子文件夹</div>';
    return `<div class="subdirs subtree subsearch" data-subtree="${esc(rid)}">${body}</div>`;
  }

  function renderRootTree() {
    const roots = currentRoots();
    const el = $('#rootTree');
    const f = S.filters;
    const hasRoot = !!(f.root && roots.some(r => r.id === f.root));
    // 换 / 清根目录时清空子文件夹搜索词（搜索框在 #rootTree 之外，重绘目录树不会打断输入）
    if (S.subQueryRoot !== f.root) {
      S.subQueryRoot = f.root; S.subQuery = '';
      const inp = $('#subFilter'); if (inp) inp.value = '';
    }
    const wrap = $('#subSearchWrap'); if (wrap) wrap.hidden = !hasRoot;
    if (!roots.length) { el.innerHTML = '<div class="root-empty">还没有路径，点上方 ＋ 添加视频文件夹</div>'; return; }
    el.innerHTML = roots.map(r => {
      const on = f.root === r.id;
      let subs = '';
      if (on) {
        const tree = buildSubTree(r.dirs);
        const q = (S.subQuery || '').trim().toLowerCase();
        if (q) subs = subSearchHTML(r.id, tree, q, f.subs);
        else {
          const auto = subAutoOpen(r.id, f.subs);
          const inner = subKidsHTML(r.id, tree, auto);
          if (inner) subs = `<div class="subdirs subtree" data-subtree="${esc(r.id)}">${inner}</div>`;
        }
      }
      return `<div class="root-item ${on ? 'on' : ''}" data-root="${esc(r.id)}" title="${esc(r.path || r.name)}">
        <span class="rname">${esc(r.name)}</span><span class="rcount">${r.count}</span>
        <button class="rdel" data-delroot="${esc(r.id)}" title="移除该路径（不删除文件）">✕</button>
      </div>${subs}`;
    }).join('');
    // 重绘会把按钮换成新节点：键盘焦点回到刚操作的箭头 / 目录行，并保证它在侧栏可见
    if (S.subFocus) {
      const fc = S.subFocus; S.subFocus = null;
      const btns = el.querySelectorAll(fc.attr === 'ttw' ? '.ttw[data-ttw]' : '.subdir[data-sub]');
      for (const b of btns) {
        const v = fc.attr === 'ttw' ? b.dataset.ttw : b.dataset.sub;
        if (v === fc.val) {
          try { b.focus({ preventScroll: true }); } catch (e) { b.focus(); }
          if (b.scrollIntoView) { try { b.scrollIntoView({ block: 'nearest' }); } catch (e) { /* 忽略 */ } }
          break;
        }
      }
    }
  }

  /* ================= 分面筛选面板 ================= */
  function checkRow(group, value, label, count, active) {
    return `<label class="fcheck ${count === 0 && !active ? 'zero' : ''}" data-label="${esc(label)}"><input type="checkbox" data-facet="${group}" data-value="${esc(value)}" ${active ? 'checked' : ''}><span>${esc(label)}</span><span class="n">${count}</span></label>`;
  }
  function chipBtn(group, value, label, count, active) {
    return `<button class="fchip2 ${active ? 'on' : ''} ${count === 0 && !active ? 'zero' : ''}" data-facet="${group}" data-value="${esc(value)}">${esc(label)}<i>${count}</i></button>`;
  }
  const FACET_DEFAULT_OPEN = { status: true, role: true, author: true, work_month: true, variant: true, quality: true, tags: true };
  function fgroup(key, title, bodyHtml, activeCount, extra) {
    const stored = S.facetOpen[key];
    const open = activeCount > 0 ? true : (stored !== undefined ? stored : !!FACET_DEFAULT_OPEN[key]);
    return `<details class="fgroup ${activeCount > 0 ? 'has-active' : ''}" data-fg="${key}"${open ? ' open' : ''}>
      <summary class="fg-title"><span class="fg-name">${esc(title)}</span><span class="fg-right">${extra || ''}${activeCount > 0 ? `<i class="fg-n">${activeCount}</i>` : ''}</span></summary>
      <div class="fg-body">${bodyHtml}</div>
    </details>`;
  }
  function chipGroup(key, title, group, pairs, selected) {
    if (!pairs.length && !selected.length) return '';
    const activeCount = pairs.filter(p => selected.includes(p[0])).length;
    const html = pairs.map(([val, label, count]) => chipBtn(group, val, label, count, selected.includes(val))).join('');
    return fgroup(key, title, `<div class="fchips">${html}</div>`, activeCount);
  }

  // 角色/作者默认只挂载前 N 个（搜索时匹配全部），大幅减少筛选面板的 DOM 节点与布局耗时。
  function facetRows(list, selected, limit, query) {
    const q = (query || '').trim().toLowerCase();
    if (q) return { rows: list.filter(r => (r.name || '').toLowerCase().includes(q)), hidden: 0, total: list.length, more: false };
    const rows = [];
    let hidden = 0;
    list.forEach((r, i) => { if (i < limit || selected.includes(r.name)) rows.push(r); else hidden++; });
    return { rows, hidden, total: list.length, more: hidden > 0 };
  }

  function roleListHTML() {
    const fa = S.facets, f = S.filters;
    if (!fa || !fa.role) return '';
    const { rows, more, total, hidden } = facetRows(fa.role, f.roles, S.roleLimit, S.roleQuery);
    let h = rows.map(r => checkRow('role', r.name, r.name, r.count, f.roles.includes(r.name))).join('');
    if (more) h += `<button class="fmore" type="button" data-more="role">显示全部 ${total} 个角色<span>还有 ${hidden} 个</span></button>`;
    return h;
  }

  function authorListHTML() {
    const fa = S.facets, f = S.filters;
    if (!fa || !fa.author) return '';
    const { rows, more, total, hidden } = facetRows(fa.author, f.authors, S.authorLimit, S.authorQuery);
    let h = rows.map(a => checkRow('author', a.name, a.name, a.count, f.authors.includes(a.name))).join('');
    if (more) h += `<button class="fmore" type="button" data-more="author">显示全部 ${total} 个作者<span>还有 ${hidden} 个</span></button>`;
    return h;
  }

  function refreshRoleList() {
    const host = $('#froleList'); if (!host) return;
    host.innerHTML = roleListHTML();
    const none = $('#froleNone');
    if (none) none.hidden = !((S.roleQuery || '').trim() && !host.querySelector('.fcheck'));
  }

  function refreshAuthorList() {
    const host = $('#fauthorList'); if (!host) return;
    host.innerHTML = authorListHTML();
    const none = $('#fauthorNone');
    if (none) none.hidden = !((S.authorQuery || '').trim() && !host.querySelector('.fcheck'));
  }

  // 版本代码可能多达数百个：默认只渲染前 VCODE_STEP 个（已选项始终保留），其余靠输入搜索，
  // 避免每次筛选都把 700+ 个按钮（约 1400 个节点 / 60KB HTML）整块重建拖慢点击。
  function vcodeListHTML() {
    const fa = S.facets, f = S.filters;
    if (!fa || !fa.vcode) return '';
    const { rows, total } = facetRows(fa.vcode, f.vcodes, S.vcodeLimit, S.vcodeQuery);
    let h = rows.map(r => chipBtn('vcode', r.name, r.name, r.count, f.vcodes.includes(r.name))).join('');
    if (total > rows.length && !(S.vcodeQuery || '').trim()) h += `<span class="fempty">仅显示前 ${rows.length} 个，输入可搜索全部 ${total} 个</span>`;
    return h;
  }

  function refreshVcodeList() {
    const host = $('#fvcodeList'); if (!host) return;
    host.innerHTML = vcodeListHTML();
    const none = $('#fvcodeNone');
    if (none) none.hidden = !((S.vcodeQuery || '').trim() && !host.querySelector('.fchip2'));
  }

  function renderFacet() {
    const fa = S.facets, f = S.filters, panel = $('#facetPanel');
    if (!fa) { panel.innerHTML = ''; S.facetsKey = ''; return; }
    // 重建后恢复滚动位置与搜索框焦点：点击深处的筛选项不会跳回顶部。
    // 滚动位置来自 scroll 事件缓存：不在重建前读 scrollTop，避免在 renderCards 刚换完网格后
    // 触发整页同步重排（实测曾占点击主线程耗时的一半以上）。
    const prevPanelScroll = S.facetScroll;
    const prevRoleScroll = S.roleScroll;
    const prevAuthorScroll = S.authorScroll;
    const prevVcodeScroll = S.vcodeScroll;
    const ae = document.activeElement;
    const focusId = (ae && panel.contains(ae) && ae.id) ? ae.id : '';
    const selStart = (focusId && typeof ae.selectionStart === 'number') ? ae.selectionStart : null;

    let h = `<div class="facet-mhead"><span class="fm-title">筛选</span><button type="button" class="btn sm primary" id="facetDone">完成</button></div>`;
    h += `<div class="facet-head"><span class="facet-title">筛选条件</span><button class="linkbtn" id="facetClear">清空全部</button></div>`;

    let statusBody = ['unwatched', 'watching', 'watched'].map(k => checkRow('status', k, LABELS.status[k], (fa.status && fa.status[k]) || 0, f.status.includes(k))).join('')
      + checkRow('fav', '1', '仅收藏', (fa.fav && fa.fav['1']) || 0, f.fav);
    if (fa.marks > 0) {
      statusBody += `<div class="fg-extra"><button class="fchip2 ${f.hasMarks ? 'on' : ''}" data-facet="marks" data-value="1">仅看待归类<i>${fa.marks}</i></button><button class="linkbtn" id="openMarkMgr">管理</button></div>`;
    }
    h += fgroup('status', '观看状态', statusBody, f.status.length + (f.fav ? 1 : 0) + (f.hasMarks ? 1 : 0));

    if (fa.role && fa.role.length) {
      const roleBody = `<div class="frole-search"><input id="froleFilter" type="text" placeholder="查找角色…" autocomplete="off" value="${esc(S.roleQuery)}"></div>
        <div class="frole-list" id="froleList">${roleListHTML()}</div>
        <div class="fempty" id="froleNone" hidden>没有匹配的角色</div>`;
      h += fgroup('role', '角色', roleBody, f.roles.length, `<span class="fg-sub">${fa.role.length}</span>`);
    }

    if (fa.author && fa.author.length) {
      const authorBody = `<div class="fg-extra"><button class="linkbtn" id="openAuthorMgr" type="button" title="合并 / 改名 / 把目录名设为非作者，重算全库作者字段">管理作者</button></div>
        <div class="frole-search"><input id="fauthorFilter" type="text" placeholder="查找作者…" autocomplete="off" value="${esc(S.authorQuery)}"></div>
        <div class="frole-list fauthor-list" id="fauthorList">${authorListHTML()}</div>
        <div class="fempty" id="fauthorNone" hidden>没有匹配的作者</div>`;
      h += fgroup('author', '作者', authorBody, f.authors.length, `<span class="fg-sub">${fa.author.length}</span>`);
    }

    // 作品月份：作者时间轴，只在选了作者或已选月份时出现，避免全库 50 个月淹没筛选面板
    const wmList = fa.work_month || [];
    if (wmList.length && (f.authors.length > 0 || f.months.length > 0)) {
      h += chipGroup('work_month', '作品月份', 'month', wmList.map(x => [x.name, fmtMonth(x.name), x.count]), f.months);
    }

    h += chipGroup('variant', '版本', 'variant', (fa.variant || []).map(x => [x.name, x.name, x.count]), f.variants);
    h += chipGroup('quality', '画质', 'quality', (fa.quality || []).map(x => [x.name, x.name, x.count]), f.qualities);

    let tagModeHtml = '';
    if (f.tags.length > 1) {
      tagModeHtml = `<div class="fg-row"><span class="tagmode"><button data-tagmode="all" class="${f.tagMode === 'all' ? 'on' : ''}">全部满足</button><button data-tagmode="any" class="${f.tagMode === 'any' ? 'on' : ''}">任一满足</button></span></div>`;
    }
    let tagBody;
    if (fa.tags && fa.tags.length) {
      tagBody = fa.tags.map(t => chipBtn('tags', t.name, t.name, t.count, f.tags.includes(t.name))).join('') +
        `<button class="linkbtn" id="openTagMgr">管理标签</button>`;
    } else {
      tagBody = `<span class="fempty">还没有标签。点任意卡片上的「＋ 标签」即可添加，想加什么加什么。</span>`;
    }
    h += fgroup('tags', '我的标签', tagModeHtml + `<div class="fchips">${tagBody}</div>`, f.tags.length);

    if (fa.vcode && fa.vcode.length) {
      const vcodeBody = `<div class="frole-search"><input id="fvcodeFilter" type="text" placeholder="查找 ${fa.vcode.length} 个版本代码…" autocomplete="off" value="${esc(S.vcodeQuery)}"></div>
        <div class="fchips" id="fvcodeList">${vcodeListHTML()}</div>
        <div class="fempty" id="fvcodeNone" hidden>没有匹配的版本代码</div>`;
      h += fgroup('vcode', '版本代码', vcodeBody, f.vcodes.length, `<span class="fg-sub">${fa.vcode.length}</span>`);
    }
    h += chipGroup('orient', '画幅', 'orient', ['landscape', 'portrait'].map(k => [k, LABELS.orient[k], (fa.orient && fa.orient[k]) || 0]), f.orients);
    h += chipGroup('fps', '帧率', 'fps', ['60', '30', 'other'].map(k => [k, LABELS.fps[k], (fa.fps && fa.fps[k]) || 0]), f.fps);
    h += chipGroup('dur', '时长', 'dur', ['<1', '1-3', '3-5', '>5'].map(k => [k, LABELS.dur[k], (fa.dur && fa.dur[k]) || 0]), f.durs);
    h += chipGroup('size', '大小', 'size', ['<100', '100-500', '500-1G', '1-2G', '>2G'].map(k => [k, LABELS.size[k], (fa.size && fa.size[k]) || 0]), f.sizes);
    h += chipGroup('codec', '编码', 'codec', (fa.codec || []).map(x => [x.name, LABELS.codec[x.name] || x.name, x.count]), f.codecs);
    h += chipGroup('ext', '容器', 'ext', (fa.ext || []).map(x => [x.name, LABELS.ext[x.name] || x.name.toUpperCase(), x.count]), f.exts);
    h += chipGroup('play', '播放情况', 'play', ['never', 'played', 'half', 'many'].map(k => [k, LABELS.play[k], (fa.play && fa.play[k]) || 0]), f.plays);
    h += chipGroup('flag', '特殊标记', 'flag', (fa.flags || []).map(x => [x.name, x.name, x.count]), f.flags);
    h += chipGroup('added', '入库时间', 'added', ['today', '7d', '30d', 'older'].map(k => [k, LABELS.added[k], (fa.added && fa.added[k]) || 0]), f.added);
    h += chipGroup('last', '最近播放', 'last', ['7d', '30d', 'older', 'never'].map(k => [k, LABELS.last[k], (fa.last && fa.last[k]) || 0]), f.last);

    panel.innerHTML = h;
    panel.scrollTop = prevPanelScroll;
    const rl = $('#froleList'); if (rl) rl.scrollTop = prevRoleScroll;
    const al = $('#fauthorList'); if (al) al.scrollTop = prevAuthorScroll;
    const vl = $('#fvcodeList'); if (vl) vl.scrollTop = prevVcodeScroll;
    panel.querySelectorAll('details.fgroup').forEach(d => {
      d.addEventListener('toggle', () => { S.facetOpen[d.dataset.fg] = d.open; });
    });
    const rf = $('#froleFilter');
    if (rf) onImeInput(rf, v => { S.roleQuery = v; refreshRoleList(); });
    const af = $('#fauthorFilter');
    if (af) onImeInput(af, v => { S.authorQuery = v; refreshAuthorList(); });
    const vf = $('#fvcodeFilter');
    if (vf) onImeInput(vf, v => { S.vcodeQuery = v; refreshVcodeList(); });
    // 角色/作者/版本代码列表已随面板 HTML 渲染，这里只需补齐“搜索无结果”提示的显隐
    const rList = $('#froleList');
    if (rList) { const none = $('#froleNone'); if (none) none.hidden = !((S.roleQuery || '').trim() && !rList.querySelector('.fcheck')); }
    const aList = $('#fauthorList');
    if (aList) { const none = $('#fauthorNone'); if (none) none.hidden = !((S.authorQuery || '').trim() && !aList.querySelector('.fcheck')); }
    const vList = $('#fvcodeList');
    if (vList) { const none = $('#fvcodeNone'); if (none) none.hidden = !((S.vcodeQuery || '').trim() && !vList.querySelector('.fchip2')); }
    if (focusId) {
      const fe = $('#' + focusId);
      if (fe) {
        try {
          fe.focus({ preventScroll: true });
          if (selStart != null && typeof fe.setSelectionRange === 'function') fe.setSelectionRange(selStart, selStart);
        } catch (e) { /* ignore */ }
      }
    }
    S.facetsKey = facetsSig(fa);
  }

  const FACET_GROUP_TO_KEY = { status: 'status', role: 'roles', author: 'authors', month: 'months', variant: 'variants', vcode: 'vcodes', quality: 'qualities', orient: 'orients', fps: 'fps', dur: 'durs', size: 'sizes', codec: 'codecs', ext: 'exts', play: 'plays', tags: 'tags', flag: 'flags', added: 'added', last: 'last' };

  function facetToggle(group, value) {
    const f = S.filters;
    if (group === 'fav') f.fav = !f.fav;
    else if (group === 'marks') f.hasMarks = !f.hasMarks;
    else if (FACET_GROUP_TO_KEY[group]) toggleArr(f[FACET_GROUP_TO_KEY[group]], value);
    applyFiltersChange();
  }

  $('#facetPanel').addEventListener('click', e => {
    const modeBtn = e.target.closest('[data-tagmode]');
    if (modeBtn) {
      S.filters.tagMode = modeBtn.dataset.tagmode;
      const wrap = modeBtn.closest('.tagmode');
      if (wrap) $$('button[data-tagmode]', wrap).forEach(x => x.classList.toggle('on', x === modeBtn));
      applyFiltersChange(); return;
    }
    if (e.target.id === 'openTagMgr') { openTagMgr(); return; }
    if (e.target.id === 'openMarkMgr') { openMarkMgr(); return; }
    if (e.target.id === 'openAuthorMgr') { openAuthorMgr(); return; }
    if (e.target.closest('#facetDone')) { S.filtersOpen = false; syncControls(); return; }
    if (e.target.id === 'facetClear') { clearFilters(); return; }
    if (e.target.closest('#facetClear')) { clearFilters(); return; }
    const more = e.target.closest('[data-more]');
    if (more) {
      if (more.dataset.more === 'role') { S.roleLimit = (S.facets.role || []).length || 9999; refreshRoleList(); }
      else { S.authorLimit = (S.facets.author || []).length || 9999; refreshAuthorList(); }
      return;
    }
    const el = e.target.closest('[data-facet]');
    if (!el) return;
    // 按钮类筛选项先本地切换高亮（复选框由浏览器原生即时勾选），接口返回后由 renderFacet 校正，避免点击后要等接口才有反馈
    if (el.tagName !== 'INPUT') el.classList.toggle('on');
    facetToggle(el.dataset.facet, el.dataset.value);
  });

  // 缓存筛选面板及角色/作者/版本代码列表的滚动位置（scroll 不冒泡，用 capture 监听）
  $('#facetPanel').addEventListener('scroll', e => {
    const t = e.target;
    if (!t || !t.id) return;
    if (t.id === 'froleList') S.roleScroll = t.scrollTop;
    else if (t.id === 'fauthorList') S.authorScroll = t.scrollTop;
    else if (t.id === 'fvcodeList') S.vcodeScroll = t.scrollTop;
    else if (t.id === 'facetPanel') S.facetScroll = t.scrollTop;
  }, true);

  /* ================= 已选条件条 ================= */
  function filterChip(key, val, label) {
    return `<span class="fchip">${esc(label)}<button data-clear="${key}" data-val="${esc(val == null ? '' : val)}" title="取消该条件">✕</button></span>`;
  }

  function renderFilterbar() {
    const f = S.filters, chips = [];
    if (f.q.trim()) chips.push(filterChip('q', '', '搜索：“' + f.q.trim() + '”'));
    f.status.forEach(v => chips.push(filterChip('status', v, '状态：' + LABELS.status[v])));
    if (f.fav) chips.push(filterChip('fav', '', '仅收藏'));
    if (f.later) chips.push(filterChip('later', '', '稍后再看'));
    if (f.rating > 0) chips.push(filterChip('rating', '', '评分 ≥ ' + f.rating));
    const extraLabels = { hasNote: '有笔记', qualityMismatch: '画质与实测不符', probeFailed: '无法解码', noThumb: '缺缩略图', noCollection: '未入合集', ads: '广告/容量文件名', lowRes: '低清', h264_4k: '4K H.264', authorMissing: '无作者' };
    Object.keys(extraLabels).forEach(k => { if (f[k]) chips.push(filterChip(k, '', extraLabels[k])); });
    if (f.untagged) chips.push(filterChip('untagged', '', '未打标签'));
    if (f.hasMarks) chips.push(filterChip('hasMarks', '', '待归类'));
    if (f.root) {
      const roots = currentRoots();
      const r = roots.find(x => x.id === f.root);
      chips.push(filterChip('root', '', '文件夹：' + (r ? r.name : f.root)));
    }
    if (f.collection) {
      const cols = (S.state && S.state.collections) || [];
      const c = cols.find(x => x.id === f.collection);
      chips.push(filterChip('collection', '', '合集：' + (c ? c.name : f.collection)));
      if (c) chips.push('<button class="fclear" data-colmgr="1" title="调整合集内视频顺序">调整顺序</button>');
      if (c) chips.push('<a class="fclear" href="/api/collections/export.m3u?name=' + encodeURIComponent(c.name) + '" target="_blank" rel="noopener" title="导出 m3u 播放列表">导出 m3u</a>');
    }
    f.subs.forEach(v => chips.push(filterChip('subs', v, '子目录：' + (v || '根目录'))));
    f.roles.forEach(v => chips.push(filterChip('roles', v, '角色：' + v)));
    f.authors.forEach(v => chips.push(filterChip('authors', v, '作者：' + v)));
    f.months.forEach(v => chips.push(filterChip('months', v, '作品月份：' + fmtMonth(v))));
    f.variants.forEach(v => chips.push(filterChip('variants', v, '版本：' + v)));
    f.vcodes.forEach(v => chips.push(filterChip('vcodes', v, '版本代码：' + v)));
    f.qualities.forEach(v => chips.push(filterChip('qualities', v, '画质：' + v)));
    f.orients.forEach(v => chips.push(filterChip('orients', v, '画幅：' + LABELS.orient[v])));
    f.fps.forEach(v => chips.push(filterChip('fps', v, '帧率：' + LABELS.fps[v])));
    f.durs.forEach(v => chips.push(filterChip('durs', v, '时长：' + LABELS.dur[v])));
    f.sizes.forEach(v => chips.push(filterChip('sizes', v, '大小：' + LABELS.size[v])));
    f.codecs.forEach(v => chips.push(filterChip('codecs', v, '编码：' + (LABELS.codec[v] || v))));
    f.exts.forEach(v => chips.push(filterChip('exts', v, '容器：' + (LABELS.ext[v] || v).toUpperCase())));
    f.plays.forEach(v => chips.push(filterChip('plays', v, '播放：' + LABELS.play[v])));
    f.tags.forEach(v => chips.push(filterChip('tags', v, '标签：' + v)));
    f.flags.forEach(v => chips.push(filterChip('flags', v, '标记：' + v)));
    f.added.forEach(v => chips.push(filterChip('added', v, '入库：' + LABELS.added[v])));
    f.last.forEach(v => chips.push(filterChip('last', v, '最近播放：' + LABELS.last[v])));
    const bar = $('#filterbar');
    if (!chips.length) { bar.innerHTML = ''; return; }
    bar.innerHTML = chips.join('') + '<button class="fclear" id="clearAll">清空全部</button><button class="fclear accent" id="saveView">＋ 另存为智能视图</button>';
  }

  $('#filterbar').addEventListener('click', e => {
    if (e.target.closest('[data-colmgr]')) { openColMgr(); return; }
    if (e.target.id === 'clearAll') { clearFilters(); return; }
    if (e.target.id === 'saveView') { saveSmartView(); return; }
    const b = e.target.closest('[data-clear]');
    if (!b) return;
    const key = b.dataset.clear, val = b.dataset.val, f = S.filters;
    if (key === 'q') { f.q = ''; qInput.value = ''; }
    else if (key === 'fav') f.fav = false;
    else if (key === 'untagged') f.untagged = false;
    else if (key === 'hasMarks') f.hasMarks = false;
    else if (key === 'later') f.later = false;
    else if (key === 'rating') f.rating = 0;
    else if (['hasNote','qualityMismatch','probeFailed','noThumb','noCollection','ads','lowRes','h264_4k','authorMissing'].includes(key)) f[key] = false;
    else if (key === 'root') { f.root = ''; f.subs = []; }
    else if (key === 'collection') f.collection = '';
    else if (Array.isArray(f[key])) f[key] = f[key].filter(x => x !== val);
    applyFiltersChange();
  });

  /* ================= 卡片 ================= */
  function stateText(it) {
    if (it.status === 'watched') return '<span class="state watched">✓ 已打卡</span>';
    if (it.status === 'watching') return `<span class="state watching">看到 ${fmtDur(it.progress)}</span>`;
    return '<span class="state">未看</span>';
  }

  function codecInfo(it) {
    const cls = ['hevc', 'h264', 'av1', 'vp9'].includes(it.codec) ? it.codec : 'other';
    const label = LABELS.codec[it.codec] || (it.codec ? it.codec.toUpperCase() : '视频');
    return { cls, label };
  }

  function cardBadgesHTML(it) {
    const dur = fmtDur(it.duration);
    const size = it.size > 0 ? fmtSize(it.size) : '';
    const info = size ? size + ' · ' + dur : dur;
    const tip = (size ? '大小 ' + size + ' · ' : '') + '时长 ' + dur;
    return `<span class="tinfo" title="${tip}">${info}</span>${it.favorite ? '<span class="favmark" title="已收藏" aria-label="已收藏">★</span>' : ''}`;
  }

  // 悬停操作条：主按钮 + 四个等宽图标按钮（星标收藏 / 打卡 / 详情 / 所在文件夹），在窄卡片上也不再被裁切
  function cardWbarHTML(it) {
    const fav = !!it.favorite, watched = it.status === 'watched';
    const pTitle = playModeTitle();
    return `<button class="act play" data-act="play" tabindex="-1" title="${pTitle}" aria-label="${pTitle}">${ICON_PLAY}<span>播放</span></button>
      <button class="act ic ${fav ? 'on' : ''}" data-act="fav" tabindex="-1" title="${fav ? '取消收藏' : '收藏'}" aria-label="${fav ? '取消收藏' : '收藏'}" aria-pressed="${fav}">${fav ? ICON_STAR_ON : ICON_STAR}</button>
      <button class="act ic ${watched ? 'done' : ''}" data-act="checkin" tabindex="-1" title="${watched ? '取消打卡' : '标记为已看'}" aria-label="${watched ? '取消打卡' : '标记为已看'}" aria-pressed="${watched}">${watched ? ICON_UNDO : ICON_CHECK}</button>
      <button class="act ic" data-act="detail" tabindex="-1" title="查看详情" aria-label="查看详情">${ICON_INFO}</button>
      <button class="act ic" data-act="reveal" tabindex="-1" title="在资源管理器中打开所在文件夹" aria-label="打开所在文件夹">${ICON_FOLDER}</button>`;
  }

  function cardBodyHTML(it) {
    const vBadge = it.variant && it.variant !== '原版' ? `<span class="variant-badge">${esc(it.variant)}</span>` : '';
    const vcodes = (it.variant_codes || []).map(c => `<span class="vcode" title="版本代码">${esc(c)}</span>`).join('');
    const flagChips = (it.flags || []).map(x => `<span class="vcode flag" title="标记">${esc(x)}</span>`).join('');
    const tagChips = (it.tags || []).map(t => `<span class="tag" data-tag="${esc(t)}" title="点击筛选该标签">${esc(t)}<button class="tx" data-rmtag="${esc(t)}" title="移除标签" aria-label="移除标签 ${esc(t)}">×</button></span>`).join('');
    const markChip = (it.marks && it.marks.length) ? `<span class="markbadge" data-act="detail" title="有待归类标记">待归类 ${it.marks.length}</span>` : '';
    const meta = [
      it.role ? `<span class="role" title="${esc(it.role)}">${esc(it.role)}</span>` : '',
      it.author ? `<span class="dotsep"></span><span class="author" data-author="${esc(it.author)}" title="点击查看作者「${esc(it.author)}」的全部作品">${esc(it.author)}</span>` : '',
      it.quality ? `<span class="dotsep"></span><span class="dur">${esc(it.quality)}</span>` : '',
      it.fps ? `<span class="dotsep"></span><span class="dur">${Math.round(it.fps)}fps</span>` : '',
      it.portrait ? '<span class="dotsep"></span><span class="dur">竖屏</span>' : '',
    ].join('');
    return `<h3 class="song" data-act="play" title="${esc(it.name)}">${esc(it.title_zh || it.title || it.name)}</h3>
      ${it.title_zh ? `<div class="song-orig" title="${esc(it.title || '')}">${esc(it.title || it.name)}</div>` : ''}
      <div class="meta">${meta}${stateText(it)}</div>
      <div class="tags">${vBadge}${vcodes}${flagChips}${tagChips}${markChip}<button class="addtag" data-act="addtag" tabindex="-1" title="添加标签" aria-label="添加标签">＋ 标签</button></div>
      <div class="mact" aria-label="视频操作">${cardWbarHTML(it)}</div>`;
  }

  const CARD_SHELL = '<article class="card" tabindex="0"><div class="thumb" data-act="play"><div class="ph" aria-hidden="true">▶</div><span class="selbox" hidden></span><div class="thumb-badges"></div><span class="codec"></span><div class="progress"></div><div class="wbar"></div></div><div class="body"></div></article>';
  const CARD_TPL = document.createElement('template');
  CARD_TPL.innerHTML = CARD_SHELL;

  function createCardEl() { return CARD_TPL.content.firstElementChild.cloneNode(true); }

  // 整卡 HTML：用于结果集完全换新（换页/换排序方向）时一次性 innerHTML 批量构建，比逐卡 4 次 innerHTML 快得多
  function fullCardHTML(it) {
    const selected = S.selected.has(it.id);
    const ci = codecInfo(it);
    const pct = (it.status === 'watching' && it.duration > 0) ? Math.max(0, Math.min(100, it.progress / it.duration * 100)) : 0;
    return `<article class="card${selected ? ' picked' : ''}${S.batch ? ' batchmode' : ''}" data-id="${esc(it.id)}" tabindex="0">
      <div class="thumb${it.portrait ? ' portrait' : ''}${it.has_thumb ? '' : ' nothumb'}" data-act="play">
        <div class="ph" aria-hidden="true">▶</div>
        ${it.has_thumb ? `<img loading="lazy" decoding="async" src="/api/thumb/${encodeURIComponent(it.id)}?v=${it.thumb_ver || 0}" alt="" onerror="this.parentNode.classList.add('nothumb')">` : ''}
        <span class="selbox"${S.batch ? '' : ' hidden'}>${S.batch && selected ? '✓' : ''}</span>
        <div class="thumb-badges">${cardBadgesHTML(it)}</div>
        <span class="codec c-${ci.cls}">${esc(ci.label)}</span>
        <div class="progress">${pct > 0 ? `<i style="width:${pct.toFixed(1)}%"></i>` : ''}</div>
        <div class="wbar">${cardWbarHTML(it)}</div>
      </div>
      <div class="body">${cardBodyHTML(it)}</div>
    </article>`;
  }

  // 卡片内容签名：数据未变的卡片（如仅换排序/翻页复用、轮询同步、批量勾选）直接跳过 4 处 innerHTML 重写
  function cardSig(it) {
    return [
      it.id, it.name || '', it.title || '', it.title_zh || '', it.role || '', it.author || '',
      it.quality || '', it.fps || '', it.portrait ? 1 : 0, it.status || '', it.progress || 0, it.duration || 0,
      it.favorite ? 1 : 0, it.size || 0, it.codec || '', it.has_thumb ? 1 : 0, it.thumb_ver || 0,
      it.variant || '', (it.variant_codes || []).join(','), (it.flags || []).join(','), (it.tags || []).join(','),
      (it.marks || []).length, S.playMode, S.batch ? 1 : 0, S.selected.has(it.id) ? 1 : 0,
    ].join('\u0001');
  }

  // 把数据同步进已有卡片节点：只更新文案/角标/操作条，复用 <img> 与 DOM 节点，
  // 避免整页重建造成的图片重解码、布局抖动与闪烁。
  function syncCardEl(el, it) {
    const sig = cardSig(it);
    if (el._sig === sig) return el;
    el._sig = sig;
    // 局部重写 wbar/body 会移走正被键盘聚焦的按钮：记下 data-act，重写后把焦点还回去
    const ae = document.activeElement;
    const focusAct = (ae && ae !== el && el.contains(ae) && ae.dataset && ae.dataset.act) ? ae.dataset.act : '';
    const selected = S.selected.has(it.id);
    // 保留装饰主题加在卡片上的类（carousel 的 car-on、cinema 的 cn-focus 等），别把激活/聚焦态冲掉
    const extraCls = [...el.classList].filter(c => c !== 'card' && c !== 'picked' && c !== 'batchmode' && c !== 'batchmode-skip');
    el.className = ['card', selected ? 'picked' : '', S.batch ? 'batchmode' : '', ...extraCls].filter(Boolean).join(' ');
    el.dataset.id = it.id;
    const thumb = el.querySelector('.thumb');
    const wantThumb = !!it.has_thumb;
    thumb.className = 'thumb' + (it.portrait ? ' portrait' : '') + (wantThumb ? '' : ' nothumb');
    let img = thumb.querySelector('img');
    if (wantThumb) {
      const src = `/api/thumb/${encodeURIComponent(it.id)}?v=${it.thumb_ver || 0}`;
      if (!img) {
        img = document.createElement('img');
        img.loading = 'lazy'; img.decoding = 'async'; img.alt = '';
        img.addEventListener('error', () => thumb.classList.add('nothumb'), { once: true });
        thumb.insertBefore(img, thumb.querySelector('.selbox'));
      }
      if (img.getAttribute('src') !== src) img.setAttribute('src', src);
    } else if (img) { img.remove(); }
    el.querySelector('.thumb-badges').innerHTML = cardBadgesHTML(it);
    const selbox = el.querySelector('.selbox');
    selbox.hidden = !S.batch;
    selbox.textContent = selected ? '✓' : '';
    const ci = codecInfo(it);
    const codecEl = el.querySelector('.codec');
    codecEl.className = 'codec c-' + ci.cls;
    codecEl.textContent = ci.label;
    const pct = (it.status === 'watching' && it.duration > 0) ? Math.max(0, Math.min(100, it.progress / it.duration * 100)) : 0;
    el.querySelector('.progress').innerHTML = pct > 0 ? `<i style="width:${pct.toFixed(1)}%"></i>` : '';
    el.querySelector('.wbar').innerHTML = cardWbarHTML(it);
    el.querySelector('.body').innerHTML = cardBodyHTML(it);
    if (focusAct) {
      let nb = focusAct === 'addtag' ? el.querySelector('.addtag') : el.querySelector('.wbar [data-act="' + focusAct + '"]');
      if (nb && !nb.offsetParent && focusAct !== 'addtag') nb = el.querySelector('.mact [data-act="' + focusAct + '"]') || nb;
      if (nb) { nb.tabIndex = 0; try { nb.focus({ preventScroll: true }); } catch (e) { nb.focus(); } }
    }
    return el;
  }

  // 单卡局部更新：收藏/打卡/选择/标签等只改这一张卡片，不再重排整个网格
  function refreshCard(id) {
    const it = findItem(id); if (!it) return;
    let el = S.cards.get(id);
    if (!el) el = document.querySelector('#grid .card[data-id="' + String(id).replace(/"/g, '\\"') + '"]');
    if (el) syncCardEl(el, it);
  }

  function renderCards() {
    const grid = $('#grid'), empty = $('#empty');
    const gridToken = ++S.gridToken; // 使上一轮尚未追加完的分批渲染失效
    if (!S.items.length) {
      grid.style.minHeight = '';
      grid.innerHTML = '';
      grid.style.display = 'none';
      grid._h = 0;
      S.cards.clear();
      empty.style.display = 'block';
      const noRoots = S.state && (!S.state.roots || !S.state.roots.length);
      if (noRoots) {
        empty.innerHTML = `<div class="big">▶</div>视频库还是空的<br>添加一个视频文件夹，系统会自动扫描、解析并生成缩略图<br><button class="btn primary" id="emptyAdd">＋ 添加路径</button>`;
      } else {
        empty.innerHTML = `<div class="big">∅</div>没有符合条件的视频<br>试试修改搜索词，或清空当前筛选条件<br><button class="btn" id="emptyClear">清空全部筛选</button>`;
      }
      return;
    }
    empty.style.display = 'none';
    grid.style.display = 'grid';
    // 结果集与当前页完全没有交集（换页/切换排序方向）：一次性批量构建，避免逐卡创建开销
    const overlap = S.items.some(it => S.cards.has(it.id));
    if (!overlap) {
      // 结果集整体换新（换页/换排序/切筛选）：首帧只同步渲染首行 8 张，之后每帧追加 12 张，
  // 把一次 48~96 张的大重建拆成多个短任务，避免单次长卡顿。
      const items = S.items;
      const firstN = Math.min(items.length, 8);
      // 分批追加期间用上一次网格高度撑住占位（min-height），避免文档先变矮把滚动位置夹掉。
      // 优先用当前实测高度兜底：grid._h 在后台帧（rAF 暂停）时可能还没被更新。
      const prevH = Math.max(grid._h || 0, grid.offsetHeight || 0);
      if (items.length > firstN && prevH > 0) grid.style.minHeight = prevH + 'px';
      else grid.style.minHeight = '';
      const head = items.slice(0, firstN);
      grid.innerHTML = head.map(fullCardHTML).join('');
      S.cards.clear();
      const els = grid.children;
      for (let i = 0; i < els.length; i++) {
        const el = els[i];
        S.cards.set(el.dataset.id, el);
        el._sig = cardSig(head[i]);
      }
      if (items.length > firstN) {
        let idx = firstN;
        const appendStep = () => {
          if (gridToken !== S.gridToken) return;
          const batch = items.slice(idx, idx + CARD_APPEND_BATCH);
          idx += batch.length;
          const tpl = document.createElement('template');
          tpl.innerHTML = batch.map(fullCardHTML).join('');
          const nodes = tpl.content.children;
          for (let i = 0; i < nodes.length; i++) {
            const el = nodes[i];
            S.cards.set(el.dataset.id, el);
            el._sig = cardSig(batch[i]);
          }
          grid.appendChild(tpl.content);
          if (idx < items.length) requestAnimationFrame(() => { setTimeout(appendStep, 0); });
          else { grid.style.minHeight = ''; requestAnimationFrame(() => { grid._h = grid.offsetHeight; }); }
        };
        // rAF 之后再过一拍执行：让首帧先把前 8 张画出来，避免其余卡片挤在同一帧里一起解析/布局
        requestAnimationFrame(() => { setTimeout(appendStep, 0); });
      } else {
        requestAnimationFrame(() => { grid._h = grid.offsetHeight; });
      }
      return;
    }
    // 与当前卡片有交集（轮询静默同步、勾选、单条状态变化等）：按新顺序原地对齐。
    // 复用既有节点、只对"内容变了"的卡片重写内部，并且不把未换位的卡片移出文档——
    // 之前用 replaceChildren(frag) 先把全部卡片摘出再插回，会打断浏览器滚动锚定，
    // 后台刷新时可能把正在浏览的位置甩掉（表现为莫名其妙跳回顶部）。
    const alive = new Set();
    let cursor = grid.firstElementChild;
    S.items.forEach(it => {
      alive.add(it.id);
      let el = S.cards.get(it.id);
      if (!el) { el = createCardEl(); el._sig = undefined; S.cards.set(it.id, el); }
      syncCardEl(el, it);
      if (el === cursor) { cursor = cursor.nextElementSibling; return; }
      grid.insertBefore(el, cursor); // 新节点插到光标处；已有节点则原位移动到光标前
    });
    let node = grid.firstElementChild;
    while (node) {
      const nxt = node.nextElementSibling;
      if (!alive.has(node.dataset.id)) { if (node.dataset.id) S.cards.delete(node.dataset.id); node.remove(); }
      node = nxt;
    }
    for (const id of Array.from(S.cards.keys())) { if (!alive.has(id)) S.cards.delete(id); }
    grid.style.minHeight = '';
    requestAnimationFrame(() => { grid._h = grid.offsetHeight; });
  }

  $('#empty').addEventListener('click', e => {
    if (e.target.id === 'emptyAdd') { openAddModal(); return; }
    if (e.target.id === 'emptyClear') { clearFilters(); return; }
  });

  function findItem(id) { return S.items.find(x => x.id === id); }
  function getVideo(id) {
    if (S.detail && S.detail.id === id) return S.detail;
    return findItem(id);
  }
  function patchVideo(id, patch) {
    const it = findItem(id); if (it) Object.assign(it, patch);
    if (S.detail && S.detail.id === id) Object.assign(S.detail, patch);
  }

  function updateLocalTags(id, tags) {
    patchVideo(id, { tags: tags.slice() });
    if (S.facets && S.facets.tags) {
      const allNames = new Set(S.facets.tags.map(t => t.name));
      tags.forEach(t => { if (!allNames.has(t)) S.facets.tags.push({ name: t, count: 1 }); });
    }
  }

  async function toggleFav(id) {
    const v = getVideo(id); if (!v) return;
    const val = !v.favorite;
    patchVideo(id, { favorite: val });
    refreshCard(id);
    if (S.detail && S.detail.id === id) renderDetail();
    try {
      await api('/api/videos/' + encodeURIComponent(id) + '/favorite', { method: 'POST', body: { value: val } });
      toast(val ? '已加入收藏' : '已取消收藏');
      refreshState();
    } catch (e) {
      patchVideo(id, { favorite: !val });
      refreshCard(id);
      toast('操作失败：' + e.message, true);
      if (S.detail && S.detail.id === id) renderDetail();
    }
  }

  async function toggleCheckin(id) {
    const v = getVideo(id); if (!v) return;
    const val = v.status !== 'watched';
    const before = { status: v.status, progress: v.progress };
    patchVideo(id, { status: val ? 'watched' : 'unwatched', progress: val ? v.duration : 0 });
    refreshCard(id);
    if (S.detail && S.detail.id === id) renderDetail();
    try {
      await api('/api/videos/' + encodeURIComponent(id) + '/checkin', { method: 'POST', body: { value: val } });
      toast(val ? '已打卡' : '已取消打卡');
      refreshState();
    } catch (e) {
      patchVideo(id, before);
      refreshCard(id);
      toast('操作失败：' + e.message, true);
      if (S.detail && S.detail.id === id) renderDetail();
    }
  }

  async function playIds(ids) {
    if (!ids || !ids.length) { toast('没有可播放的视频', true); return; }
    try {
      const res = await api('/api/play', { method: 'POST', body: { ids } });
      toast('已在 mpv 中打开' + (res.count > 1 ? '播放列表（' + res.count + ' 部）' : ''));
      setTimeout(() => refreshState(false), 800);
    } catch (e) { toast('无法播放：' + e.message, true); }
  }

  async function revealVideo(id) {
    try {
      await api('/api/videos/' + encodeURIComponent(id) + '/reveal', { method: 'POST', body: {} });
      toast('已在资源管理器中打开所在文件夹');
    } catch (e) { toast('无法打开文件夹：' + e.message, true); }
  }

  async function playByFilter(scope) {
    if (!S.total) { toast('当前没有可播放的视频', true); return; }
    try {
      const res = await api('/api/play', {
        method: 'POST',
        body: { filterQuery: buildParams(false).toString(), scope: scope, page: S.page, pageSize: S.pageSize },
      });
      toast('已在 mpv 中打开' + (res.count > 1 ? '播放列表（' + res.count + ' 部）' : ''));
      setTimeout(() => refreshState(false), 800);
    } catch (e) { toast('无法播放：' + e.message, true); }
  }

  async function randomPlay() {
    if (!S.total) { toast('当前没有可播放的视频', true); return; }
    try {
      const rp = 1 + Math.floor(Math.random() * S.pages);
      let items = S.items;
      if (rp !== S.page) {
        const p = buildParams(true); p.set('page', rp);
        const res = await api('/api/videos?' + p.toString());
        items = res.items || [];
      }
      if (!items.length) { toast('当前没有可播放的视频', true); return; }
      defaultPlay(items[Math.floor(Math.random() * items.length)].id);
    } catch (e) { toast('无法播放：' + e.message, true); }
  }

  /* ================= 卡片与批量事件 ================= */
  async function cardRemoveTag(id, tag) {
    try {
      const res = await api('/api/videos/' + encodeURIComponent(id) + '/tags', { method: 'POST', body: { remove: [tag] } });
      updateLocalTags(id, res.tags);
      refreshCard(id);
      if (S.detail && S.detail.id === id) renderDetail();
      toast('已移除标签：' + tag);
      refreshState();
    } catch (e) { toast('移除失败：' + e.message, true); }
  }

  // 点卡片上的标签 = 筛选该标签：只加入筛选条件，绝不在已选中时反向取消（取消请点条件条 ✕ 或筛选面板里的标签）
  async function filterByTag(tag) {
    tag = String(tag || '').trim();
    if (!tag) return;
    if (S.filters.tags.includes(tag)) {
      toast('当前已在筛选该标签：' + tag);
      return;
    }
    S.filters.tags.push(tag);
    applyFiltersChange();
  }

  // 点击作者：清空其它条件，只保留该作者筛选，展示该作者的全部作品
  function filterByAuthor(author) {
    author = String(author || '').trim();
    if (!author) return;
    S.filters = defaultFilters();
    S.filters.authors = [author];
    applyFiltersChange();
    window.scrollTo({ top: 0, behavior: 'smooth' });
    toast('已筛选作者「' + author + '」的全部作品');
  }

  function toggleSelect(id) {
    if (S.selected.has(id)) S.selected.delete(id); else S.selected.add(id);
    refreshCard(id);
    renderBatchBar();
  }

  $('#grid').addEventListener('click', e => {
    const card = e.target.closest('.card');
    if (!card) return;
    const id = card.dataset.id;
    const rm = e.target.closest('[data-rmtag]');
    if (rm) { e.stopPropagation(); cardRemoveTag(id, rm.dataset.rmtag); return; }
    const tag = e.target.closest('.tag[data-tag]');
    if (tag) { filterByTag(tag.dataset.tag); return; }
    const au = e.target.closest('.author[data-author]');
    if (au) { e.stopPropagation(); filterByAuthor(au.dataset.author); return; }
    const actEl = e.target.closest('[data-act]');
    const act = actEl ? actEl.dataset.act : '';
    if (S.batch) {
      if (act === 'detail') { openDetail(id); }
      else if (act === 'addtag') { openTagPop(actEl, [id]); }
      else if (act === 'reveal') { revealVideo(id); }
      else { toggleSelect(id); } // 缩略图 / 标题 / 播放键 / 收藏 / 打卡 在批量模式下都等于勾选
      return;
    }
    if (act === 'play') defaultPlay(id);
    else if (act === 'fav') toggleFav(id);
    else if (act === 'checkin') toggleCheckin(id);
    else if (act === 'detail') openDetail(id);
    else if (act === 'reveal') revealVideo(id);
    else if (act === 'addtag') openTagPop(actEl, [id]);
  });

  function renderBatchBar() {
    const bar = $('#batchBar');
    const n = S.selected.size;
    if (!S.batch && !n) { bar.hidden = true; bar.innerHTML = ''; if (typeof laySyncSelection === 'function') laySyncSelection(); return; }
    bar.hidden = false;
    const onPage = S.items.filter(i => S.selected.has(i.id)).length;
    const other = n - onPage;
    let h = `<b>已选 ${n} 部</b>${other > 0 ? `（其中 ${other} 部在其它页）` : ''}`;
    if (S.batch) {
      const allSel = S.items.length > 0 && onPage === S.items.length;
      h += `<button class="btn sm" id="bbSelPage">${allSel ? '取消全选本页' : '全选本页'}</button>`;
      if (S.total > S.items.length) {
        h += `<button class="btn sm" id="bbSelAll" title="选中当前筛选 / 搜索结果的全部 ${S.total} 部（跨页），可继续加标签、入合集、移出合集等；全部已选时再点一次取消">全选结果（${S.total}）</button>`;
      }
    }
    if (n > 0) {
      h += `<span class="bb-spacer"></span>
        <button class="btn sm" id="bbAddTag">＋ 加标签</button>
        <button class="btn sm" id="bbRmTag">－ 移除标签</button>
        <button class="btn sm" data-batch="favorite">☆ 收藏</button>
        <button class="btn sm" data-batch="checkin">✓ 打卡</button>
        <button class="btn sm" id="bbCol">＋ 合集</button>
        ${S.filters.collection ? '<button class="btn sm" id="bbRmCol">移出合集</button>' : ''}
        <button class="btn sm danger" id="bbDelete">删除</button>
        <button class="btn sm" id="bbClear">清空选择</button>`;
    }
    bar.innerHTML = h;
    if (typeof laySyncSelection === 'function') laySyncSelection();
  }

  /* 全选当前筛选 / 搜索结果（跨页）：数据来自 /api/ids，和播放队列用的是同一套筛选口径 */
  let selAllBusy = false;
  async function selectAllFiltered() {
    if (selAllBusy || !S.total) return;
    selAllBusy = true;
    const btn = $('#bbSelAll');
    if (btn) { btn.disabled = true; btn.textContent = '正在收集…'; }
    try {
      const p = buildParams(true);
      const res = await api('/api/ids?' + p.toString());
      const ids = res.ids || [];
      if (!ids.length) { toast('当前筛选结果为空', true); return; }
      const allSelected = ids.every(id => S.selected.has(id));
      if (allSelected) {
        ids.forEach(id => S.selected.delete(id));
        toast('已取消全选 ' + ids.length + ' 部');
      } else {
        ids.forEach(id => S.selected.add(id));
        toast('已选中当前筛选结果 ' + ids.length + ' 部（含其它页）');
      }
      renderCards(); renderBatchBar();
    } catch (e) { toast('全选失败：' + e.message, true); }
    finally { selAllBusy = false; }
  }

  async function batchAction(action, tags) {
    const ids = Array.from(S.selected);
    if (!ids.length) return;
    try {
      const res = await api('/api/videos/batch', { method: 'POST', body: { ids: ids, action: action, tags: tags || [] } });
      const names = { addTags: '加标签', removeTags: '移除标签', favorite: '收藏', unfavorite: '取消收藏', checkin: '打卡', uncheckin: '取消打卡' };
      toast('已为 ' + res.affected + ' 部视频' + (names[action] || action) + (tags && tags.length ? '：' + tags.join('、') : ''));
      refreshState();
      loadVideos(false);
    } catch (e) { toast('批量操作失败：' + e.message, true); }
  }

  $('#batchBar').addEventListener('click', e => {
    if (e.target.id === 'bbClear') { S.selected.clear(); renderCards(); renderBatchBar(); return; }
    if (e.target.id === 'bbSelPage') {
      const allSel = S.items.length > 0 && S.items.every(i => S.selected.has(i.id));
      S.items.forEach(i => { if (allSel) S.selected.delete(i.id); else S.selected.add(i.id); });
      renderCards(); renderBatchBar(); return;
    }
    if (e.target.id === 'bbSelAll') { selectAllFiltered(); return; }
    if (e.target.id === 'bbAddTag') { openTagPop(e.target, Array.from(S.selected)); return; }
    if (e.target.id === 'bbRmTag') { openTagPop(e.target, Array.from(S.selected), 'remove'); return; }
    if (e.target.id === 'bbCol') { openColPop(e.target, Array.from(S.selected)); return; }
    if (e.target.id === 'bbRmCol') { removeFromCurrentCollection(Array.from(S.selected)); return; }
    if (e.target.id === 'bbDelete') { openDeleteModal(Array.from(S.selected)); return; }
    const b = e.target.closest('[data-batch]');
    if (b) batchAction(b.dataset.batch);
  });

  /* ================= 标签浮层 ================= */
  function closeTagPop() {
    const pop = $('#tagPop'); pop.hidden = true;
    S.tp.open = false; S.tp.ids = []; S.tp.anchor = null;
    syncOverlayHistory();
  }

  function openTagPop(anchor, ids, mode) {
    if (!ids || !ids.length) return;
    S.tp.ids = ids.slice(); S.tp.anchor = anchor; S.tp.open = true; S.tp.mode = mode || 'add';
    const pop = $('#tagPop'); pop.hidden = false;
    $('#tpInput').value = '';
    renderTagPop();
    positionTagPop(anchor);
    syncOverlayHistory();
    setTimeout(() => { const inp = $('#tpInput'); inp.focus(); renderTagSug(); }, 10);
  }

  function positionTagPop(anchor) {
    const pop = $('#tagPop'), r = anchor.getBoundingClientRect();
    const pw = 272, ph = pop.offsetHeight || 190;
    let left = Math.min(window.innerWidth - pw - 10, Math.max(10, r.left));
    let top = r.bottom + 8;
    if (top + ph > window.innerHeight - 10) top = Math.max(10, r.top - ph - 8);
    pop.style.left = left + 'px'; pop.style.top = top + 'px';
  }

  function renderTagPop() {
    const single = S.tp.ids.length === 1;
    const mode = S.tp.mode || 'add';
    const verb = mode === 'remove' ? '移除' : '添加';
    $('#tpTitle').textContent = single ? (verb + '标签') : ('给 ' + S.tp.ids.length + ' 部视频' + verb + '标签');
    $('#tpInput').placeholder = mode === 'remove' ? '输入要移除的标签，回车确认' : '输入标签，回车添加；自动匹配已有标签';
    const cur = $('#tpCurrent');
    if (single && mode === 'add') {
      const it = getVideo(S.tp.ids[0]);
      const tags = it ? (it.tags || []) : [];
      cur.innerHTML = tags.length ? tags.map(t => `<span class="tag">${esc(t)}<button class="tx" style="display:inline" data-tprm="${esc(t)}" title="移除标签">×</button></span>`).join('') : '<span class="tp-empty">还没有标签，输入一个并回车即可添加</span>';
    } else if (mode === 'remove') {
      const all = (S.facets && S.facets.tags) ? S.facets.tags : [];
      cur.innerHTML = all.length ? all.slice(0, 24).map(t => `<button class="sug" data-tpadd="${esc(t.name)}">${esc(t.name)}</button>`).join('') : '<span class="tp-empty">还没有任何标签</span>';
    } else {
      cur.innerHTML = '<span class="tp-empty">新标签会加到选中的每一部视频上</span>';
    }
    renderTagSug();
  }

  function renderTagSug() {
    const inp = $('#tpInput'); const q = inp.value.trim().toLowerCase();
    const mode = S.tp.mode || 'add';
    const all = (S.facets && S.facets.tags) ? S.facets.tags.map(t => t.name) : [];
    let exclude = new Set();
    if (mode === 'add' && S.tp.ids.length === 1) {
      const it = getVideo(S.tp.ids[0]);
      exclude = new Set(((it && it.tags) || []).map(x => x.toLowerCase()));
    }
    const list = all.filter(t => !exclude.has(t.toLowerCase()) && (!q || t.toLowerCase().includes(q))).slice(0, 14);
    const exact = all.some(t => t.toLowerCase() === q);
    let h = '';
    if (q && mode === 'add' && !exact) h += `<button class="sug" data-tpadd="${esc(inp.value.trim())}">＋ 新建「${esc(inp.value.trim())}」</button>`;
    h += list.map(t => `<button class="sug" data-tpadd="${esc(t)}">${esc(t)}</button>`).join('');
    if (!h) h = `<span class="tp-empty">${q ? '没有匹配的已有标签' + (mode === 'add' ? '，按回车直接新建' : '') : (mode === 'add' ? '输入关键字查找已有标签，或直接新建' : '')}</span>`;
    $('#tpSug').innerHTML = h;
  }

  async function tagTargets(tag) {
    tag = String(tag || '').trim();
    if (!tag) return;
    const ids = S.tp.ids.slice(), mode = S.tp.mode || 'add';
    const inp = $('#tpInput'); inp.value = '';
    if (mode === 'remove') {
      try {
        if (ids.length === 1) {
          const res = await api('/api/videos/' + encodeURIComponent(ids[0]) + '/tags', { method: 'POST', body: { remove: [tag] } });
          updateLocalTags(ids[0], res.tags); refreshCard(ids[0]); renderTagPop();
          toast('已移除标签：' + tag); refreshState();
        } else {
          await api('/api/videos/batch', { method: 'POST', body: { ids: ids, action: 'removeTags', tags: [tag] } });
          toast('已从 ' + ids.length + ' 部视频移除标签：' + tag); closeTagPop(); refreshState(); loadVideos(false);
        }
      } catch (e) { toast('操作失败：' + e.message, true); }
      return;
    }
    try {
      if (ids.length === 1) {
        const res = await api('/api/videos/' + encodeURIComponent(ids[0]) + '/tags', { method: 'POST', body: { add: [tag] } });
        updateLocalTags(ids[0], res.tags);
        refreshCard(ids[0]); renderTagPop();
        if (S.detail && S.detail.id === ids[0]) renderDetail();
        if (S.tp.open) { const p = $('#tpInput'); p.value = ''; renderTagSug(); p.focus(); }
        refreshState();
      } else {
        await api('/api/videos/batch', { method: 'POST', body: { ids: ids, action: 'addTags', tags: [tag] } });
        toast('已为 ' + ids.length + ' 部视频添加标签：' + tag);
        const p = $('#tpInput'); if (p) { p.value = ''; renderTagSug(); p.focus(); }
        refreshState(); loadVideos(false);
      }
    } catch (e) { toast('操作失败：' + e.message, true); }
  }

  $('#tpSug').addEventListener('click', e => {
    const b = e.target.closest('[data-tpadd]'); if (b) { tagTargets(b.dataset.tpadd); e.stopPropagation(); }
  });
  $('#tpCurrent').addEventListener('click', async e => {
    const rm = e.target.closest('[data-tprm]');
    if (rm && S.tp.ids.length === 1) {
      try {
        const id = S.tp.ids[0];
        const res = await api('/api/videos/' + encodeURIComponent(id) + '/tags', { method: 'POST', body: { remove: [rm.dataset.tprm] } });
        updateLocalTags(id, res.tags); refreshCard(id); renderTagPop();
        toast('已移除标签：' + rm.dataset.tprm); refreshState();
      } catch (err) { toast('操作失败：' + err.message, true); }
      return;
    }
    const b = e.target.closest('[data-tpadd]');
    if (b && (S.tp.mode === 'remove')) tagTargets(b.dataset.tpadd);
  });
  onImeInput($('#tpInput'), () => renderTagSug());
  $('#tpInput').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') { e.preventDefault(); tagTargets(e.target.value); }
    else if (e.key === 'Escape') { closeTagPop(); }
  });
  document.addEventListener('mousedown', e => {
    if (!S.tp.open) return;
    const pop = $('#tagPop');
    if (pop.contains(e.target)) return;
    if (e.target.closest('[data-act="addtag"], #bbAddTag, #bbRmTag')) return;
    closeTagPop();
  });
  window.addEventListener('resize', () => { if (S.tp.open) closeTagPop(); });

  /* ================= 分页 ================= */
  let layPageFlipAt = 0; // 最近一次翻页时刻：布局主题据此在重绘时播放入场动画
  // 五套布局主题都不用经典页码条（1 2 3 … 233 + 跳至输入），各自换成贴合主题的「翻面导航」：
  // 每套有自己的量词、箭头字形与操作提示；造型（圆角/切角/胶片打孔/刻度条…）与翻页入场动画在各自 theme-*.css。
  //   carousel 环形放映台 → 卷 REEL（滚轮/方向键已用于切换影片，翻卷只走按钮）
  //   wall     竖幕海报流 → 面（按钮 + 滚轮 + ← →）
  //   bento    磁贴拼贴墙 → 组（按钮 + 滚轮 + ← →）
  //   mission  指挥中心   → 屏 SCREEN（按钮 + ← →；内部有滚动列表，不劫持滚轮）
  //   split    分屏放映室 → 场 SHOW（按钮 + ← →；同上）
  const LAY_PAGER_CFG = {
    carousel: { word: '卷', pre: '‹', suf: '›', hint: '点按钮换一卷' },
    wall:     { word: '面', pre: '‹', suf: '›', hint: '滚轮 / ← → 翻面' },
    bento:    { word: '组', pre: '‹', suf: '›', hint: '滚轮 / ← → 翻组' },
    mission:  { word: '屏', pre: '◀', suf: '▶', hint: '← → 翻屏' },
    split:    { word: '场', pre: '‹‹', suf: '››', hint: '← → 换场' },
  };
  function renderPager() {
    const el = $('#pager');
    const th = document.documentElement.getAttribute('data-theme');
    const pg = LAY_PAGER_CFG[th];
    el.classList.toggle('lay-pager', !!pg);
    if (!S.total) { el.innerHTML = ''; return; }
    const total = S.total, pages = Math.max(1, S.pages || 1), page = S.page;
    if (pg) {
      const word = pg.word;
      const pct = pages > 1 ? ((page - 1) / (pages - 1)) * 100 : 100;
      const prevDis = page <= 1 ? ' disabled' : '';
      const nextDis = page >= pages ? ' disabled' : '';
      const hint = pages > 1 ? pg.hint : '';
      el.innerHTML =
        `<button type="button" class="lay-pg-arrow prev" data-pg="${page - 1}"${prevDis} title="上一${word}" aria-label="上一${word}"><i>${pg.pre}</i><span>上一${word}</span></button>` +
        `<div class="lay-pg-pos">` +
          `<div class="lay-pg-n"><b>${String(page).padStart(2, '0')}</b><em>/ ${pages}</em><span class="lay-pg-word">${word}</span></div>` +
          `<div class="lay-pg-bar"><i style="width:${pct.toFixed(1)}%"></i></div>` +
          `<div class="lay-pg-total">共 ${Number(total).toLocaleString('en-US')} 部${hint ? ' · <span class="lay-pg-hint">' + hint + '</span>' : ''}</div>` +
        `</div>` +
        `<button type="button" class="lay-pg-arrow next" data-pg="${page + 1}"${nextDis} title="下一${word}" aria-label="下一${word}"><span>下一${word}</span><i>${pg.suf}</i></button>`;
      return;
    }
    if (pages <= 1) { el.innerHTML = `<span class="pgtotal" style="margin:0">共 ${total} 部</span>`; return; }
    function pgBtn(n, label, cls, dis) {
      return `<button class="pgbtn ${cls || ''}" data-pg="${n}" ${dis ? 'disabled' : ''}>${label}</button>`;
    }
    let h = pgBtn(page - 1, '上一页', 'pgprev', page <= 1);
    const nums = [];
    for (let i = 1; i <= pages; i++) {
      if (i === 1 || i === pages || Math.abs(i - page) <= 2) nums.push(i);
      else if (nums[nums.length - 1] !== '...') nums.push('...');
    }
    h += nums.map(n => n === '...' ? '<span class="pgdots">…</span>' : pgBtn(n, String(n), n === page ? 'on' : '')).join('');
    h += pgBtn(page + 1, '下一页', 'pgnext', page >= pages);
    h += `<span class="pgtotal">跳至</span><input class="pgjump" id="pgJump" type="number" min="1" max="${pages}" value="${page}"><span class="pgtotal" style="margin-left:2px">/ ${pages} 页 · 共 ${total} 部</span>`;
    el.innerHTML = h;
  }

  /* ================= 吸顶列表栏：实测顶栏 / 列表栏高度 ================= */
  // 列表栏在宽屏下 position:sticky（窄屏静态）；顶栏高度随主题、折行变化，不能写死像素。
  function headerSticky() {
    const lb = $('.listbar');
    return !!lb && getComputedStyle(lb).position === 'sticky';
  }
  function headerOffset() {
    const tb = $('.topbar'), lb = $('.listbar');
    if (!tb || !lb) return 0;
    const th = tb.getBoundingClientRect().height;
    return headerSticky() ? th + lb.getBoundingClientRect().height : th;
  }
  function updateListbarStuck() {
    const tb = $('.topbar'), lb = $('.listbar');
    if (!tb || !lb) return;
    const th = tb.getBoundingClientRect().height;
    const stuck = headerSticky() && window.scrollY > 1 && lb.getBoundingClientRect().top <= th + 0.5;
    lb.classList.toggle('is-stuck', stuck);
  }
  function syncHeaderMetrics() {
    const tb = $('.topbar'), lb = $('.listbar');
    if (!tb || !lb) return;
    const th = Math.round(tb.getBoundingClientRect().height);
    const lh = Math.round(lb.getBoundingClientRect().height);
    const hdr = headerSticky() ? th + lh : th;
    const de = document.documentElement;
    de.style.setProperty('--topbar-h', th + 'px');
    de.style.setProperty('--hdr-h', hdr + 'px');
    S.hdrH = hdr;
    updateListbarStuck();
  }

  // 回到列表区顶部：instant=true 用于换筛选/排序（立即回顶），默认平滑（翻页用）。
  // 视口已经在列表顶部或更上方时不动，避免无谓跳动；吸顶列表栏下方才是可见的列表顶部。
  function scrollGridTop(instant) {
    const ws = $('.workspace'); if (!ws) return;
    const top = Math.max(0, ws.getBoundingClientRect().top + window.scrollY - headerOffset() - 6);
    if (window.scrollY <= top + 2) return;
    window.scrollTo({ top: top, behavior: instant ? 'auto' : 'smooth' });
  }

  function gotoPage(n) {
    n = Math.max(1, Math.min(S.pages, parseInt(n, 10) || 1));
    if (n === S.page) return;
    S.page = n;
    layPageFlipAt = Date.now(); // 墙面主题（wall / bento）据此在重绘时播放"翻面"入场动画
    syncHash(true);
    loadVideos(true, true);
    scrollGridTop();
  }

  $('#pager').addEventListener('click', e => {
    const b = e.target.closest('[data-pg]');
    if (b && !b.disabled) gotoPage(b.dataset.pg);
  });
  $('#pager').addEventListener('keydown', e => {
    if (e.target.id === 'pgJump' && e.key === 'Enter') { e.preventDefault(); gotoPage(e.target.value); }
  });

  /* ================= 详情弹窗 ================= */
  function openModal(id) { $('#' + id).classList.add('show'); }
  function closeModal(id) {
    if (id === 'modalPlayer') { exitPlayerFullscreen(); stopPlayer(true); }
    $('#' + id).classList.remove('show');
  }

  async function openDetail(id) {
    openModal('modalDetail');
    $('#detailBody').innerHTML = '<div class="dloading">加载中…</div>';
    try {
      const res = await api('/api/videos/' + encodeURIComponent(id));
      S.detail = res.item;
      renderDetail();
    } catch (e) { $('#detailBody').innerHTML = `<div class="dloading">${esc(e.message)}</div>`; }
  }

  async function refreshDetail(id) {
    try {
      const res = await api('/api/videos/' + encodeURIComponent(id));
      S.detail = res.item;
      if ($('#modalDetail').classList.contains('show')) renderDetail();
    } catch (e) { /* ignore */ }
  }

  function renderDetailBase() {
    const it = S.detail; if (!it) return;
    const [codecLabel] = [LABELS.codec[it.codec] || (it.codec || '—').toUpperCase()];
    const dZh = it.title_zh || '';
    const dBase = dZh || it.title || it.name;
    $('#dTitle').innerHTML = esc(it.role ? (it.role + ' · ' + dBase) : dBase) +
      (dZh ? `<span class="song-orig">${esc(it.title || it.name)}</span>` : '');
    const statusLabel = it.status === 'watched' ? '已打卡' : (it.status === 'watching' ? ('看到 ' + fmtDur(it.progress)) : '未看');
    const allTags = (S.facets && S.facets.tags) ? S.facets.tags.map(t => t.name) : [];
    const sugg = allTags.filter(t => !(it.tags || []).some(x => x.toLowerCase() === t.toLowerCase())).slice(0, 14);
    const marksHtml = (it.marks && it.marks.length) ? `
      <div class="detail-sec">
        <h4>待归类标记（无法自动判断含义，请决定如何处理）</h4>
        ${it.marks.map(m => `<div class="mark-row"><span class="mk">${esc(m)}</span>
          <button class="tm-btn" data-mark="tag" data-val="${esc(m)}">转为标签</button>
          <button class="tm-btn" data-mark="variantCode" data-val="${esc(m)}">设为版本代码</button>
          <button class="tm-btn" data-mark="batch" data-val="${esc(m)}">设为批次</button>
          <button class="tm-btn" data-mark="ignore" data-val="${esc(m)}">忽略</button></div>`).join('')}
      </div>` : '';
    const extraBits = [];
    if (it.variant && it.variant !== '原版') extraBits.push('版本：' + it.variant);
    if (it.variant_codes && it.variant_codes.length) extraBits.push('版本代码：' + it.variant_codes.join(' / '));
    if (it.batch) extraBits.push('批次：' + it.batch);
    if (it.flags && it.flags.length) extraBits.push('标记：' + it.flags.join(' '));
    $('#detailBody').innerHTML = `
      <div class="detail-top">
        <div class="dthumb ${it.portrait ? 'portrait' : ''}" data-dact="play" title="点击播放（${S.playMode === 'mpv' ? 'mpv 独立窗口' : '页面内播放器'}）">
          ${it.has_thumb ? `<img src="/api/thumb/${esc(it.id)}?v=${it.thumb_ver}" alt="">` : '<div class="ph" style="position:absolute;inset:0;display:flex;align-items:center;justify-content:center;color:#3a4560">▶</div>'}
        </div>
        <div class="detail-info">
          <div class="detail-name">${esc(it.name)}</div>
          <dl class="kv">
            <dt>角色</dt><dd>${esc(it.role || '—')}</dd>
            <dt>作者</dt><dd>${it.author ? `<span class="dlink" data-dauthor="${esc(it.author)}" title="点击查看作者「${esc(it.author)}」的全部作品">${esc(it.author)}</span>` : '—'}</dd>
            ${it.work_month ? `<dt>作品月份</dt><dd>${esc(fmtMonth(it.work_month))}</dd>` : ''}
            <dt>艺人 / 歌名</dt><dd>${esc(it.artist || '—')} / ${esc(it.song || it.title || '—')}</dd>
            <dt>编号 / 画质</dt><dd>${it.num != null ? it.num : '—'} · ${esc(it.quality || '其它')}${it.fps ? ' · ' + Math.round(it.fps) + 'fps' : ''}</dd>
            ${extraBits.length ? `<dt>分类字段</dt><dd>${esc(extraBits.join(' · '))}</dd>` : ''}
            <dt>画面 / 编码</dt><dd>${it.w}×${it.h}（${it.portrait ? '竖屏' : '横屏'}） · ${esc(codecLabel)}</dd>
            <dt>时长 / 大小</dt><dd>${fmtDur(it.duration)} · ${fmtSize(it.size)}</dd>
            <dt>状态</dt><dd>${esc(statusLabel)}${it.favorite ? ' · ★ 已收藏' : ''}</dd>
            <dt>播放</dt><dd>${it.play_count} 次 · 最近 ${fmtTime(it.last_played)}</dd>
            <dt>所属目录</dt><dd>${esc(it.root_name)}${it.rel_dir ? ' \\ ' + esc(it.rel_dir) : ''}</dd>
            <dt>文件路径</dt><dd class="dpath" data-dact="reveal" title="点击在资源管理器中打开所在文件夹并选中该文件">${esc(it.path)}</dd>
            <dt>入库时间</dt><dd>${fmtTime(it.added)}</dd>
          </dl>
          <div class="detail-actions">
            <button class="btn primary sm" data-dact="play" title="按侧栏「默认播放」设置的方式播放">${S.playMode === 'mpv' ? '▶ mpv 原画' : '▶ 页面内播放'}</button>
            <button class="btn sm" data-dact="${S.playMode === 'mpv' ? 'page' : 'mpv'}" title="${S.playMode === 'mpv' ? '改用页面内播放器' : '改用 mpv 独立窗口播放原画'}">${S.playMode === 'mpv' ? '页面内播放' : 'mpv 原画'}</button>
            <button class="btn sm" data-dact="reveal" title="在资源管理器中打开视频所在文件夹并选中该文件">打开所在文件夹</button>
            <button class="btn sm" data-dact="fav">${it.favorite ? '★ 取消收藏' : '☆ 收藏'}</button>
            <button class="btn sm" data-dact="checkin">${it.status === 'watched' ? '↺ 取消打卡' : '✓ 打卡'}</button>
            <button class="btn sm" data-dact="col">＋ 合集</button>
            ${S.filters.collection ? '<button class="btn sm" data-dact="rmcol">移出当前合集</button>' : ''}
            <button class="btn sm" data-dact="rename" title="重命名磁盘上的真实文件">重命名</button>
            <button class="btn sm danger" data-dact="delete" title="删除视频（可移到回收站或仅移出库）">删除</button>
          </div>
        </div>
      </div>
      ${marksHtml}
      <div class="detail-sec">
        <h4>我的标签（点击 ✕ 立即移除；输入后回车立即添加，自动补全已有标签）</h4>
        <div class="ed-chips" id="edChips">
          ${(it.tags && it.tags.length) ? it.tags.map(t => `<span class="ed-chip">${esc(t)}<button data-drm="${esc(t)}" title="移除标签">✕</button></span>`).join('') : '<span class="tp-empty">还没有标签，在下方输入即可添加</span>'}
        </div>
        <div class="ed-add">
          <input id="edInput" type="text" list="edTagList" placeholder="输入标签，例如：待看、神曲、循环" autocomplete="off">
          <datalist id="edTagList">${allTags.map(t => `<option value="${esc(t)}"></option>`).join('')}</datalist>
          <button class="btn sm primary" id="edAddBtn">添加</button>
        </div>
        ${sugg.length ? `<div class="suggest">${sugg.map(t => `<button class="sug" data-dadd="${esc(t)}">＋ ${esc(t)}</button>`).join('')}</div>` : ''}
      </div>`;
  }

  $('#detailBody').addEventListener('click', async e => {
    const it = S.detail; if (!it) return; const id = it.id;
    const dact = e.target.closest('[data-dact]');
    if (dact) {
      const act = dact.dataset.dact;
      if (act === 'play') defaultPlay(id);
      else if (act === 'page') openPlayer(id);
      else if (act === 'mpv') playIds([id]);
      else if (act === 'reveal') revealVideo(id);
      else if (act === 'fav') toggleFav(id);
      else if (act === 'checkin') toggleCheckin(id);
      else if (act === 'col') openColPop(dact, [id]);
      else if (act === 'rmcol') removeFromCurrentCollection([id]);
      else if (act === 'rename') openRenameModal(id);
      else if (act === 'delete') openDeleteModal([id]);
      return;
    }
    const da = e.target.closest('[data-dauthor]');
    if (da) { closeModal('modalDetail'); filterByAuthor(da.dataset.dauthor); return; }
    const rm = e.target.closest('[data-drm]');
    if (rm) {
      try {
        const res = await api('/api/videos/' + encodeURIComponent(id) + '/tags', { method: 'POST', body: { remove: [rm.dataset.drm] } });
        updateLocalTags(id, res.tags); refreshCard(id); renderDetail(); refreshState();
      } catch (err) { toast('移除失败：' + err.message, true); }
      return;
    }
    const sug = e.target.closest('[data-dadd]');
    if (sug) { detailAddTag(sug.dataset.dadd); return; }
    if (e.target.id === 'edAddBtn') {
      const inp = $('#edInput'); if (inp && inp.value.trim()) { const v = inp.value; inp.value = ''; detailAddTag(v); }
      return;
    }
    const mk = e.target.closest('[data-mark]');
    if (mk) {
      try {
        await api('/api/videos/' + encodeURIComponent(id) + '/marks/resolve', { method: 'POST', body: { mark: mk.dataset.val, action: mk.dataset.mark } });
        toast(mk.dataset.mark === 'ignore' ? '已忽略该标记' : '已处理标记：' + mk.dataset.val);
        await refreshDetail(id);
        refreshState(); loadVideos(false);
      } catch (err) { toast('处理失败：' + err.message, true); }
    }
  });
  $('#detailBody').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.target.id === 'edInput' && e.key === 'Enter') {
      e.preventDefault();
      const v = e.target.value; if (v.trim()) { e.target.value = ''; detailAddTag(v); }
    }
  });

  async function detailAddTag(tag) {
    const it = S.detail; if (!it) return;
    tag = String(tag || '').trim(); if (!tag) return;
    if ((it.tags || []).some(x => x.toLowerCase() === tag.toLowerCase())) { toast('该标签已存在'); return; }
    try {
      const res = await api('/api/videos/' + encodeURIComponent(it.id) + '/tags', { method: 'POST', body: { add: [tag] } });
      updateLocalTags(it.id, res.tags);
      refreshCard(it.id); renderDetail();
      toast('已添加标签：' + tag);
      refreshState();
    } catch (err) { toast('添加失败：' + err.message, true); }
  }

  /* ================= 标签管理弹窗 ================= */
  async function openTagMgr() { openModal('modalTagMgr'); await renderTagMgr(); }

  async function renderTagMgr() {
    const body = $('#tagMgrBody');
    const reparseCard = `<div class="reparse-box">
      <div><b>按文件名重新生成自动标签</b><small>重新解析角色、艺人、歌名、画质、版本、版本代码、批次与待归类；会结合父文件夹名补全。不影响「我的标签」、收藏、打卡与播放进度。</small></div>
      <button class="btn sm" id="btnReparse">重新生成</button>
    </div>`;
    try {
      const res = await api('/api/tags');
      const tags = res.tags || [];
      if (!tags.length) {
        body.innerHTML = reparseCard + '<p class="tip">还没有任何标签。在卡片上点「＋ 标签」或在视频详情里添加，之后就能在这里重命名、合并或删除。</p>';
        return;
      }
      body.innerHTML = reparseCard + `<p class="tip">重命名：输入新名字，若新名字已存在会自动合并；合并：把当前标签并入另一个标签；删除：只移除标签，不影响视频文件。</p>
        <div class="tm-list">` + tags.map(t => `<div class="tagmgr-row">
          <span class="tm-name">${esc(t.name)}</span><span class="tm-count">${t.count} 部</span>
          <button class="tm-btn" data-tm="rename" data-name="${esc(t.name)}">重命名</button>
          <button class="tm-btn" data-tm="merge" data-name="${esc(t.name)}">合并到…</button>
          <button class="tm-btn danger" data-tm="delete" data-name="${esc(t.name)}">删除</button>
        </div>`).join('') + '</div>';
    } catch (e) { body.innerHTML = reparseCard + `<p class="tip">${esc(e.message)}</p>`; }
  }

  $('#tagMgrBody').addEventListener('click', async e => {
    if (e.target.closest('#btnReparse')) {
      if (!window.confirm('按文件名重新生成全部自动标签？\n\n会重新解析角色、艺人、歌名、画质、版本、版本代码、批次、待归类等字段；你的「我的标签」、收藏、打卡与播放进度都会保留。')) return;
      const btn = e.target.closest('#btnReparse');
      btn.disabled = true; btn.textContent = '解析中…';
      try {
        const res = await api('/api/reparse', { method: 'POST', body: {} });
        toast(`已按文件名重新生成 ${res.affected} 部视频的自动标签`);
        refreshState(true);
        loadVideos(false);
        renderTagMgr();
      } catch (err) {
        toast('重新生成失败：' + err.message, true);
        btn.disabled = false; btn.textContent = '重新生成';
      }
      return;
    }
    const b = e.target.closest('[data-tm]'); if (!b) return;
    const name = b.dataset.name, act = b.dataset.tm;
    try {
      if (act === 'rename') {
        const nn = window.prompt('把标签「' + name + '」重命名为（若新名字已存在会自动合并）：', name);
        if (nn == null || !nn.trim() || nn.trim() === name) return;
        const res = await api('/api/tags/rename', { method: 'POST', body: { from: name, to: nn.trim() } });
        toast(res.merged ? '已合并到：' + nn.trim() : '已重命名为：' + nn.trim());
        afterTagChange();
      } else if (act === 'merge') {
        const nn = window.prompt('把标签「' + name + '」合并到哪个标签？输入目标标签名：', '');
        if (nn == null || !nn.trim()) return;
        const res = await api('/api/tags/merge', { method: 'POST', body: { from: name, to: nn.trim() } });
        toast(res.merged ? '已合并到：' + nn.trim() : '目标标签不存在，已直接重命名为：' + nn.trim());
        afterTagChange();
      } else if (act === 'delete') {
        if (!window.confirm('删除标签「' + name + '」？\n只会从视频上移除这个标签，不会删除视频文件。')) return;
        const res = await api('/api/tags/delete', { method: 'POST', body: { name: name } });
        toast('已删除标签，影响 ' + res.affected + ' 部视频');
        afterTagChange();
      }
    } catch (err) { toast('操作失败：' + err.message, true); }
  });

  async function afterTagChange() {
    if (S.detail) { try { const r = await api('/api/videos/' + encodeURIComponent(S.detail.id)); S.detail = r.item; } catch (e) { /* 已不存在则忽略 */ } }
    refreshState(); loadVideos(false); renderTagMgr();
    if (S.detail && $('#modalDetail').classList.contains('show')) renderDetail();
  }

  /* ================= 作者归一管理（合并 / 改名 / 设为非作者） ================= */
  const amg = { items: [], rules: [], total: 0, q: '' };
  async function openAuthorMgr() { openModal('modalAuthorMgr'); await renderAuthorMgr(); }

  async function renderAuthorMgr() {
    const body = $('#authorMgrBody'); if (!body) return;
    body.innerHTML = '<div class="dloading">加载作者列表…</div>';
    try {
      const res = await api('/api/authors');
      amg.items = res.items || []; amg.rules = res.rules || []; amg.total = res.total || 0;
      drawAuthorMgr();
    } catch (e) { body.innerHTML = `<p class="tip">${esc(e.message)}</p>`; }
  }

  function amgRowsHTML() {
    const q = amg.q.trim().toLowerCase();
    const rows = amg.items.filter(a => !q || a.name.toLowerCase().includes(q));
    if (!rows.length) return '<p class="tip">没有匹配的作者</p>';
    return rows.map(a => `<div class="tagmgr-row" title="${esc(a.sample || '')}">
      <span class="tm-name">${esc(a.name)}</span><span class="tm-count">${a.count} 部</span>
      <button class="tm-btn" data-amg="merge" data-name="${esc(a.name)}">改名 / 合并…</button>
      <button class="tm-btn danger" data-amg="hide" data-name="${esc(a.name)}">设为非作者</button>
    </div>`).join('');
  }

  function drawAuthorMgr() {
    const body = $('#authorMgrBody'); if (!body) return;
    const rules = amg.rules || [];
    const rulesHtml = rules.length ? `<div class="amg-rules">
        <div class="amg-rules-h"><b>已生效的归一规则（${rules.length} 条）</b><button class="linkbtn" id="amgReset" type="button">全部恢复默认</button></div>
        <div class="tm-list">${rules.map(r => `<div class="tagmgr-row">
          <span class="tm-name">${esc(r.from)} → ${r.hidden ? '<i class="amg-b">不算作者</i>' : `<b>${esc(r.to)}</b>`}</span>
          <button class="tm-btn" data-amg="restore" data-name="${esc(r.from)}">撤销规则</button>
        </div>`).join('')}</div>
      </div>` : '';
    body.innerHTML = `<div class="reparse-box"><div><b>作者归一管理</b><small>改名 / 合并：把作者改成另一个名字（输入已有作者名即合并）；设为非作者：把目录名误当作者的条目置空。调整后立即重算全库作者字段，应用前自动备份；不影响标签、合集与观看进度。</small></div></div>
      ${rulesHtml}
      <div class="colpick-search amg-search"><input id="amgFilter" type="search" placeholder="搜索 ${amg.total} 个作者…" autocomplete="off" value="${esc(amg.q)}"></div>
      <p class="tip" id="amgCount">按部数倒序，共 ${amg.total} 个作者</p>
      <div class="tm-list" id="amgList">${amgRowsHTML()}</div>`;
    const inp = $('#amgFilter');
    if (inp) onImeInput(inp, v => {
      amg.q = v;
      const host = $('#amgList'); if (host) host.innerHTML = amgRowsHTML();
      const cnt = $('#amgCount');
      if (cnt) {
        const q = amg.q.trim().toLowerCase();
        const n = amg.items.filter(a => !q || a.name.toLowerCase().includes(q)).length;
        cnt.textContent = q ? `匹配 ${n} / ${amg.total} 个作者` : `按部数倒序，共 ${amg.total} 个作者`;
      }
    });
  }

  async function applyAuthorMgr(payload) {
    try {
      const res = await api('/api/authors/apply', { method: 'POST', body: payload });
      toast(`作者规则已更新${res.affected ? '，重算 ' + res.affected + ' 部视频' : ''}（已自动备份）`);
      // 作者筛选里若还挂着被改掉的名字，清掉以免得到空结果
      if (payload.from && payload.from.length && S.filters.authors.length) {
        const before = S.filters.authors.length;
        S.filters.authors = S.filters.authors.filter(x => !payload.from.some(f => f.toLowerCase() === x.toLowerCase()));
        if (S.filters.authors.length !== before) { S.page = 1; applyFiltersChange(); }
        else loadVideos(false);
      } else { loadVideos(false); }
      refreshState(true);
      await renderAuthorMgr();
    } catch (e) { toast('操作失败：' + e.message, true); }
  }

  $('#authorMgrBody').addEventListener('click', e => {
    if (e.target.closest('#amgReset')) {
      if (!window.confirm('清空全部作者归一规则？\n\n作者字段会按目录规则重新提取（之前合并 / 改名 / 设为非作者的调整都会撤销）。')) return;
      applyAuthorMgr({ action: 'reset' }); return;
    }
    const b = e.target.closest('[data-amg]'); if (!b) return;
    const name = b.dataset.name, act = b.dataset.amg;
    if (act === 'merge') {
      const nn = window.prompt('把作者「' + name + '」改名为（若填已有作者名，会合并到该作者）：', name);
      if (nn == null) return;
      const to = nn.trim();
      if (!to || to === name) return;
      applyAuthorMgr({ action: 'merge', from: [name], to: to });
    } else if (act === 'hide') {
      if (!window.confirm('把「' + name + '」设为非作者？\n\n该作者名下视频的作者字段会被置空（不再出现在作者筛选里），标签、合集与进度不受影响；随时可以撤销规则。')) return;
      applyAuthorMgr({ action: 'hide', from: [name] });
    } else if (act === 'restore') {
      applyAuthorMgr({ action: 'restore', from: [name] });
    }
  });


  /* ================= 侧栏：智能视图 / 合集事件 ================= */
  $('#viewList').addEventListener('click', async e => {
    const del = e.target.closest('[data-delview]');
    if (del) {
      e.stopPropagation();
      if (!window.confirm('删除这个智能视图？（不会影响任何视频与标签）')) return;
      try {
        await api('/api/smartviews/delete', { method: 'POST', body: { id: del.dataset.delview } });
        toast('已删除智能视图'); refreshState();
      } catch (err) { toast(err.message, true); }
      return;
    }
    const it = e.target.closest('[data-view-id]');
    if (!it) return;
    const v = (S.state.smart_views || []).find(x => x.id === it.dataset.viewId);
    if (!v) return;
    parseParams(new URLSearchParams(v.query || ''));
    S.page = 1;
    scrollGridTop(true); syncHash(false); syncActiveNav(); syncControls(); renderFilterbar(); loadVideos(true);
    toast('已应用智能视图：' + v.name);
  });

  function pickCollection(cid) {
    if (S.filters.collection === cid) {
      S.filters.collection = '';
    } else {
      S.filters = defaultFilters();
      S.filters.collection = cid;
      S.sort = 'role'; S.dir = 'asc';
    }
    S.page = 1;
    closeModal('modalColPicker');
    scrollGridTop(true); syncHash(false); syncActiveNav(); syncControls(); renderFilterbar(); loadVideos(true);
    renderColList();
  }

  function openColPicker(group) {
    S.colPick.group = group || ''; S.colPick.q = '';
    const inp = $('#colPickSearch');
    inp.value = ''; inp.placeholder = group ? `在「${colGroupLabel(group)}」中搜索…` : '搜索全部合集…';
    renderColPicker();
    openModal('modalColPicker');
    setTimeout(() => inp.focus(), 30);
  }

  $('#colList').addEventListener('click', async e => {
    const edit = e.target.closest('[data-colgrpedit]');
    if (edit) { e.stopPropagation(); openColGroupRename(edit.dataset.colgrpedit); return; }
    const grp = e.target.closest('[data-colgrp]');
    if (grp) { toggleColGroup(grp.dataset.colgrp); return; }
    const more = e.target.closest('[data-colmore]');
    if (more) { openColPicker(more.dataset.colmore); return; }
    const del = e.target.closest('[data-delcol]');
    if (del) {
      e.stopPropagation();
      if (!window.confirm('删除这个合集？（只删除合集本身，不会删除视频、标签或进度）')) return;
      try {
        const cid = del.dataset.delcol;
        await api('/api/collections/delete', { method: 'POST', body: { id: cid } });
        if (S.filters.collection === cid) { S.filters.collection = ''; S.page = 1; syncHash(false); }
        toast('已删除合集');
        refreshState(true);
      } catch (err) { toast(err.message, true); }
      return;
    }
    const it = e.target.closest('[data-col-id]');
    if (!it) return;
    pickCollection(it.dataset.colId);
  });

  onImeInput($('#colFilter'), v => { S.colQuery = v; renderColList(); });
  $('#colFilter').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') { e.target.value = ''; S.colQuery = ''; renderColList(); }
  });
  $('#btnAllCols').addEventListener('click', () => openColPicker(''));
  onImeInput($('#colPickSearch'), v => { S.colPick.q = v; renderColPicker(); });
  $('#colPickSearch').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') { e.preventDefault(); closeModal('modalColPicker'); }
  });
  $('#colPickList').addEventListener('click', e => {
    const b = e.target.closest('[data-pickcol]');
    if (b) pickCollection(b.dataset.pickcol);
  });
  $('#btnRenameColGrp').addEventListener('click', () => { if (S.colPick.group) openColGroupRename(S.colPick.group); });
  $('#colGrpInput').addEventListener('input', colGrpSyncUI);
  $('#colGrpInput').addEventListener('keydown', e => {
    if (e.key === 'Enter') { e.preventDefault(); submitColGroupRename(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closeColGroupRename(); }
  });
  $('#btnColGrpOk').addEventListener('click', submitColGroupRename);

  /* ================= 合集合出浮层 ================= */
  function closeColPop() {
    const pop = $('#colPop'); pop.hidden = true;
    S.cp.open = false; S.cp.ids = []; S.cp.anchor = null;
    syncOverlayHistory();
  }

  function renderColPopList() {
    const el = $('#colPopList'); if (!el) return;
    const cols = (S.state && S.state.collections) || [];
    if (!cols.length) { el.innerHTML = '<span class="tp-empty">还没有合集，直接在下面新建一个</span>'; return; }
    const item = (c, full) => `<button type="button" class="cp-item" data-cpcol="${esc(c.id)}" title="${esc(c.name)}"><span class="cp-name">${esc(full ? c.name : colShort(c.name))}</span><span class="cp-count">${c.count}</span></button>`;
    const q = (S.colPopQuery || '').trim().toLowerCase();
    if (q) {
      const hits = cols.filter(c => String(c.name).toLowerCase().includes(q));
      const shown = hits.slice(0, COL_POP_LIMIT);
      el.innerHTML = shown.length
        ? shown.map(c => item(c, true)).join('') + (hits.length > shown.length ? `<div class="col-hint">匹配 ${hits.length} 个，仅显示前 ${shown.length} 个，再输入缩小范围</div>` : '')
        : '<div class="col-hint">没有匹配的合集，可在下方输入名称新建</div>';
      return;
    }
    el.innerHTML = colGroupsOf(cols).map(g => {
      const open = !!S.colOpen[g.name];
      let inner = '';
      if (open) {
        inner = g.items.slice(0, COL_PREVIEW).map(c => item(c, false)).join('');
        if (g.items.length > COL_PREVIEW) inner += `<div class="col-hint">还有 ${g.items.length - COL_PREVIEW} 个，输入名称可搜索</div>`;
      }
      return `<div class="cp-grp-wrap">${colGrpHeadHTML(g.name, g.items.length, open, 'cp-grp')}${inner ? `<div class="cp-gitems">${inner}</div>` : ''}</div>`;
    }).join('');
  }

  function openColPop(anchor, ids) {
    if (!ids || !ids.length) return;
    S.cp.ids = ids.slice(); S.cp.anchor = anchor; S.cp.open = true;
    const pop = $('#colPop'); pop.hidden = false;
    $('#colPopTitle').textContent = '把 ' + ids.length + ' 部视频加入合集';
    S.colPopQuery = '';
    const cps = $('#colPopSearch'); if (cps) cps.value = '';
    renderColPopList();
    $('#colPopInput').value = '';
    const r = anchor.getBoundingClientRect(); const pw = 290, ph = pop.offsetHeight || 170;
    let left = Math.min(window.innerWidth - pw - 10, Math.max(10, r.left));
    let top = r.bottom + 8;
    if (top + ph > window.innerHeight - 10) top = Math.max(10, r.top - ph - 8);
    pop.style.left = left + 'px'; pop.style.top = top + 'px';
    syncOverlayHistory();
    setTimeout(() => $('#colPopInput').focus(), 10);
  }

  async function addToCollectionById(cid, name, ids) {
    try {
      const res = await api('/api/collections/add', { method: 'POST', body: { id: cid, ids: ids } });
      toast(`已加入合集「${name}」：新增 ${res.added} 部，共 ${res.count} 部`);
      closeColPop(); refreshState();
      if (S.filters.collection === cid) loadVideos(false);
      if (S.detail) refreshDetail(S.detail.id);
    } catch (e) { toast('操作失败：' + e.message, true); }
  }

  async function createCollection(name, ids) {
    name = String(name || '').trim();
    if (!name) { toast('请输入合集名称', true); return; }
    try {
      const res = await api('/api/collections', { method: 'POST', body: { name: name, ids: ids } });
      toast(`已创建合集「${name}」并加入 ${res.collection.added} 部`);
      closeColPop(); refreshState();
    } catch (e) { toast('创建失败：' + e.message, true); }
  }

  async function removeFromCurrentCollection(ids) {
    if (!S.filters.collection) return;
    try {
      const res = await api('/api/collections/remove', { method: 'POST', body: { id: S.filters.collection, ids: ids } });
      toast('已从合集移出 ' + res.removed + ' 部');
      S.selected.clear();
      refreshState(); loadVideos(false);
      if (S.detail) refreshDetail(S.detail.id);
    } catch (e) { toast('操作失败：' + e.message, true); }
  }

  $('#colPopList').addEventListener('click', e => {
    const edit = e.target.closest('[data-colgrpedit]');
    if (edit) { e.stopPropagation(); openColGroupRename(edit.dataset.colgrpedit); return; }
    const grp = e.target.closest('[data-colgrp]');
    if (grp) { toggleColGroup(grp.dataset.colgrp); return; }
    const b = e.target.closest('[data-cpcol]'); if (!b) return;
    const c = ((S.state && S.state.collections) || []).find(x => x.id === b.dataset.cpcol);
    addToCollectionById(b.dataset.cpcol, c ? c.name : '', S.cp.ids);
  });
  onImeInput($('#colPopSearch'), v => { S.colPopQuery = v; renderColPopList(); });
  $('#colPopSearch').addEventListener('keydown', e => { if (isImeKey(e)) return; if (e.key === 'Escape') closeColPop(); });
  $('#colPopCreate').addEventListener('click', () => createCollection($('#colPopInput').value, S.cp.ids));
  $('#colPopInput').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') { e.preventDefault(); createCollection(e.target.value, S.cp.ids); }
    else if (e.key === 'Escape') closeColPop();
  });
  document.addEventListener('mousedown', e => {
    if (!S.cp.open) return;
    const pop = $('#colPop'); if (pop.contains(e.target)) return;
    if (e.target.closest('#bbCol, [data-dact="col"]')) return;
    closeColPop();
  });
  window.addEventListener('resize', () => { if (S.cp.open) closeColPop(); });

  /* ================= 待归类工作台 ================= */
  async function openMarkMgr() { openModal('modalMarkMgr'); await renderMarkMgr(); }

  async function renderMarkMgr() {
    const body = $('#markMgrBody');
    try {
      const res = await api('/api/marks');
      const marks = res.marks || [];
      if (!marks.length) {
        body.innerHTML = '<p class="tip">当前没有待归类标记。所有【…】标记都已被规则识别，或在详情里处理完了。</p>';
        return;
      }
      body.innerHTML = '<p class="tip">以下标记没能被自动识别。点对应按钮会对<b>所有包含该标记的视频</b>批量生效（例如把「完整」全部设为版本代码）。</p><div class="tm-list">' + marks.map(m => `<div class="tagmgr-row">
        <span class="mk-name" title="${esc(m.name)}">${esc(m.name)}</span><span class="mk-count">${m.count} 部</span>
        <button class="tm-btn" data-mkact="tag" data-mk="${esc(m.name)}">转为标签</button>
        <button class="tm-btn" data-mkact="variantCode" data-mk="${esc(m.name)}">设为版本代码</button>
        <button class="tm-btn" data-mkact="batch" data-mk="${esc(m.name)}">设为批次</button>
        <button class="tm-btn" data-mkact="ignore" data-mk="${esc(m.name)}">忽略</button>
      </div>`).join('') + '</div>';
    } catch (e) { body.innerHTML = `<p class="tip">${esc(e.message)}</p>`; }
  }

  $('#markMgrBody').addEventListener('click', async e => {
    const b = e.target.closest('[data-mkact]'); if (!b) return;
    const mark = b.dataset.mk, act = b.dataset.mkact;
    try {
      const res = await api('/api/marks/resolve', { method: 'POST', body: { mark: mark, action: act } });
      const names = { tag: '转为标签', variantCode: '设为版本代码', batch: '设为批次', ignore: '忽略' };
      toast(`已处理标记「${mark}」× ${res.affected} 部（${names[act]}）`);
      refreshState(); loadVideos(false); renderMarkMgr();
    } catch (err) { toast('处理失败：' + err.message, true); }
  });

  /* ================= 页面内播放器（H.264 代理 / 原画直出） ================= */
  const pVideo = $('#pVideo'), pOverlay = $('#pOverlay'), pOverlayText = $('#pOverlayText'), pOverlaySub = $('#pOverlaySub');
  const pDialog = document.querySelector('#modalPlayer .player-dialog');
  const PLAYER_MOBILE_MQ = window.matchMedia('(max-width:1000px)');
  const isPlayerMobile = () => PLAYER_MOBILE_MQ.matches;
  function playerFsElement() { return document.fullscreenElement || document.webkitFullscreenElement || null; }
  // 手机全屏默认竖屏：进入全屏时尽量锁定竖屏方向（安卓 Chrome 等支持；不支持的浏览器静默忽略，不影响竖屏整屏布局）
  function lockPlayerPortrait() {
    try {
      const so = window.screen && window.screen.orientation;
      if (so && typeof so.lock === 'function') {
        const pr = so.lock('portrait');
        if (pr && pr.catch) pr.catch(() => {});
      }
    } catch (e) { /* ignore */ }
  }
  function unlockPlayerOrientation() {
    if (!isPlayerMobile()) return;
    try {
      const so = window.screen && window.screen.orientation;
      if (so && typeof so.unlock === 'function') so.unlock();
    } catch (e) { /* ignore */ }
  }
  function exitPlayerFullscreen() {
    unlockPlayerOrientation();
    const fsEl = playerFsElement(), mp = $('#modalPlayer');
    if (!fsEl || !mp || !(fsEl === mp || mp.contains(fsEl))) return;
    const fn = document.exitFullscreen || document.webkitExitFullscreen;
    if (!fn) return;
    playerFsExitAt = Date.now();
    try { const pr = fn.call(document); if (pr && pr.catch) pr.catch(() => {}); } catch (e) { /* ignore */ }
  }
  let playerFsExitAt = 0; // 程序主动退全屏的时刻（用于区分系统返回手势退全屏）
  // 系统返回手势退出全屏（安卓）：浏览器这一步只退全屏、不触发 history 后退，这里把播放器一并关掉；
  // 之后由统一的浮层历史管理（closeModal → syncOverlayHistory）回收历史占位，一步回到列表。
  function onPlayerFullscreenChange() {
    const mp = $('#modalPlayer');
    if (!mp || !mp.classList.contains('show')) return;
    if (playerFsElement()) return;
    if (Date.now() - playerFsExitAt < 1000) return;
    if (!isPlayerMobile()) return;
    closeModal('modalPlayer');
  }
  document.addEventListener('fullscreenchange', onPlayerFullscreenChange);
  document.addEventListener('webkitfullscreenchange', onPlayerFullscreenChange);
  // 手机全屏：播放中自动隐藏顶栏与右侧操作按钮，轻点画面重新出现并延时再隐藏
  let playerChromeTimer = 0;
  function playerChromeReveal() {
    const mp = $('#modalPlayer'); if (mp) mp.classList.remove('chrome-hidden');
    if (playerChromeTimer) { clearTimeout(playerChromeTimer); playerChromeTimer = 0; }
  }
  function playerChromeCanHide() {
    return isPlayerMobile() && !pVideo.paused && !pVideo.ended && pVideo.readyState >= 2 && pOverlay.hidden;
  }
  function playerChromeScheduleHide(ms) {
    if (playerChromeTimer) { clearTimeout(playerChromeTimer); playerChromeTimer = 0; }
    if (!isPlayerMobile()) return;
    playerChromeTimer = setTimeout(() => {
      playerChromeTimer = 0;
      const mp = $('#modalPlayer');
      if (!mp || !mp.classList.contains('show')) return;
      if (!playerChromeCanHide()) return; // 暂停 / 缓冲 / 加载浮层还在 → 保持显示
      mp.classList.add('chrome-hidden');
    }, ms == null ? 3000 : ms);
  }
  function playerChromePoke() {
    playerChromeReveal();
    if (playerChromeCanHide()) playerChromeScheduleHide(3000);
  }
  const playerModalEl = $('#modalPlayer');
  if (playerModalEl) {
    playerModalEl.addEventListener('pointerdown', () => playerChromePoke());
    playerModalEl.addEventListener('click', () => playerChromePoke());
  }
  document.addEventListener('fullscreenchange', () => { if (playerFsElement()) playerChromePoke(); });
  // 兜底：无论以何种方式进入播放器全屏，都保持竖屏
  document.addEventListener('fullscreenchange', () => {
    const fsEl = playerFsElement(), mp = $('#modalPlayer');
    if (fsEl && mp && (fsEl === mp || mp.contains(fsEl))) lockPlayerPortrait();
  });

  // 手机端：在「点播放」的同一手势内立即请求整屏全屏（隐藏地址栏/状态栏）；
  // 浏览器不支持（如 iPhone Safari）或被拒绝时，由 mobile.css 的整屏布局兜底，同样是全屏观感。
  function enterPlayerFullscreen() {
    if (!isPlayerMobile() || !pDialog || playerFsElement()) return;
    const fn = pDialog.requestFullscreen || pDialog.webkitRequestFullscreen;
    if (!fn) { lockPlayerPortrait(); return; }
    try {
      const pr = fn.call(pDialog);
      if (pr && pr.then) pr.then(lockPlayerPortrait, lockPlayerPortrait); // 全屏成功后再锁竖屏（规范要求全屏态下才允许锁方向）
      else lockPlayerPortrait();
    } catch (e) { lockPlayerPortrait(); }
  }

  function pOverlayShow(text, sub, isErr, spin) {
    playerChromeReveal(); // 加载 / 转码 / 出错时常显顶栏与操作按钮
    pOverlay.hidden = false;
    pOverlay.classList.toggle('err', !!isErr);
    $('#pSpin').style.display = (spin === false || isErr) ? 'none' : '';
    pOverlayText.textContent = text; pOverlaySub.textContent = sub || '';
    const cb = $('#pCancelProxy'); if (cb) cb.hidden = true;
  }
  function pOverlayHide() { pOverlay.hidden = true; }

  function stopPlayer(sendFinal) {
    playerChromeReveal();
    const P = S.player;
    if (sendFinal && P.id && pVideo.src && pVideo.currentTime > 0.5 && !pVideo.ended && pVideo.duration && isFinite(pVideo.duration)) {
      sendProgressReport(false, true);
    }
    P.token++;
    if (P.pollTimer) { clearInterval(P.pollTimer); P.pollTimer = null; }
    if (P.pendingProxy && P.id) {
      // 播放器关了但代理转码还在排队/进行：直接取消，不在后台空转占 GPU
      try { navigator.sendBeacon('/api/videos/' + encodeURIComponent(P.id) + '/proxy/cancel', new Blob(['{}'], { type: 'application/json' })); } catch (e) { /* ignore */ }
    }
    P.pendingProxy = false;
    P.id = null; P.item = null;
    try {
      pVideo.pause(); pVideo.removeAttribute('src'); pVideo.load();
    } catch (e) { /* ignore */ }
  }

  let playerQueueSeq = 0;
  function openPlayerQueue(ids, startId) {
    if (!ids || !ids.length) { toast('没有可播放的视频', true); return; }
    S.player.ids = ids.slice();
    S.player.idx = Math.max(0, ids.indexOf(startId));
    openModal('modalPlayer');
    enterPlayerFullscreen();
    playPlayerCurrent();
  }
  // 单条播放：先用当前页列表当初始队列（上一部/下一部立即可切换），随后异步扩展为全部筛选结果（跨页连续）
  function openPlayer(id) {
    const items = S.items || [];
    const ids = items.some(x => x.id === id) ? items.map(x => x.id) : [id];
    openPlayerQueue(ids, id);
    expandPlayerQueue(id);
  }
  async function expandPlayerQueue(startId) {
    const P = S.player, seq = ++playerQueueSeq;
    try {
      const res = await api('/api/ids?' + buildParams(true).toString() + '&scope=all');
      const ids = (res && res.ids) || [];
      if (seq !== playerQueueSeq || !P.id || !ids.length) return;
      const curId = P.id;
      if (!ids.includes(curId)) return; // 当前播放项不在筛选结果里（例如从详情跨筛选进入）→ 保持原队列
      P.ids = ids.slice();
      P.idx = ids.indexOf(curId);
      updatePlayerBar();
    } catch (e) { /* 保持当前页队列 */ }
  }
  // 卡片「播放」/ 标题点击 / 随机一部 / 详情主按钮：按「默认播放」设置走页面内播放器或 mpv 窗口
  function defaultPlay(id) {
    if (!id) return;
    if (S.playMode === 'mpv') playIds([id]); else openPlayer(id);
  }

  function updatePlayerBar() {
    const P = S.player; const it = P.item;
    $('#pQueuePos').textContent = P.ids.length > 1 ? `${P.idx + 1} / ${P.ids.length}` : '';
    $('#pPrev').disabled = P.idx <= 0;
    $('#pNext').disabled = P.idx >= P.ids.length - 1;
    if (!it) return;
    const roleEl = $('#pRole');
    if (it.role) { roleEl.style.display = ''; roleEl.textContent = it.role; } else { roleEl.style.display = 'none'; }
    const nameEl = $('#pName'); nameEl.textContent = it.title_zh || it.title || it.name; nameEl.title = it.name;
    const titleEl = $('#pTitle'); if (titleEl) { titleEl.textContent = it.title_zh || it.title || it.name; titleEl.title = it.name; }
    const st = $('#pStatus');
    if (it.status === 'watched') st.textContent = '✓ 已打卡';
    else if (it.status === 'watching') st.textContent = '看到 ' + fmtDur(it.progress);
    else st.textContent = '未看';
    $('#pFav').textContent = it.favorite ? '★ 已收藏' : '☆ 收藏';
    $('#pCheck').textContent = it.status === 'watched' ? '↺ 取消打卡' : '✓ 打卡';
    if (typeof loadPlayerSubs === 'function') loadPlayerSubs(P.id);
  }

  // ---- H.265/HEVC 直连能力：canPlayType 粗筛 + 内置 1 秒样片真实试播（防 Chrome「假支持」），结果按会话缓存 ----
  let _hevcCap = null;
  function hevcQuick(codec) {
    try { if (typeof MediaSource !== 'undefined' && MediaSource.isTypeSupported && MediaSource.isTypeSupported('video/mp4; codecs="' + codec + '"')) return true; } catch (e) { /* ignore */ }
    try { return pVideo.canPlayType('video/mp4; codecs="' + codec + '"') !== ''; } catch (e) { return false; }
  }
  function hevcCanary() {
    return new Promise(resolve => {
      let done = false;
      const v = document.createElement('video');
      const fin = ok => {
        if (done) return; done = true;
        try { v.removeAttribute('src'); v.load(); } catch (e) { /* ignore */ }
        resolve(ok);
      };
      v.muted = true; v.playsInline = true; v.preload = 'auto';
      v.onloadeddata = () => fin(true);
      v.oncanplay = () => fin(true);
      v.onerror = () => fin(false);
      setTimeout(() => fin(false), 8000);
      v.src = '/static/hevc-probe.mp4';
      try { const pr = v.play(); if (pr && pr.catch) pr.catch(() => {}); } catch (e) { /* ignore */ }
    });
  }
  async function hevcCap() {
    if (_hevcCap) return _hevcCap;
    try { const s = JSON.parse(sessionStorage.getItem('vl-hevc-cap') || 'null'); if (s && s.ok === true) { _hevcCap = s; return s; } } catch (e) { /* ignore */ }
    let ok = false;
    if (hevcQuick('hvc1.1.6.L93.B0')) {
      ok = await hevcCanary();
      if (!ok) ok = await hevcCanary(); // 偶发加载失败再试一次，避免整场会话误判为不能解
    }
    _hevcCap = { ok };
    // 只缓存「能解」；不能解多为临时失败，下次播放重新实测
    if (ok) { try { sessionStorage.setItem('vl-hevc-cap', JSON.stringify(_hevcCap)); } catch (e) { /* ignore */ } }
    return _hevcCap;
  }

  // startPlayerSrc：加载地址；传了 onFail 时，加载失败或 9 秒内没出首帧会回调 onFail（用于直连失败后降级）
  function startPlayerSrc(url, token, onFail) {
    pOverlayShow('缓冲中…', '', false, true);
    pVideo.src = url;
    let failTimer = 0;
    const clearFail = () => { if (failTimer) { clearTimeout(failTimer); failTimer = 0; } };
    const onReady = () => { clearFail(); if (token === S.player.token) pOverlayHide(); };
    pVideo.onloadeddata = onReady;
    pVideo.onplaying = onReady;
    pVideo.onerror = () => {
      if (token !== S.player.token) return;
      clearFail();
      if (onFail) onFail();
      else pOverlayShow('页面内播放失败', '该文件可能转码失败或浏览器不支持；请点击右上角「mpv 原画」播放。', true);
    };
    if (onFail) {
      // 直连看门狗：9 秒没出首帧 → 降级；若已拿到元数据（readyState>=1，正在缓冲，例如 4K 原片冷读较慢）再等 15 秒
      const arm = ms => {
        failTimer = setTimeout(() => {
          if (token !== S.player.token || pVideo.readyState >= 2) return;
          if (pVideo.readyState >= 1) { arm(15000); return; }
          try { pVideo.pause(); pVideo.removeAttribute('src'); pVideo.load(); } catch (e) { /* ignore */ }
          onFail();
        }, ms);
      };
      arm(9000);
    }
    try {
      const pr = pVideo.play();
      if (pr && pr.catch) pr.catch(() => { if (token === S.player.token && pVideo.readyState >= 2) pOverlayHide(); });
    } catch (e) { /* ignore */ }
  }

  // 代理转码（H.265 → H.264）兜底：浏览器不能解 HEVC，或直连/换封装都失败时使用
  async function playViaProxy(token, id, it, reason) {
    const P = S.player;
    if (it && it.proxy_ver > 0) {
      // 代理文件若被清掉（缓存清空/手动删除）会加载失败：自动重建一次
      startPlayerSrc(`/api/proxy/${encodeURIComponent(id)}?v=${it.proxy_ver}`, token, () => playViaProxy(token, id, null, 'proxy-missing'));
      return;
    }
    P.pendingProxy = true;
    pOverlayShow('正在生成页面播放版…', '浏览器不能直接解 H.265，首次播放需要转码（H.265 → H.264，显卡 NVENC 加速），通常 10–30 秒，之后再次播放即秒开。也可以点右上角「mpv 原画」立即观看。', false, true);
    const poll = async () => {
      if (token !== P.token) return;
      try {
        const st = await api(`/api/proxy/${encodeURIComponent(id)}/status`);
        if (token !== P.token) return;
        if (st.status === 'ready') {
          clearInterval(P.pollTimer); P.pollTimer = null;
          P.pendingProxy = false;
          if (P.item) P.item.proxy_ver = (P.item.proxy_ver || 0) + 1;
          updatePlayerBar();
          startPlayerSrc(`/api/proxy/${encodeURIComponent(id)}?v=${Date.now()}`, token);
        } else if (st.status === 'pending') {
          pOverlayShow(`正在转码 ${st.percent || 0}%`, 'H.265 → H.264 代理，显卡加速中…首次较慢，之后秒开；也可点右上角「mpv 原画」立即观看。', false, true);
          const cb = $('#pCancelProxy'); if (cb) cb.hidden = false;
        } else if (st.status === 'none') {
          // 尚未入队或已失败：尝试再次入队一次
          try { await api('/api/videos/' + encodeURIComponent(id) + '/proxy', { method: 'POST', body: {} }); }
          catch (e) { clearInterval(P.pollTimer); P.pollTimer = null; P.pendingProxy = false; pOverlayShow('无法生成页面播放版', e.message, true); }
        }
      } catch (e) {
        clearInterval(P.pollTimer); P.pollTimer = null; P.pendingProxy = false;
        pOverlayShow('转码状态获取失败', e.message + '（可点击右上角「mpv 原画」观看）', true);
      }
    };
    try { await api('/api/videos/' + encodeURIComponent(id) + '/proxy', { method: 'POST', body: { reason: reason || '' } }); }
    catch (e) { P.pendingProxy = false; pOverlayShow('无法生成页面播放版', e.message, true); return; }
    P.pollTimer = setInterval(poll, 800);
    await poll();
  }

  // 无损换封装（不重编码）：浏览器能解 HEVC，但原片是 hev1 标签 / moov 在尾部 / MKV、MOV 容器 / 音轨非 AAC
  async function playViaRemux(token, id, it) {
    const P = S.player;
    pOverlayShow('正在无损换封装…', 'H.265 画面不重编码，只整理成浏览器可直接播放的 MP4（通常 1–5 秒），之后秒开。', false, true);
    const playRemuxed = () => startPlayerSrc(`/api/remux/${encodeURIComponent(id)}?v=${Date.now()}`, token, () => playViaProxy(token, id, it, 'remux-failed'));
    const poll = async () => {
      if (token !== P.token) return;
      try {
        const st = await api(`/api/remux/${encodeURIComponent(id)}/status`);
        if (token !== P.token) return;
        if (st.status === 'ready') {
          clearInterval(P.pollTimer); P.pollTimer = null;
          playRemuxed();
        } else if (st.status === 'pending') {
          pOverlayShow('正在无损换封装…', '只换封装不重编码，画质无损；完成后直接播放并缓存。', false, true);
        } else if (st.status === 'none') {
          clearInterval(P.pollTimer); P.pollTimer = null;
          playViaProxy(token, id, it, 'remux-failed');
        }
      } catch (e) {
        clearInterval(P.pollTimer); P.pollTimer = null;
        playViaProxy(token, id, it, 'remux-failed');
      }
    };
    try {
      const r = await api('/api/videos/' + encodeURIComponent(id) + '/remux', { method: 'POST', body: {} });
      if (token !== P.token) return;
      if (r && r.status === 'ready') { playRemuxed(); return; }
    } catch (e) {
      // 换封装不可用（旧后端 / 远端安全模式等）→ 回退代理转码
      playViaProxy(token, id, it, 'remux-failed'); return;
    }
    P.pollTimer = setInterval(poll, 600);
    await poll();
  }

  // 取消正在进行的代理转码（不会回退到 libx264；取消后可点「mpv 原画」或稍后重试）
  const pCancelProxyBtn = $('#pCancelProxy');
  if (pCancelProxyBtn) pCancelProxyBtn.addEventListener('click', async () => {
    const P = S.player;
    if (P.pollTimer) { clearInterval(P.pollTimer); P.pollTimer = null; }
    if (P.id) { try { await api('/api/videos/' + encodeURIComponent(P.id) + '/proxy/cancel', { method: 'POST', body: {} }); } catch (e) { /* ignore */ } }
    P.pendingProxy = false;
    pOverlayShow('已取消转码', '可以点右上角「mpv 原画」立即观看，或稍后重新播放。', true, false);
  });

  async function playPlayerCurrent() {
    const P = S.player;
    const id = P.ids[P.idx]; if (!id) return;
    if (P.id && pVideo.currentTime > 1 && !pVideo.ended && pVideo.duration && isFinite(pVideo.duration)) sendProgressReport(false, true);
    P.token++;
    const token = P.token;
    if (P.pollTimer) { clearInterval(P.pollTimer); P.pollTimer = null; }
    P.id = id; P.item = null; P.ended = false;
    try { pVideo.pause(); pVideo.removeAttribute('src'); pVideo.load(); } catch (e) { /* ignore */ }
    pOverlayShow('加载中…', '', false, true);
    let it = null;
    try { it = (await api('/api/videos/' + encodeURIComponent(id))).item; }
    catch (e) { pOverlayShow('无法播放', e.message, true); return; }
    if (token !== P.token) return;
    P.item = it; updatePlayerBar();

    const ext = (it.ext || '').toLowerCase();
    const tag = (it.codec_tag || '').toLowerCase();
    if (it.codec === 'h264' && (ext === 'mp4' || ext === 'm4v')) {
      startPlayerSrc(`/api/orig/${encodeURIComponent(id)}`, token);
      return;
    }
    if ((it.codec === 'vp9' || it.codec === 'av1') && (ext === 'mp4' || ext === 'm4v')) {
      // VP9 / AV1 MP4：Chrome/Edge/Firefox 原生可解，先直连原片；解不了（如旧 Safari）再回退代理转码
      startPlayerSrc(`/api/orig/${encodeURIComponent(id)}`, token, () => playViaProxy(token, id, it, 'direct-failed'));
      return;
    }
    if (it.codec === 'hevc') {
      const cap = await hevcCap();
      if (token !== P.token) return;
      if (cap.ok) {
        // 浏览器能硬解 H.265：MP4 先直连原片；Safari 不认 hev1 标签时直接走无损换封装
        if ((ext === 'mp4' || ext === 'm4v') && (tag === 'hvc1' || tag === 'hev1')) {
          if (tag === 'hvc1' || hevcQuick('hev1.1.6.L93.B0')) {
            startPlayerSrc(`/api/orig/${encodeURIComponent(id)}`, token, () => playViaRemux(token, id, it));
            return;
          }
        }
        playViaRemux(token, id, it);
        return;
      }
    }
    await playViaProxy(token, id, it, it.codec === 'hevc' ? 'no-hevc' : 'other-codec');
  }

  let lastProgressAt = 0;
  function sendProgressReport(ended, keepalive) {
    const P = S.player, v = pVideo;
    if (!P.id || !v.duration || !isFinite(v.duration) || v.currentTime <= 0) return;
    const pos = v.currentTime, dur = v.duration;
    if (P.item) {
      if (ended || pos / dur >= 0.9) { P.item.status = 'watched'; P.item.progress = dur; }
      else if (pos >= 3 && P.item.status !== 'watched') { P.item.status = 'watching'; P.item.progress = pos; }
      updatePlayerBar();
    }
    const body = JSON.stringify({ position: pos, duration: dur, ended: !!ended });
    const url = '/api/videos/' + encodeURIComponent(P.id) + '/progress';
    if (keepalive && navigator.sendBeacon) {
      try { navigator.sendBeacon(url, new Blob([body], { type: 'application/json' })); return; } catch (e) { /* ignore */ }
    }
    api(url, { method: 'POST', body: body }).then(() => refreshState(false)).catch(() => {});
  }

  pVideo.addEventListener('timeupdate', () => {
    const P = S.player; if (!P.id || P.ended) return;
    const now = Date.now();
    if (now - lastProgressAt >= 2500 && pVideo.currentTime > 1) { lastProgressAt = now; sendProgressReport(false); }
  });
  pVideo.addEventListener('pause', () => {
    const P = S.player; if (!P.id || pVideo.ended || pVideo.currentTime < 1) return;
    sendProgressReport(false);
  });
  pVideo.addEventListener('ended', () => {
    const P = S.player; if (!P.id) return;
    P.ended = true;
    sendProgressReport(true);
    if (P.idx < P.ids.length - 1) { P.idx++; playPlayerCurrent(); }
    else { toast('已播放完队列最后一集（自动打卡）'); refreshState(false); }
  });
  // 手机全屏：起播/切集/拖动进度后显示控件并 3 秒后自动隐藏；暂停、播完常显
  pVideo.addEventListener('playing', () => playerChromePoke());
  pVideo.addEventListener('seeked', () => playerChromePoke());
  pVideo.addEventListener('pause', () => playerChromeReveal());
  pVideo.addEventListener('ended', () => playerChromeReveal());
  $('#pPrev').addEventListener('click', () => { const P = S.player; if (P.idx > 0) { P.idx--; playPlayerCurrent(); } });
  $('#pNext').addEventListener('click', () => { const P = S.player; if (P.idx < P.ids.length - 1) { P.idx++; playPlayerCurrent(); } });
  $('#pMpv').addEventListener('click', () => { if (S.player.id) playIds([S.player.id]); });
  $('#pFav').addEventListener('click', async () => {
    const P = S.player; if (!P.item) return;
    const val = !P.item.favorite;
    try {
      await api('/api/videos/' + encodeURIComponent(P.id) + '/favorite', { method: 'POST', body: { value: val } });
      P.item.favorite = val; patchVideo(P.id, { favorite: val }); updatePlayerBar(); refreshState();
    } catch (e) { toast('操作失败：' + e.message, true); }
  });
  $('#pCheck').addEventListener('click', async () => {
    const P = S.player; if (!P.item) return;
    const val = P.item.status !== 'watched';
    try {
      await api('/api/videos/' + encodeURIComponent(P.id) + '/checkin', { method: 'POST', body: { value: val } });
      P.item.status = val ? 'watched' : 'unwatched';
      P.item.progress = val ? P.item.duration : 0;
      patchVideo(P.id, { status: P.item.status, progress: P.item.progress });
      updatePlayerBar(); refreshState();
    } catch (e) { toast('操作失败：' + e.message, true); }
  });

  async function playCurrentResult() {
    if (!S.total) { toast('当前没有可播放的视频', true); return; }
    try {
      const res = await api('/api/ids?' + buildParams(true).toString() + '&scope=all');
      if (!res.ids || !res.ids.length) { toast('当前没有可播放的视频', true); return; }
      openPlayerQueue(res.ids, res.ids[0]);
    } catch (e) { toast('无法播放：' + e.message, true); }
  }


  /* ================= v4：重命名 / 删除 / 已移出库 ================= */
  let renameId = null;
  let deleteIds = [];

  function openRenameModal(id) {
    const it = getVideo(id);
    if (!it) { toast('视频不存在', true); return; }
    renameId = id;
    const ext = it.ext ? ('.' + it.ext) : '';
    const nm = it.name || '';
    const stem = (ext && nm.toLowerCase().endsWith(ext.toLowerCase())) ? nm.slice(0, -ext.length) : nm;
    $('#renameCur').textContent = nm;
    $('#renameExt').textContent = ext;
    $('#renameInput').value = stem;
    openModal('modalRename');
    setTimeout(() => { const inp = $('#renameInput'); inp.focus(); inp.select(); }, 30);
  }

  async function submitRename() {
    if (!renameId) return;
    const val = $('#renameInput').value.trim();
    if (!val) { toast('请输入新的文件名', true); $('#renameInput').focus(); return; }
    const btn = $('#btnRenameOk');
    btn.disabled = true;
    const oldId = renameId;
    try {
      if (S.player.id === oldId) closeModal('modalPlayer');
      const res = await api('/api/videos/' + encodeURIComponent(oldId) + '/rename', { method: 'POST', body: { name: val } });
      closeModal('modalRename');
      const item = res.item;
      toast('已重命名：' + item.name);
      if (S.detail && S.detail.id === oldId) S.detail = item;
      if (S.player && S.player.ids) {
        S.player.ids = S.player.ids.map(x => x === oldId ? item.id : x);
        if (S.player.id === oldId) { S.player.id = item.id; S.player.item = item; }
      }
      if (S.selected.has(oldId)) { S.selected.delete(oldId); S.selected.add(item.id); }
      refreshState(true);
      loadVideos(false);
      if (S.detail && S.detail.id === item.id && $('#modalDetail').classList.contains('show')) renderDetail();
    } catch (e) {
      toast('重命名失败：' + e.message, true);
    } finally {
      btn.disabled = false;
    }
  }

  function deleteMode() {
    const r = document.querySelector('input[name="delMode"]:checked');
    return r ? r.value : 'recycle';
  }

  function syncDeleteBtn() {
    const mode = deleteMode();
    $('#btnDeleteOk').textContent = mode === 'library' ? '仅移出库' : '移到回收站';
    const warn = $('#delWarn');
    if (warn) {
      if (mode === 'library') {
        warn.textContent = '仅从数据库移除索引，不会改动磁盘文件；原记录里的标签、打卡与进度会被清除，可在「已移出库」恢复。';
      } else {
        warn.textContent = '移动到回收站会修改磁盘上的真实文件（可在 Windows 回收站还原），请确认后再继续。';
      }
    }
  }

  async function openDeleteModal(ids) {
    const raw = (ids || []).filter(Boolean);
    if (!raw.length) { toast('没有可删除的视频', true); return; }
    // 跨页批量选择时当前页没有缓存，需按 id 逐个补全详情；
    // 上千部级别的「全选结果」不再逐条请求（会瞬间打出几千个请求），只按 id 计数确认。
    const bulk = raw.length > 120;
    const list = bulk
      ? raw.map(id => getVideo(id) || { id: id })
      : (await Promise.all(raw.map(async id => {
          const it = getVideo(id);
          if (it) return it;
          try { const r = await api('/api/videos/' + encodeURIComponent(id)); return r.item; }
          catch (e) { return null; }
        }))).filter(Boolean);
    if (!list.length) { toast('所选视频已不存在', true); return; }
    deleteIds = list.map(x => x.id);
    const many = list.length > 1;
    $('#delTitle').textContent = many ? ('删除 ' + list.length + ' 部视频') : '删除视频';
    if (bulk) {
      $('#delList').innerHTML = `<div class="del-more">已跨页选中 ${list.length} 部视频（数量较多，不逐条列出名称）</div>
        <div class="del-paths">将按下方方式处理全部 ${list.length} 部；删除前会自动保存一份快照，可在「备份」里恢复。</div>`;
    } else {
      const items = list.slice(0, 8).map(it => `<div class="del-item">
        <span class="del-name">${esc(it.role ? it.role + ' · ' : '')}${esc(it.title_zh || it.title || it.name)}</span>
        <span class="del-sub" title="${esc(it.path)}">${esc(it.name)}</span>
      </div>`).join('');
      const more = list.length > 8 ? `<div class="del-more">… 以及另外 ${list.length - 8} 部</div>` : '';
      const pathLine = many ? `首部路径：${esc(list[0].path)}` : esc(list[0].path);
      $('#delList').innerHTML = items + more + `<div class="del-paths">${pathLine}</div>`;
    }
    const first = document.querySelector('input[name="delMode"][value="recycle"]');
    if (first) first.checked = true;
    syncDeleteBtn();
    openModal('modalDelete');
  }

  async function submitDelete() {
    if (!deleteIds.length) return;
    const mode = deleteMode();
    const ids = deleteIds.slice();
    const btn = $('#btnDeleteOk');
    btn.disabled = true;
    if (S.player.id && ids.includes(S.player.id)) closeModal('modalPlayer');
    try {
      let failed = [];
      if (ids.length === 1) {
        await api('/api/videos/' + encodeURIComponent(ids[0]) + '/delete', { method: 'POST', body: { mode: mode } });
      } else {
        const res = await api('/api/videos/batch', { method: 'POST', body: { ids: ids, action: 'delete', mode: mode } });
        failed = res.failed || [];
      }
      closeModal('modalDelete');
      const failedIds = new Set(failed.map(f => f.id));
      const okCount = ids.filter(x => !failedIds.has(x)).length;
      if (mode === 'recycle') {
        toast('已移到回收站：' + okCount + ' 部' + (failed.length ? '；失败 ' + failed.length + ' 部（' + failed[0].error + '）' : ''));
      } else {
        toast('已从库中移除：' + okCount + ' 部（文件保留，可在侧栏「已移出库」恢复）' + (failed.length ? '；失败 ' + failed.length + ' 部' : ''));
      }
      ids.forEach(id => S.selected.delete(id));
      if (S.detail && ids.includes(S.detail.id)) { closeModal('modalDetail'); S.detail = null; }
      if (S.player && S.player.ids) {
        const removed = new Set(ids);
        S.player.ids = S.player.ids.filter(x => !removed.has(x));
        if (S.player.idx >= S.player.ids.length) S.player.idx = S.player.ids.length - 1;
      }
      deleteIds = [];
      refreshState(true);
      loadVideos(false);
      if ($('#modalIgnored').classList.contains('show')) renderIgnored();
    } catch (e) {
      toast('删除失败：' + e.message, true);
    } finally {
      btn.disabled = false;
    }
  }

  async function openIgnoredModal() {
    openModal('modalIgnored');
    await renderIgnored();
  }

  async function renderIgnored() {
    const body = $('#ignoredBody');
    body.innerHTML = '<div class="dloading">加载中…</div>';
    try {
      const res = await api('/api/ignored');
      const items = res.items || [];
      if (!items.length) {
        body.innerHTML = '<p class="tip">目前没有“仅从库中移除”的视频。在删除弹窗中选择「仅从库中移除，不删除文件」后会出现在这里，可一键恢复入库。</p>';
        return;
      }
      body.innerHTML = `<p class="tip">这些视频的文件仍在磁盘上，只是被排除在扫描之外。移出时原记录里的标签、打卡与进度已一并清除；点「恢复入库」会重新扫描并按文件名解析后加入视频库。</p>
        <div class="ign-row-head"><span>共 ${items.length} 部</span><button class="btn sm" id="ignRestoreAll">全部恢复入库</button></div>
        <div class="ign-list">` + items.map(it => `<div class="ign-row">
          <div class="ign-info"><div class="ign-name" title="${esc(it.path)}">${esc(it.name)}</div><div class="ign-path">${esc(it.path)}</div></div>
          <button class="btn sm" data-ign-restore="${esc(it.path)}">恢复入库</button>
        </div>`).join('') + '</div>';
    } catch (e) {
      body.innerHTML = `<p class="tip">${esc(e.message)}</p>`;
    }
  }

  async function restoreIgnored(paths) {
    try {
      const res = await api('/api/ignored/restore', { method: 'POST', body: paths ? { paths: paths } : {} });
      toast('已恢复 ' + res.restored + ' 部视频，正在重新扫描入库…');
      refreshState(true);
      renderIgnored();
    } catch (e) { toast('恢复失败：' + e.message, true); }
  }

  $('#btnRenameOk').addEventListener('click', submitRename);
  $('#renameInput').addEventListener('keydown', e => {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') { e.preventDefault(); submitRename(); }
  });
  $('#btnDeleteOk').addEventListener('click', submitDelete);
  $$('input[name="delMode"]').forEach(r => r.addEventListener('change', syncDeleteBtn));
  $('#openIgnored').addEventListener('click', openIgnoredModal);
  $('#ignoredBody').addEventListener('click', e => {
    if (e.target.id === 'ignRestoreAll') { restoreIgnored(null); return; }
    const b = e.target.closest('[data-ign-restore]');
    if (b) restoreIgnored([b.dataset.ignRestore]);
  });

  /* ================= 添加路径弹窗 ================= */
  async function loadBrowse(path) {
    try {
      const res = await api('/api/browse?path=' + encodeURIComponent(path || ''));
      S.browse = res;
      $('#browsePath').textContent = res.path || '此电脑';
      $('#pathInput').value = res.path || '';
      $('#driveList').innerHTML = (res.drives || []).map(d => `<span class="drive-chip" data-bpath="${esc(d)}">${esc(d)}</span>`).join('');
      if (!res.path) {
        $('#dirList').innerHTML = '<div class="dir-item" style="cursor:default;color:#8e99ac">请选择一个磁盘，或直接在上方输入完整路径</div>';
      } else if (!res.dirs.length) {
        $('#dirList').innerHTML = '<div class="dir-item" style="cursor:default;color:#8e99ac">该目录下没有子文件夹，可直接点击「添加并扫描」</div>';
      } else {
        $('#dirList').innerHTML = res.dirs.map(d => `<div class="dir-item" data-bpath="${esc(d.path)}"><span class="ico">▸</span><span>${esc(d.name)}</span></div>`).join('');
      }
    } catch (e) { toast(e.message, true); }
  }

  function openAddModal() {
    openModal('modalAdd');
    $('#pathInput').value = '';
    loadBrowse('');
  }

  $('#btnAddRoot').addEventListener('click', openAddModal);
  $('.browse').addEventListener('click', e => {
    const b = e.target.closest('[data-bpath]'); if (b) loadBrowse(b.dataset.bpath);
  });
  $('#browseUp').addEventListener('click', () => { if (S.browse && S.browse.path) loadBrowse(S.browse.parent || ''); });

  async function submitAdd() {
    const path = $('#pathInput').value.trim();
    if (!path) { toast('请先输入或选择文件夹路径', true); return; }
    try {
      await api('/api/roots', { method: 'POST', body: { path: path } });
      closeModal('modalAdd');
      toast('已添加路径，正在后台扫描并生成缩略图…');
      refreshState(true);
    } catch (e) { toast('添加失败：' + e.message, true); }
  }
  $('#btnPickThis').addEventListener('click', submitAdd);
  $('#pathInput').addEventListener('keydown', e => { if (isImeKey(e)) return; if (e.key === 'Enter') submitAdd(); });

  /* ================= 侧栏 / 顶栏事件 ================= */
  $('#nav').addEventListener('click', e => {
    const b = e.target.closest('.navi'); if (!b) return;
    const p = b.dataset.preset, f = S.filters;
    f.collection = '';
    if (p === 'all') { f.status = []; f.fav = false; f.later = false; f.untagged = false; f.hasMarks = false; }
    else if (p === 'fav') { f.fav = true; f.later = false; f.status = []; }
    else if (p === 'later') { f.later = true; f.fav = false; f.status = []; }
    else { f.status = [p]; f.fav = false; f.later = false; }
    applyFiltersChange();
  });
  $('#quickUntagged').addEventListener('click', () => { S.filters.untagged = !S.filters.untagged; applyFiltersChange(); });
  $('#quickMarks').addEventListener('click', () => { S.filters.hasMarks = !S.filters.hasMarks; applyFiltersChange(); });

  $('#rootTree').addEventListener('click', async e => {
    const del = e.target.closest('[data-delroot]');
    if (del) {
      e.stopPropagation();
      const rid = del.dataset.delroot;
      const root = currentRoots().find(r => r.id === rid);
      if (!window.confirm('移除路径「' + (root ? root.name : rid) + '」？\n\n只会从视频库索引中移除，磁盘上的视频文件不会被删除；该路径下的收藏、打卡、进度与标签记录会一起清除。')) return;
      try {
        await api('/api/roots/' + encodeURIComponent(rid), { method: 'DELETE' });
        if (S.filters.root === rid) { S.filters.root = ''; S.filters.subs = []; }
        toast('已移除路径');
        S.page = 1; syncHash(false);
        refreshState(true);
      } catch (err) { toast('移除失败：' + err.message, true); }
      return;
    }
    const ttw = e.target.closest('[data-ttw]');
    if (ttw) {
      const k = ttw.dataset.ttw;
      S.subFocus = { attr: 'ttw', val: k };
      S.subOpen[k] = !ttw.classList.contains('open');
      renderRootTree();
      return;
    }
    const more = e.target.closest('[data-submore]');
    if (more) { S.subMore[more.dataset.submore] = true; renderRootTree(); return; }
    const sub = e.target.closest('[data-sub]');
    if (sub) {
      const p = sub.dataset.sub;
      const holder = sub.closest('[data-subtree]');
      const rid = (holder && holder.dataset.subtree) || S.filters.root;
      S.subFocus = { attr: 'sub', val: p };
      const picked = subSelectToggle(S.filters.subs, p);
      if (picked) S.subOpen[subNodeKey(rid, p)] = true; // 选中即展开，方便继续向下细分
      applyFiltersChange();
      return;
    }
    const item = e.target.closest('.root-item');
    if (!item) return;
    const rid = item.dataset.root;
    if (S.filters.root === rid) { S.filters.root = ''; S.filters.subs = []; }
    else { S.filters.root = rid; S.filters.subs = []; }
    applyFiltersChange();
  });

  const subFilterInput = $('#subFilter');
  if (subFilterInput) {
    // 中文/日文输入法组字期间不搜索，上屏后再出结果；搜索框在 #rootTree 外，重绘目录树不丢焦点
    onImeInput(subFilterInput, v => {
      S.subQuery = v;
      if (S.filters.root) renderRootTree();
    });
    subFilterInput.addEventListener('keydown', e => {
      if (e.key !== 'Escape' || isImeKey(e)) return;
      if (!subFilterInput.value) return;
      e.stopPropagation();
      subFilterInput.value = ''; S.subQuery = ''; renderRootTree();
    });
  }

  const qInput = $('#q');
  let qTimer = null;
  // 中文/日文输入法组字期间不触发搜索，上屏后再防抖
  onImeInput(qInput, () => {
    clearTimeout(qTimer);
    qTimer = setTimeout(() => { S.filters.q = qInput.value; applyFiltersChange(); }, 250);
  });
  $('#sortSel').addEventListener('change', () => {
    S.sort = $('#sortSel').value;
    S.dir = SORT_DEFAULT_DIR[S.sort] || 'asc';
    viewChanged();
  });
  $('#btnDir').addEventListener('click', () => { S.dir = S.dir === 'asc' ? 'desc' : 'asc'; viewChanged(); });
  $('#pageSizeSel').addEventListener('change', () => {
    const n = parseInt($('#pageSizeSel').value, 10);
    S.pageSize = PAGE_SIZES.includes(n) ? n : 48;
    viewChanged();
  });
  $('#btnFilters').addEventListener('click', () => { S.filtersOpen = !S.filtersOpen; syncControls(); });
  $('#btnPlayAll').addEventListener('click', playCurrentResult);
  $('#btnMpvAll').addEventListener('click', () => playByFilter('all'));
  $('#btnRandom').addEventListener('click', randomPlay);
  $('#btnBatch').addEventListener('click', () => {
    S.batch = !S.batch;
    if (!S.batch) S.selected.clear();
    syncControls(); renderCards(); renderBatchBar();
  });
  $('#btnRescan').addEventListener('click', async () => {
    try {
      await api('/api/rescan', { method: 'POST', body: {} });
      toast('已开始重新扫描'); refreshState(false);
    } catch (e) { toast('扫描失败：' + e.message, true); }
  });

  /* ================= 空间占用弹窗 ================= */
  let storageSeq = 0;
  function openStorage() {
    openModal('modalStorage');
    const body = $('#storageBody');
    body.innerHTML = '<div class="dloading">正在统计空间占用…</div>';
    const my = ++storageSeq;
    api('/api/storage').then(res => {
      if (my !== storageSeq) return;
      S.storage = res;
      renderStorage();
    }).catch(e => {
      if (my !== storageSeq) return;
      body.innerHTML = '<div class="dloading">统计失败：' + esc(e.message) + '</div>';
    });
  }
  function storageDirRow(x, maxBytes, rootBytes) {
    const w = maxBytes > 0 ? (x.bytes / maxBytes * 100) : 0;
    const share = rootBytes > 0 ? (x.bytes / rootBytes * 100).toFixed(1) : '0.0';
    return `<div class="st-dir" title="${esc(x.name)} · ${x.count} 部 · ${fmtSize(x.bytes)} · 占该路径 ${share}%">
      <span class="st-dname">${esc(x.name)}</span>
      <span class="st-dbar"><i style="width:${w.toFixed(2)}%"></i></span>
      <span class="st-dbytes">${fmtSize(x.bytes)}</span>
      <span class="st-dcount">${x.count} 部</span>
    </div>`;
  }
  function renderStorage() {
    const d = S.storage, body = $('#storageBody');
    if (!d) return;
    const total = d.totalBytes || 0, roots = d.roots || [], count = d.totalCount || 0;
    let h = `<div class="st-sum"><div><b>${fmtSize(total)}</b><span>全库合计</span></div>
      <span>${count} 部 · ${roots.length} 个路径</span></div>`;
    if (!roots.length) { body.innerHTML = h + '<div class="dloading">还没有入库的视频</div>'; return; }
    h += '<div class="st-list">';
    roots.forEach((r, idx) => {
      const bytes = r.bytes || 0, pct = total > 0 ? bytes / total * 100 : 0;
      const pctTxt = (pct > 0 && pct < 0.1 ? '<0.1' : pct.toFixed(1)) + '%';
      const avg = r.count > 0 ? bytes / r.count : 0;
      const dirs = r.dirs || [];
      const top = dirs.slice(0, 12), rest = dirs.slice(12);
      const restBytes = rest.reduce((s, x) => s + (x.bytes || 0), 0);
      const restCount = rest.reduce((s, x) => s + (x.count || 0), 0);
      const maxDir = dirs.length ? (dirs[0].bytes || 0) : 0;
      const showPath = r.path && r.path !== r.name;
      h += `<section class="st-root">
        <div class="st-head">
          <span class="st-idx">${idx + 1}</span>
          <span class="st-name" title="${esc(r.name)}">${esc(r.name)}</span>
          ${showPath ? `<span class="st-path" title="${esc(r.path)}">${esc(r.path)}</span>` : '<span class="st-path"></span>'}
          <span class="st-size">${fmtSize(bytes)}</span>
          <span class="st-pct">${pctTxt}</span>
        </div>
        <div class="st-bar" role="img" aria-label="占全库 ${pctTxt}"><i style="width:${pct.toFixed(2)}%"></i></div>
        <div class="st-meta"><span>${r.count || 0} 部</span><span>平均 ${fmtSize(avg)}</span>${dirs.length ? `<span>${dirs.length} 个文件夹</span>` : ''}</div>
        ${dirs.length ? `<details class="st-dirs"><summary>查看文件夹占用（共 ${dirs.length} 个，按大小排序）</summary><div class="st-dirlist">` +
          top.map(x => storageDirRow(x, maxDir, bytes)).join('') +
          (rest.length ? `<div class="st-dir-more">其余 ${rest.length} 个目录 · ${restCount} 部 · ${fmtSize(restBytes)}</div>` : '') +
          `</div></details>` : ''}
      </section>`;
    });
    h += '</div><p class="tip">按已入库视频文件的实际大小统计，同一视频只计一次；占比为各路径（或文件夹）占全库（或所属路径）空间的比例。文件夹按该路径下的相对文件夹归并，直接放在根目录里的文件计入「（根目录）」。重新扫描或增删视频后重新打开本窗口即可刷新。</p>';
    body.innerHTML = h;
  }
  $('#btnStorage').addEventListener('click', openStorage);

  /* ================= 弹窗关闭 / 键盘 ================= */
  $$('[data-close]').forEach(b => b.addEventListener('click', () => closeModal(b.dataset.close)));
  $$('.modal').forEach(m => m.addEventListener('mousedown', e => { if (e.target === m) closeModal(m.id); }));
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape') {
      const hadModal = $$('.modal.show').length > 0;
      $$('.modal.show').forEach(m => closeModal(m.id));
      closeTagPop(); closeColPop();
      // <1280px 时筛选面板是浮层，Esc 也能收起（有弹窗时先关弹窗，再按一次收面板）
      if (!hadModal && S.filtersOpen && window.innerWidth < 1280) { S.filtersOpen = false; syncControls(); }
    }
    if (e.key === '/' && document.activeElement && !['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement.tagName)) {
      if ($$('.modal.show').length || S.tp.open) return;
      e.preventDefault(); qInput.focus();
    }
  });

  // 卡片键盘操作：每张卡只占 1 个 Tab 停靠点（操作条按钮与「＋标签」默认 tabindex=-1）
  // 卡片上：Enter = 播放 / Space = 打开详情（批量模式下两者都切换选中）；↓ 或 → 进入操作条
  // 操作条内：←/→ 在按钮间移动，↑ 或 Esc 回到卡片，Tab 直接去下一张卡
  function cardActs(card) {
    return Array.prototype.slice.call(card.querySelectorAll('.wbar .act, .addtag'));
  }
  function focusCardAct(card, idx) {
    const acts = cardActs(card); if (!acts.length) return;
    idx = Math.max(0, Math.min(acts.length - 1, idx));
    acts.forEach((b, i) => { b.tabIndex = i === idx ? 0 : -1; });
    acts[idx].focus();
  }
  $('#grid').addEventListener('keydown', e => {
    const card = e.target.closest ? e.target.closest('.card') : null;
    if (!card) return;
    if (e.target === card) {
      const id = card.dataset.id;
      if (e.key === 'Enter') { e.preventDefault(); if (S.batch) toggleSelect(id); else defaultPlay(id); }
      else if (e.key === ' ') { e.preventDefault(); if (S.batch) toggleSelect(id); else openDetail(id); }
      else if (e.key === 'ArrowDown' || e.key === 'ArrowRight') { e.preventDefault(); focusCardAct(card, 0); }
      return;
    }
    if (!e.target.closest('.wbar') && !e.target.classList.contains('addtag')) return;
    const acts = cardActs(card), i = acts.indexOf(e.target);
    if (i < 0) return;
    if (e.key === 'ArrowRight') { e.preventDefault(); focusCardAct(card, (i + 1) % acts.length); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); focusCardAct(card, (i - 1 + acts.length) % acts.length); }
    else if (e.key === 'ArrowUp' || e.key === 'Escape') { e.preventDefault(); card.focus(); }
  });
  // 操作条 roving tabindex：只有当前聚焦的按钮 tabIndex=0；焦点离开这张卡的操作条后全部恢复 -1
  $('#grid').addEventListener('focusin', e => {
    const b = e.target.closest && e.target.closest('.card .wbar .act, .card .addtag');
    if (!b) return;
    cardActs(b.closest('.card')).forEach(x => { x.tabIndex = x === b ? 0 : -1; });
  });
  $('#grid').addEventListener('focusout', e => {
    const b = e.target.closest && e.target.closest('.card .wbar .act, .card .addtag');
    if (!b) return;
    const card = b.closest('.card'), to = e.relatedTarget;
    if (!to || to === card || !card.contains(to)) cardActs(card).forEach(x => { x.tabIndex = -1; });
  });

  window.addEventListener('popstate', e => {
    // 浮层占位被返回手势弹掉：只关最上层浮层，保留列表原有筛选与滚动位置
    if (onOverlayPopState(e)) return;
    loadFromHash();
  });
  window.addEventListener('hashchange', () => { /* popstate 已处理；手动改 hash 时兜底 */ });

  /* ================= 主题切换（玄夜 / 极光 / 拿铁 / 粗野 / 暖墨 / 墨夜 / 星舰 / 跃迁） ================= */
  const THEMES = {
    latte:    { name: '拿铁',   color: '#eff1f5' },
    brutal:   { name: '粗野',   color: '#fff3d1' },
    obsidian: { name: '玄夜',   color: '#09090b' },
    aurora:   { name: '极光',   color: '#070912' },
    warm:     { name: '暖墨',   color: '#F3F0E9' },
    ink:      { name: '墨夜',   color: '#131211' },
    scifi:    { name: '星舰',   color: '#03060f' },
    warp:     { name: '跃迁',   color: '#060314' },
    cinema:   { name: '放映厅', color: '#0c0806' },
    carousel: { name: '环形放映台', color: '#06070c' },
    wall:     { name: '竖幕海报流', color: '#0b0708' },
    bento:    { name: '磁贴拼贴墙', color: '#090b0f' },
    mission:  { name: '指挥中心', color: '#04090f' },
    split:    { name: '分屏放映室', color: '#0a0907' }
  };

  /* ---- 跃迁主题专属：顶部全宽指挥舱（品牌 + 主筛选 Tab 条 + 时钟），并配合 CSS 把侧栏变成抽屉 ---- */
  let warpClockTimer = null;
  function setupWarpDecor() {
    if ($('#warpDeck')) return;
    const main = $('.main'), nav = $('#nav'); if (!main || !nav) return;
    const deck = document.createElement('div');
    deck.className = 'warp-deck'; deck.id = 'warpDeck';
    deck.innerHTML =
      '<div class="wd-brand"><span class="wd-orb" aria-hidden="true"><i></i></span>' +
      '<span class="wd-name">视频库<b>WARP</b></span></div>' +
      '<div class="wd-tabs" id="wdTabs" role="tablist" aria-label="快捷筛选"></div>' +
      '<div class="wd-meta"><span class="wd-dot" aria-hidden="true"></span><span class="wd-sys">SYS ONLINE</span><b id="wdClock">--:--</b></div>';
    const tb = main.querySelector('.topbar');
    if (tb) main.insertBefore(deck, tb); else main.appendChild(deck);
    const tabs = deck.querySelector('#wdTabs');
    $$('#nav [data-preset]').forEach(orig => {
      const ni = orig.querySelector('.ni');
      const svg = ni ? ni.querySelector('svg') : null;
      const label = ni ? ni.textContent.trim() : '全部视频';
      const cnt = orig.querySelector('b') ? orig.querySelector('b').textContent : '0';
      const btn = document.createElement('button');
      btn.type = 'button'; btn.className = 'wd-tab'; btn.dataset.preset = orig.dataset.preset || '';
      btn.innerHTML = '<span class="wd-ic">' + (svg ? svg.outerHTML : '') + '</span><span class="wd-txt">' + esc(label) + '</span><b>' + esc(cnt) + '</b>';
      btn.addEventListener('click', () => {
        const o = document.querySelector('#nav [data-preset="' + (orig.dataset.preset || '') + '"]');
        if (o) o.click();
      });
      tabs.appendChild(btn);
    });
    const syncTabs = () => {
      $$('#nav [data-preset]').forEach(orig => {
        const t = tabs.querySelector('.wd-tab[data-preset="' + (orig.dataset.preset || '') + '"]'); if (!t) return;
        const on = orig.classList.contains('on');
        t.classList.toggle('on', on);
        t.setAttribute('aria-selected', on ? 'true' : 'false');
        const b = orig.querySelector('b'), tb = t.querySelector('b');
        if (b && tb) tb.textContent = b.textContent;
      });
    };
    const mo = new MutationObserver(syncTabs);
    $$('#nav [data-preset]').forEach(o => mo.observe(o, { attributes: true, attributeFilter: ['class'], subtree: true, childList: true, characterData: true }));
    deck._sync = syncTabs;
    syncTabs();
  }
  function updateWarpClock() {
    const el = $('#wdClock'); if (!el) return;
    const d = new Date(), p = n => String(n).padStart(2, '0');
    el.textContent = p(d.getHours()) + ':' + p(d.getMinutes());
  }
  function applyWarpDecor(on) {
    if (on) {
      setupWarpDecor();
      const dk = $('#warpDeck'); if (dk && dk._sync) dk._sync();
      updateWarpClock();
      if (!warpClockTimer) warpClockTimer = setInterval(updateWarpClock, 15000);
    } else {
      if (warpClockTimer) { clearInterval(warpClockTimer); warpClockTimer = null; }
      const app = $('#app');
      if (app && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
    }
  }

  /* ---- 星舰主题专属：顶部全息 HUD 读数条（只在 data-theme="scifi" 时显示，其余主题完全隐藏） ---- */
  let scifiClockTimer = null;
  function setupScifiDecor() {
    if ($('#scifiHero')) return;
    const main = $('.main'); if (!main) return;
    const hero = document.createElement('div');
    hero.className = 'scifi-hero'; hero.id = 'scifiHero';
    hero.innerHTML =
      '<div class="sh-emblem" aria-hidden="true"><i></i><i></i><i></i></div>' +
      '<div class="sh-title-wrap"><div class="sh-title">VIDEO DECK <span>//</span> 全息媒体舱</div>' +
      '<div class="sh-sub">HOLO ARCHIVE TERMINAL · LOCAL LIBRARY</div></div>' +
      '<div class="sh-readouts">' +
        '<div class="sh-cell"><span class="sh-k">检索结果</span><b class="sh-v" id="shCount">—</b></div>' +
        '<div class="sh-cell"><span class="sh-k">链路状态</span><b class="sh-v ok" id="shStatus">ONLINE</b></div>' +
        '<div class="sh-cell"><span class="sh-k">舰内时间</span><b class="sh-v mono" id="shClock">--:--:--</b></div>' +
      '</div>';
    main.insertBefore(hero, main.firstChild);
    const syncCount = () => {
      const c = $('#countText'), n = $('#shCount'); if (!c || !n) return;
      const raw = (c.textContent || '').replace(/\s+/g, ' ').trim();
      const m = raw.match(/共\s*[\d,]+\s*部/);
      n.textContent = m ? m[0] : (raw || '—');
    };
    const syncStatus = () => {
      const st = $('#scanText'), n = $('#shStatus'); if (!st || !n) return;
      const txt = (st.textContent || '').trim();
      if (txt) { n.textContent = txt; n.className = 'sh-v warn'; }
      else { n.textContent = 'ONLINE'; n.className = 'sh-v ok'; }
    };
    const mo = new MutationObserver(() => { syncCount(); syncStatus(); });
    const ct = $('#countText'), stx = $('#scanText');
    if (ct) mo.observe(ct, { childList: true, characterData: true, subtree: true });
    if (stx) mo.observe(stx, { childList: true, characterData: true, subtree: true });
    hero._sync = () => { syncCount(); syncStatus(); };
  }
  function updateScifiClock() {
    const el = $('#shClock'); if (!el) return;
    const d = new Date(), p = n => String(n).padStart(2, '0');
    el.textContent = p(d.getHours()) + ':' + p(d.getMinutes()) + ':' + p(d.getSeconds());
  }
  function applyScifiDecor(on) {
    if (on) {
      setupScifiDecor();
      const h = $('#scifiHero'); if (h && h._sync) h._sync();
      updateScifiClock();
      if (!scifiClockTimer) scifiClockTimer = setInterval(updateScifiClock, 1000);
    } else if (scifiClockTimer) {
      clearInterval(scifiClockTimer); scifiClockTimer = null;
    }
  }
  /* ================= 放映厅主题（cinema）：全宽银幕 Hero + 横向胶片长廊 + 顶部 Lightbox 导航条 ================= */
  let cinemaClockTimer = null;
  let cinemaPrevFilters = null;
  let cinemaScrollTimer = null;
  function isCinemaTheme() { return document.documentElement.getAttribute('data-theme') === 'cinema'; }

  // 把某张卡片的标题/元信息/标签/缩略图/收藏态同步到银幕 Hero
  function cinemaHeroUpdate(card, hero, grid) {
    if (!card || !hero || !card.isConnected) return;
    hero._card = card;
    hero.classList.remove('is-empty');
    const cards = grid ? Array.prototype.slice.call(grid.querySelectorAll('.card')) : [];
    const idx = cards.indexOf(card), total = cards.length;
    const titleEl = card.querySelector('.song');
    hero.querySelector('#chTitle').textContent = titleEl ? titleEl.textContent : '';
    const origEl = card.querySelector('.song-orig');
    const origBox = hero.querySelector('#chOrig');
    origBox.textContent = origEl ? origEl.textContent : '';
    origBox.style.display = origEl ? '' : 'none';
    const metaEl = card.querySelector('.meta');
    hero.querySelector('#chMeta').innerHTML = metaEl ? metaEl.innerHTML : '';
    const chips = [];
    card.querySelectorAll('.tags > *').forEach(n => {
      if (n.classList.contains('addtag')) return;
      const txt = ((n.dataset && n.dataset.tag) || n.textContent || '').replace(/[×＋+]/g, '').trim();
      if (!txt) return;
      let cls = 'ch-vc';
      if (n.classList.contains('tag')) cls = 'ch-tag';
      else if (n.classList.contains('flag')) cls = 'ch-flag';
      else if (n.classList.contains('variant-badge')) cls = 'ch-vb';
      else if (n.classList.contains('markbadge')) cls = 'ch-mark';
      chips.push('<span class="ch-chip ' + cls + '">' + esc(txt) + '</span>');
    });
    hero.querySelector('#chTags').innerHTML = chips.join('');
    const img = card.querySelector('.thumb img');
    const src = img ? (img.getAttribute('src') || '') : '';
    const bd = hero.querySelector('#chBackdrop');
    if (src) {
      bd.style.backgroundImage = 'url("' + src + '")';
      hero.classList.remove('no-bg');
    } else {
      bd.style.backgroundImage = '';
      hero.classList.add('no-bg');
    }
    hero.querySelector('#chIdx').textContent = idx >= 0 ? ('第 ' + (idx + 1) + ' 部 · 共 ' + total + ' 部') : ('共 ' + total + ' 部');
    hero.querySelector('#chNo').textContent = idx >= 0 ? String(idx + 1).padStart(2, '0') : '--';
    hero.querySelector('#chTot').textContent = '/ ' + String(total).padStart(2, '0');
    const fb = card.querySelector('.wbar [data-act="fav"], .mact [data-act="fav"]');
    const on = !!(fb && fb.classList.contains('on'));
    const favBtn = hero.querySelector('#chFav');
    favBtn.classList.toggle('on', on);
    favBtn.textContent = on ? '★' : '☆';
    favBtn.title = on ? '取消收藏' : '收藏';
    favBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    if (hero._hl && hero._hl !== card) hero._hl.classList.remove('cn-focus');
    hero._hl = card; card.classList.add('cn-focus');
  }

  function setupCinemaDecor() {
    if ($('#cinemaMarquee')) return;
    const main = $('.main'), content = $('.content'), grid = $('#grid');
    if (!main || !content || !grid) return;

    /* 1) 顶部 Lightbox 导航条（品牌 + 主筛选文字导航 + ON AIR / 时钟） */
    const bar = document.createElement('div');
    bar.className = 'cinema-marquee'; bar.id = 'cinemaMarquee';
    bar.innerHTML =
      '<div class="cm-brand"><span class="cm-reel" aria-hidden="true"></span>' +
        '<span class="cm-name">视频库<em>放映厅</em></span></div>' +
      '<nav class="cm-nav" id="cmNav" role="tablist" aria-label="快捷筛选"></nav>' +
      '<div class="cm-right"><span class="cm-onair"><i></i>ON AIR</span><b class="cm-clock" id="cmClock">--:--</b></div>';
    main.insertBefore(bar, main.firstChild);
    const tabs = bar.querySelector('#cmNav');
    $$('#nav [data-preset]').forEach(orig => {
      const ni = orig.querySelector('.ni');
      const label = ni ? ni.textContent.trim() : '全部视频';
      const b = document.createElement('button');
      b.type = 'button'; b.className = 'cm-tab'; b.dataset.preset = orig.dataset.preset || '';
      b.innerHTML = '<span class="cm-t">' + esc(label) + '</span><b>0</b>';
      b.addEventListener('click', () => {
        const o = document.querySelector('#nav [data-preset="' + (orig.dataset.preset || '') + '"]');
        if (o) o.click();
      });
      tabs.appendChild(b);
    });
    const syncTabs = () => {
      $$('#nav [data-preset]').forEach(orig => {
        const t = tabs.querySelector('.cm-tab[data-preset="' + (orig.dataset.preset || '') + '"]'); if (!t) return;
        const on = orig.classList.contains('on');
        t.classList.toggle('on', on);
        t.setAttribute('aria-selected', on ? 'true' : 'false');
        const b = orig.querySelector('b'), tb = t.querySelector('b');
        if (b && tb) tb.textContent = b.textContent;
      });
    };
    const moTabs = new MutationObserver(syncTabs);
    $$('#nav [data-preset]').forEach(o => moTabs.observe(o, { attributes: true, attributeFilter: ['class'], subtree: true, childList: true, characterData: true }));
    bar._sync = syncTabs;
    syncTabs();

    /* 2) 全宽银幕 Hero + 胶片长廊控件 */
    const hero = document.createElement('section');
    hero.className = 'cinema-hero'; hero.id = 'cinemaHero';
    hero.innerHTML =
      '<div class="ch-backdrop" id="chBackdrop" aria-hidden="true"></div>' +
      '<div class="ch-fade" aria-hidden="true"></div>' +
      '<div class="ch-body">' +
        '<div class="ch-kicker"><span class="ch-live"><i></i>NOW SHOWING</span><span class="ch-idx" id="chIdx">—</span></div>' +
        '<h2 class="ch-title" id="chTitle">—</h2>' +
        '<div class="ch-orig" id="chOrig"></div>' +
        '<div class="ch-meta" id="chMeta"></div>' +
        '<div class="ch-tags" id="chTags"></div>' +
        '<div class="ch-actions">' +
          '<button type="button" class="ch-btn gold" id="chPlay"><span aria-hidden="true">▶</span>立即放映</button>' +
          '<button type="button" class="ch-btn" id="chDetail">详情</button>' +
          '<button type="button" class="ch-btn" id="chReveal">打开文件夹</button>' +
          '<button type="button" class="ch-btn icon" id="chFav" title="收藏" aria-label="收藏">☆</button>' +
        '</div>' +
      '</div>' +
      '<div class="ch-slate" aria-hidden="true"><b id="chNo">--</b><span id="chTot">/ 00</span><i class="ch-sprocket"></i></div>';
    content.insertBefore(hero, grid);

    const prevBtn = document.createElement('button');
    prevBtn.type = 'button'; prevBtn.className = 'cinema-arrow prev'; prevBtn.id = 'cmPrev'; prevBtn.setAttribute('aria-label', '向左浏览'); prevBtn.textContent = '‹';
    const nextBtn = document.createElement('button');
    nextBtn.type = 'button'; nextBtn.className = 'cinema-arrow next'; nextBtn.id = 'cmNext'; nextBtn.setAttribute('aria-label', '向右浏览'); nextBtn.textContent = '›';
    content.appendChild(prevBtn); content.appendChild(nextBtn);
    const stepStrip = dir => {
      const card = grid.querySelector('.card');
      const w = card ? card.getBoundingClientRect().width + 18 : 340;
      grid.scrollBy({ left: dir * w * 2.4, behavior: 'smooth' });
    };
    prevBtn.addEventListener('click', () => stepStrip(-1));
    nextBtn.addEventListener('click', () => stepStrip(1));

    const actIn = (card, act) => {
      const b = card.querySelector('.wbar [data-act="' + act + '"], .mact [data-act="' + act + '"]');
      if (b) b.click();
    };
    $('#chPlay').addEventListener('click', () => { const c = hero._card; if (c && c.isConnected) actIn(c, 'play'); });
    $('#chDetail').addEventListener('click', () => { const c = hero._card; if (c && c.isConnected) actIn(c, 'detail'); });
    $('#chReveal').addEventListener('click', () => { const c = hero._card; if (c && c.isConnected) actIn(c, 'reveal'); });
    $('#chFav').addEventListener('click', () => {
      const c = hero._card;
      if (c && c.isConnected) {
        actIn(c, 'fav');
        setTimeout(() => { if (hero._card && hero._card.isConnected) cinemaHeroUpdate(hero._card, hero, grid); }, 160);
      }
    });

    grid.addEventListener('mouseover', e => {
      if (!isCinemaTheme()) return;
      const c = e.target.closest('.card');
      if (c && c !== hero._card) cinemaHeroUpdate(c, hero, grid);
    });
    grid.addEventListener('focusin', e => {
      if (!isCinemaTheme()) return;
      const c = e.target.closest('.card');
      if (c && c !== hero._card) cinemaHeroUpdate(c, hero, grid);
    });
    grid.addEventListener('click', e => {
      const c = e.target.closest('.card');
      if (c) setTimeout(() => { if (isCinemaTheme() && hero._card === c && c.isConnected) cinemaHeroUpdate(c, hero, grid); }, 180);
    });
    // 横向滚轮 → 胶片横向移动；到底后再交还页面滚动
    grid.addEventListener('wheel', e => {
      if (!isCinemaTheme() || e.ctrlKey || e.shiftKey) return;
      if (grid.scrollWidth <= grid.clientWidth + 4) return;
      const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      if (!d) return;
      const max = grid.scrollWidth - grid.clientWidth;
      const right = d > 0;
      if ((right && grid.scrollLeft >= max - 1) || (!right && grid.scrollLeft <= 1)) return;
      e.preventDefault();
      grid.scrollLeft += d;
    }, { passive: false });

    const syncArrows = () => {
      const max = grid.scrollWidth - grid.clientWidth;
      const empty = !grid.querySelector('.card');
      prevBtn.classList.toggle('off', empty || grid.scrollLeft <= 2);
      nextBtn.classList.toggle('off', empty || grid.scrollLeft >= max - 2);
      prevBtn.style.display = nextBtn.style.display = empty ? 'none' : '';
    };
    const placeArrows = () => {
      const gr = grid.getBoundingClientRect(), cr = content.getBoundingClientRect();
      if (!gr.height) return;
      const y = Math.max(0, gr.top - cr.top + Math.min(96, gr.height * 0.3));
      prevBtn.style.top = nextBtn.style.top = Math.round(y) + 'px';
    };
    const refreshArrows = () => { syncArrows(); placeArrows(); };

    grid.addEventListener('scroll', () => {
      if (!isCinemaTheme()) return;
      syncArrows();
      clearTimeout(cinemaScrollTimer);
      cinemaScrollTimer = setTimeout(() => {
        const cards = grid.querySelectorAll('.card'); if (!cards.length) return;
        const r = grid.getBoundingClientRect();
        const cx = r.left + Math.min(r.width * 0.4, 380);
        let best = null, bd = Infinity;
        cards.forEach(c => {
          const cr = c.getBoundingClientRect();
          const d = Math.abs(cr.left + cr.width / 2 - cx);
          if (d < bd) { bd = d; best = c; }
        });
        if (best && best !== hero._card) cinemaHeroUpdate(best, hero, grid);
      }, 150);
    }, { passive: true });

    let refillT = 0;
    new MutationObserver(() => {
      if (!isCinemaTheme()) return;
      clearTimeout(refillT);
      refillT = setTimeout(() => {
        const first = grid.querySelector('.card');
        if (!first) { hero.classList.add('is-empty'); refreshArrows(); return; }
        const cur = hero._card;
        cinemaHeroUpdate((cur && cur.isConnected) ? cur : first, hero, grid);
        refreshArrows();
      }, 70);
    }).observe(grid, { childList: true });
    requestAnimationFrame(refreshArrows);

    /* 3) 筛选抽屉遮罩（桌面端：筛选面板当右侧抽屉用） */
    const mask = document.createElement('div');
    mask.className = 'cn-facet-mask'; mask.id = 'cnFacetMask';
    mask.innerHTML = '<button type="button" class="cn-facet-x" id="cnFacetX" title="关闭筛选" aria-label="关闭筛选">✕ 关闭筛选</button>';
    const app = $('#app');
    (app || document.body).appendChild(mask);
    mask.addEventListener('click', () => { if (S.filtersOpen) { S.filtersOpen = false; syncControls(); } });

    window.addEventListener('resize', () => { if (isCinemaTheme()) refreshArrows(); });
    bar._refresh = refreshArrows;
  }

  function updateCinemaClock() {
    const el = $('#cmClock'); if (!el) return;
    const d = new Date(), p = n => String(n).padStart(2, '0');
    el.textContent = p(d.getHours()) + ':' + p(d.getMinutes());
  }

  function applyCinemaDecor(on) {
    const app = $('#app');
    if (on) {
      setupCinemaDecor();
      const bar = $('#cinemaMarquee');
      if (bar) { if (bar._sync) bar._sync(); if (bar._refresh) bar._refresh(); }
      updateCinemaClock();
      if (!cinemaClockTimer) cinemaClockTimer = setInterval(updateCinemaClock, 20000);
      // 进入放映厅：默认收起筛选抽屉，把银幕与胶片长廊完整让出来（记住原状态，切走时还原）
      if (cinemaPrevFilters === null) cinemaPrevFilters = !!S.filtersOpen;
      if (S.filtersOpen) { S.filtersOpen = false; syncControls(); }
      if (app && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
      const grid = $('#grid'), hero = $('#cinemaHero');
      if (grid && hero) {
        const cards = grid.querySelectorAll('.card');
        if (cards.length) cinemaHeroUpdate(hero._card && hero._card.isConnected ? hero._card : cards[0], hero, grid);
        else hero.classList.add('is-empty');
      }
    } else {
      if (cinemaClockTimer) { clearInterval(cinemaClockTimer); cinemaClockTimer = null; }
      if (app && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
      if (cinemaPrevFilters !== null) {
        const want = cinemaPrevFilters; cinemaPrevFilters = null;
        if (S.filtersOpen !== want) { S.filtersOpen = want; syncControls(); }
      }
      const hero = $('#cinemaHero');
      if (hero && hero._hl) { hero._hl.classList.remove('cn-focus'); hero._hl = null; }
    }
  }

  /* ==========================================================================
     五套新布局主题（环形放映台 / 竖幕海报流 / 磁贴拼贴墙 / 指挥中心 / 分屏放映室）
     公用外壳 + 每套各自的内容构建 / 重建 / 交互
     ========================================================================== */
  const LAYOUT_THEMES = { carousel: '环形放映台', wall: '竖幕海报流', bento: '磁贴拼贴墙', mission: '指挥中心', split: '分屏放映室' };
  const LAYOUT_THEME_IDS = Object.keys(LAYOUT_THEMES);
  let layPrevFilters = null;
  let layClockTimer = null;

  function layIs(id) { return document.documentElement.getAttribute('data-theme') === id; }
  function layAct(id, act) {
    const el = (S.cards && S.cards.get(id)) || document.querySelector('#grid .card[data-id="' + String(id).replace(/"/g, '\\"') + '"]');
    if (!el) return false;
    const b = el.querySelector('.wbar [data-act="' + act + '"], .mact [data-act="' + act + '"]');
    if (b) { b.click(); return true; }
    return false;
  }
  // 批量模式下把 S.selected 的选中态同步到各布局主题的自绘卡片/行（真实 .card 在隐藏的 #grid 里）
  function laySyncSelection() {
    if (!document.documentElement.classList.contains('layout-theme')) return;
    const sel = S.selected || new Set();
    $$('.lw-card').forEach(c => c.classList.toggle('is-sel', sel.has(c.dataset.id)));
    $$('.lbt').forEach(c => c.classList.toggle('is-sel', sel.has(c.dataset.id)));
    const items = S.items || [];
    $$('.lm-row, .lm-q, .sp-row').forEach(r => {
      const it = items[+r.dataset.i];
      r.classList.toggle('is-sel', !!(it && sel.has(it.id)));
    });
  }
  function layTitleOf(it) { return it.title_zh || it.title || it.name || '未命名'; }
  function laySubOf(it) { return (it.title_zh && it.title) ? it.title : (it.name || ''); }
  function layDurOf(it) { return it.duration > 0 ? fmtDur(it.duration) : '--:--'; }
  function laySizeOf(it) { return it.size > 0 ? fmtSize(it.size) : ''; }
  function layHue(id) { let h = 0; const s = String(id || 'v'); for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) % 360; return h; }
  function layThumb(it) { return it.has_thumb ? '<img loading="lazy" decoding="async" src="/api/thumb/' + encodeURIComponent(it.id) + '?v=' + (it.thumb_ver || 0) + '" alt="" onerror="this.remove()">' : ''; }
  function layArt(it, cls) { return '<div class="lay-art' + (cls ? ' ' + cls : '') + '" style="--h:' + layHue(it.id) + '">' + layThumb(it) + '<span class="lay-noimg">▶</span></div>'; }
  function setLayArt(el, it) {
    if (!el) return;
    el.style.setProperty('--h', layHue(it.id));
    el.innerHTML = layThumb(it) + '<span class="lay-noimg">▶</span>';
  }
  function layStatusPill(it) {
    if (it.status === 'watched') return '<span class="lay-st watched">✓ 已看</span>';
    if (it.status === 'watching') return '<span class="lay-st watching">看到 ' + layDurOf({ duration: it.progress || 0 }) + '</span>';
    return '<span class="lay-st new">未看</span>';
  }
  function layChipsHTML(it, withStatus) {
    const parts = [];
    if (it.role) parts.push('<span class="lay-chip">' + esc(it.role) + '</span>');
    if (it.quality) parts.push('<span class="lay-chip mono">' + esc(it.quality) + '</span>');
    if (it.fps) parts.push('<span class="lay-chip mono">' + Math.round(it.fps) + 'fps</span>');
    if (it.duration > 0) parts.push('<span class="lay-chip mono">' + layDurOf(it) + '</span>');
    if (it.size > 0) parts.push('<span class="lay-chip mono">' + laySizeOf(it) + '</span>');
    (it.tags || []).slice(0, 3).forEach(t => parts.push('<span class="lay-chip">' + esc(t) + '</span>'));
    if (withStatus !== false) parts.push(layStatusPill(it));
    return parts.join('');
  }
  function layClockText() { const d = new Date(), p = n => String(n).padStart(2, '0'); return p(d.getHours()) + ':' + p(d.getMinutes()) + ':' + p(d.getSeconds()); }
  function layUpdateClock() { const el = $('#lbClock'); if (el) el.textContent = layClockText(); }
  function observePreset(cb) {
    const mo = new MutationObserver(cb);
    $$('#nav [data-preset]').forEach(o => mo.observe(o, { attributes: true, attributeFilter: ['class'] }));
    cb();
  }
  function syncPresetChips(box) {
    if (!box) return;
    $$('[data-preset]', box).forEach(c => {
      const on = !!document.querySelector('#nav .navi.on[data-preset="' + c.dataset.preset + '"]');
      c.classList.toggle('on', on);
    });
  }

  // 公用外壳：顶部品牌/筛选条 + 筛选抽屉遮罩（懒创建一次，仅 layout-theme 下显示）
  function ensureLayoutChrome() {
    const main = $('.main');
    if (main && !$('#layBar')) {
      const bar = document.createElement('div');
      bar.className = 'lay-bar'; bar.id = 'layBar';
      bar.innerHTML =
        '<div class="lb-brand"><span class="lb-orb" aria-hidden="true"><i></i></span><span class="lb-name">视频库<em id="lbThemeName">布局</em></span></div>' +
        '<nav class="lb-nav" id="lbNav" role="tablist" aria-label="快捷筛选"></nav>' +
        '<div class="lb-right"><span class="lb-sys"><i></i><em id="lbOnline">ONLINE</em></span><b class="lb-clock" id="lbClock">--:--:--</b></div>';
      main.insertBefore(bar, main.firstChild);
      const tabs = bar.querySelector('#lbNav');
      $$('#nav [data-preset]').forEach(orig => {
        const ni = orig.querySelector('.ni');
        const label = ni ? ni.textContent.trim() : '全部视频';
        const b = document.createElement('button');
        b.type = 'button'; b.className = 'lb-tab'; b.dataset.preset = orig.dataset.preset || '';
        b.innerHTML = '<span class="lb-t">' + esc(label) + '</span><b>0</b>';
        b.addEventListener('click', () => { const o = document.querySelector('#nav [data-preset="' + (orig.dataset.preset || '') + '"]'); if (o) o.click(); });
        tabs.appendChild(b);
      });
      const syncTabs = () => {
        $$('#nav [data-preset]').forEach(orig => {
          const t = tabs.querySelector('.lb-tab[data-preset="' + (orig.dataset.preset || '') + '"]'); if (!t) return;
          const on = orig.classList.contains('on');
          t.classList.toggle('on', on); t.setAttribute('aria-selected', on ? 'true' : 'false');
          const b = orig.querySelector('b'), tb = t.querySelector('b');
          if (b && tb) tb.textContent = b.textContent;
        });
        const st = $('#scanText'), onl = $('#lbOnline');
        if (st && onl) {
          const txt = (st.textContent || '').trim();
          onl.textContent = txt ? 'SCANNING' : 'ONLINE';
          if (onl.parentNode) onl.parentNode.classList.toggle('warn', !!txt);
        }
      };
      const mo = new MutationObserver(syncTabs);
      $$('#nav [data-preset]').forEach(o => mo.observe(o, { attributes: true, attributeFilter: ['class'], subtree: true, childList: true, characterData: true }));
      const st = $('#scanText'); if (st) mo.observe(st, { childList: true, characterData: true, subtree: true });
      bar._sync = syncTabs; syncTabs();
    }
    const app = $('#app');
    if (app && !$('#layFacetMask')) {
      const mask = document.createElement('div');
      mask.className = 'lay-facet-mask'; mask.id = 'layFacetMask';
      mask.innerHTML = '<button type="button" class="lay-facet-x" id="layFacetX" title="关闭筛选" aria-label="关闭筛选">✕ 关闭筛选</button>';
      app.appendChild(mask);
      mask.addEventListener('click', () => { if (S.filtersOpen) { S.filtersOpen = false; syncControls(); } });
    }
  }
  let layActiveId = '';
  function layEnterTheme(id, name) {
    ensureLayoutChrome();
    const bar = $('#layBar');
    if (bar) { const tn = $('#lbThemeName'); if (tn) tn.textContent = name; if (bar._sync) bar._sync(); }
    layUpdateClock();
    if (!layClockTimer) layClockTimer = setInterval(layUpdateClock, 1000);
    // 从普通主题进入（或布局主题之间切换）：记住筛选面板原状态并收起；已在布局主题内无需重复记录
    if (layActiveId !== id) {
      if (layPrevFilters === null) layPrevFilters = !!S.filtersOpen;
      if (S.filtersOpen) { S.filtersOpen = false; syncControls(); }
      layActiveId = id;
    }
    const app = $('#app');
    if (app && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
  }
  function layLeaveTheme(id) {
    if (layActiveId !== id) return; // 只有当前生效的布局主题离开时才还原
    layActiveId = '';
    if (layClockTimer) { clearInterval(layClockTimer); layClockTimer = null; }
    const app = $('#app');
    if (app && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
    if (layPrevFilters !== null) {
      const want = layPrevFilters; layPrevFilters = null;
      if (S.filtersOpen !== want) { S.filtersOpen = want; syncControls(); }
    }
  }
  function layScrollRow(cont, row) {
    if (!cont || !row) return;
    const cr = cont.getBoundingClientRect(), rr = row.getBoundingClientRect();
    if (rr.top < cr.top) cont.scrollTop -= (cr.top - rr.top) + 4;
    else if (rr.bottom > cr.bottom) cont.scrollTop += (rr.bottom - cr.bottom) + 4;
  }
  function observeGridRebuild(cb) {
    let t = 0;
    const g = $('#grid'); if (!g) return;
    new MutationObserver(() => { clearTimeout(t); t = setTimeout(cb, 70); }).observe(g, { childList: true });
  }

  /* ============================ 环形放映台（carousel） ============================ */
  let carIdx = 0, carSelId = '', carReady = false, carFlipTimer = 0;
  function setupCarouselDecor() {
    if (carReady) return; carReady = true;
    const content = $('.content'), grid = $('#grid'); if (!content || !grid) return;
    const prev = document.createElement('button');
    prev.type = 'button'; prev.className = 'car-arrow prev'; prev.id = 'carPrev'; prev.setAttribute('aria-label', '上一部'); prev.textContent = '‹';
    const next = document.createElement('button');
    next.type = 'button'; next.className = 'car-arrow next'; next.id = 'carNext'; next.setAttribute('aria-label', '下一部'); next.textContent = '›';
    const info = document.createElement('section');
    info.className = 'car-info'; info.id = 'carInfo';
    info.innerHTML =
      '<div class="car-kicker"><i></i>NOW SHOWING · <b id="carPos">01 / 00</b></div>' +
      '<h2 class="car-title" id="carTitle">—</h2>' +
      '<div class="car-sub" id="carSub"></div>' +
      '<div class="car-meta" id="carMeta"></div>' +
      '<div class="car-acts">' +
        '<button type="button" class="car-btn gold" data-cact="play"><span>▶</span>立即播放</button>' +
        '<button type="button" class="car-btn" data-cact="detail">详情</button>' +
        '<button type="button" class="car-btn" data-cact="fav" id="carFav">☆ 收藏</button>' +
        '<button type="button" class="car-btn" data-cact="reveal">打开文件夹</button>' +
      '</div>';
    const strip = document.createElement('div');
    strip.className = 'car-strip'; strip.id = 'carStrip';
    content.insertBefore(prev, content.firstChild);
    content.insertBefore(next, content.firstChild);
    const empty = $('#empty'), pager = $('#pager');
    content.insertBefore(info, empty || pager || null);
    content.insertBefore(strip, empty || pager || null);

    prev.addEventListener('click', () => carSet(carIdx - 1));
    next.addEventListener('click', () => carSet(carIdx + 1));
    strip.addEventListener('click', e => { const b = e.target.closest('.car-thumb'); if (b) carSet(+b.dataset.i); });
    info.addEventListener('click', e => {
      const b = e.target.closest('[data-cact]'); if (!b) return;
      const it = (S.items || [])[carIdx]; if (!it) return;
      const act = b.dataset.cact;
      layAct(it.id, act);
      if (act === 'fav') setTimeout(() => { const cur = (S.items || [])[carIdx]; if (cur && layIs('carousel')) carFillInfo(cur); }, 220);
    });
    // 点击侧边封面 → 转到中间（不直接播放）；点中间卡的播放条按钮不拦截
    grid.addEventListener('click', e => {
      if (!layIs('carousel') || S.batch) return;
      const c = e.target.closest('.card'); if (!c) return;
      const cs = Array.from(grid.querySelectorAll('.card'));
      const idx = cs.indexOf(c);
      if (idx >= 0 && idx !== carIdx && !e.target.closest('.wbar .act')) { e.stopPropagation(); e.preventDefault(); carSet(idx); }
    }, true);
    grid.addEventListener('mousemove', e => {
      if (!layIs('carousel')) return;
      // 系统开了「减少动态效果」时不做 3D 跟随倾斜（否则去掉过渡后会生硬跳动）
      if (window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      const r = grid.getBoundingClientRect(); if (!r.width || !r.height) return;
      const x = (e.clientX - r.left) / r.width - 0.5, y = (e.clientY - r.top) / r.height - 0.5;
      grid.style.setProperty('--cry', (x * 6).toFixed(2) + 'deg');
      grid.style.setProperty('--crx', (-y * 4).toFixed(2) + 'deg');
    });
    grid.addEventListener('mouseleave', () => { grid.style.setProperty('--cry', '0deg'); grid.style.setProperty('--crx', '0deg'); });
    let wt = 0;
    content.addEventListener('wheel', e => {
      if (!layIs('carousel')) return;
      const now = Date.now(); if (now - wt < 240) return;
      const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      if (!d) return;
      wt = now; e.preventDefault();
      carSet(carIdx + (d > 0 ? 1 : -1));
    }, { passive: false });
    window.addEventListener('keydown', e => {
      if (!layIs('carousel')) return;
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      if ($$('.modal.show').length || S.filtersOpen) return;
      const ae = document.activeElement;
      if (ae && /INPUT|TEXTAREA|SELECT/.test(ae.tagName)) return;
      e.preventDefault(); e.stopPropagation();
      carSet(carIdx + (e.key === 'ArrowRight' ? 1 : -1));
    }, true);
    window.addEventListener('resize', () => { if (layIs('carousel')) carRender(); });
    observeGridRebuild(() => { if (layIs('carousel')) carRebuild(); });
  }
  function carFillInfo(it) {
    const pos = $('#carPos'); if (pos) pos.textContent = String(carIdx + 1).padStart(2, '0') + ' / ' + String((S.items || []).length).padStart(2, '0');
    const t = $('#carTitle'); if (t) t.textContent = layTitleOf(it);
    const sb = $('#carSub'); if (sb) sb.textContent = [laySubOf(it), it.author, it.song].filter(Boolean).join(' · ');
    const m = $('#carMeta'); if (m) m.innerHTML = layChipsHTML(it);
    const fav = $('#carFav');
    if (fav) { fav.textContent = it.favorite ? '★ 已收藏' : '☆ 收藏'; fav.classList.toggle('on', !!it.favorite); }
    const rootEl = document.documentElement;
    if (rootEl) {
      rootEl.style.setProperty('--cc1', 'hsl(' + layHue(it.id) + ' 82% 60%)');
      rootEl.style.setProperty('--cc2', 'hsl(' + ((layHue(it.id) + 55) % 360) + ' 78% 56%)');
    }
  }
  function carRebuild() {
    const grid = $('#grid'); if (!grid) return;
    const cards = Array.from(grid.querySelectorAll('.card'));
    const items = S.items || [];
    const info = $('#carInfo'), strip = $('#carStrip');
    if (!cards.length || !items.length) {
      carIdx = 0;
      if (info) info.classList.add('is-empty');
      if (strip) strip.innerHTML = '';
      return;
    }
    if (info) info.classList.remove('is-empty');
    let idx = carSelId ? items.findIndex(x => x.id === carSelId) : -1;
    if (idx < 0) { idx = Math.min(carIdx, items.length - 1); if (idx < 0) idx = 0; carIdx = idx; carSelId = items[idx].id; }
    else carIdx = idx;
    if (strip) {
      strip.innerHTML = items.map((it, i) =>
        '<button type="button" class="car-thumb' + (i === carIdx ? ' on' : '') + '" data-i="' + i + '" title="' + esc(layTitleOf(it)) + '">' +
        '<span class="lay-art" style="--h:' + layHue(it.id) + '">' + layThumb(it) + '</span></button>').join('');
    }
    carRender();
    // 翻卷：换页重建后整台环形舞台做一次入场（切换封面 carSet 只走 carRender，不会触发）
    const content = $('.content');
    if (content && Date.now() - layPageFlipAt < 2500) {
      content.classList.remove('is-pgflip'); void content.offsetWidth; content.classList.add('is-pgflip');
      clearTimeout(carFlipTimer); carFlipTimer = setTimeout(() => content.classList.remove('is-pgflip'), 900);
    }
  }
  function carRender() {
    const grid = $('#grid'); if (!grid) return;
    const cards = Array.from(grid.querySelectorAll('.card'));
    const items = S.items || [];
    if (!cards.length) return;
    const W = Math.min(window.innerWidth * 0.46, 620);
    cards.forEach((el, i) => {
      const d = i - carIdx, sgn = Math.sign(d), ad = Math.abs(d);
      let x = 0, z = 0, ry = 0, s = 1, op = 1;
      if (ad === 0) { x = 0; z = 70; s = 1; }
      else if (ad === 1) { x = sgn * W * 0.62; z = -150; ry = -sgn * 42; s = 0.86; op = 0.9; }
      else if (ad === 2) { x = sgn * W * 1.0; z = -360; ry = -sgn * 52; s = 0.74; op = 0.5; }
      else if (ad === 3) { x = sgn * W * 1.27; z = -540; ry = -sgn * 56; s = 0.66; op = 0.2; }
      else { x = sgn * W * 1.46; z = -680; s = 0.62; op = 0; }
      el.style.transform = 'translate(-50%,-50%) translateX(' + x.toFixed(1) + 'px) translateZ(' + z + 'px) rotateY(' + ry + 'deg) scale(' + s + ')';
      el.style.opacity = op;
      el.style.zIndex = String(100 - ad);
      el.classList.toggle('car-on', ad === 0);
      el.style.pointerEvents = ad > 3 ? 'none' : '';
      const it = items[i];
      if (it) el.style.setProperty('--cg', 'hsl(' + layHue(it.id) + ' 85% 62%)');
    });
    const it = items[carIdx];
    if (it) carFillInfo(it);
    const strip = $('#carStrip');
    if (strip) {
      $$('.car-thumb', strip).forEach((b, i) => b.classList.toggle('on', i === carIdx));
      const on = strip.querySelector('.car-thumb.on');
      if (on) strip.scrollTo({ left: on.offsetLeft - strip.clientWidth / 2 + on.offsetWidth / 2, behavior: 'smooth' });
    }
  }
  function carSet(i) {
    const n = (S.items || []).length; if (!n) return;
    carIdx = ((i % n) + n) % n;
    carSelId = S.items[carIdx].id;
    carRender();
  }
  // 离开环形放映台时必须清掉 carRender 写在卡片/网格上的内联样式（transform / opacity / z-index /
  // pointer-events / --cg）以及 car-on 类。否则切回经典主题后，这些卡片还带着 3D 位移与低透明度，
  // 在普通网格里散落、叠在顶栏与筛选面板上，页面看起来像"错乱"。
  function carCleanup() {
    const grid = $('#grid'); if (!grid) return;
    grid.style.removeProperty('--cry'); grid.style.removeProperty('--crx');
    Array.from(grid.children).forEach(el => {
      if (!el.classList || !el.classList.contains('card')) return;
      el.style.transform = '';
      el.style.opacity = '';
      el.style.zIndex = '';
      el.style.pointerEvents = '';
      el.style.removeProperty('--cg');
      el.classList.remove('car-on');
    });
  }
  function applyCarouselDecor(on) {
    if (on) {
      setupCarouselDecor();
      layEnterTheme('carousel', '环形放映台');
      const g = $('#grid');
      if (g) { g.style.setProperty('--cry', '0deg'); g.style.setProperty('--crx', '0deg'); }
      carRebuild();
    } else { carCleanup(); layLeaveTheme('carousel'); }
  }

  /* ============================ 竖幕海报流（wall） ============================ */
  let wallReady = false, wallColsN = 0, wallFlipTimer = 0;
  function wallColsFor(w) { return w < 620 ? 3 : (w < 1080 ? 4 : 5); }
  function lwTile(it) {
    const fav = !!it.favorite, watched = it.status === 'watched';
    const h = layHue(it.id);
    return '<div class="lw-slot"><article class="lw-card" data-id="' + esc(it.id) + '" style="--h:' + h + ';--cg:hsl(' + h + ' 85% 60%)">' +
      layArt(it) +
      (it.quality ? '<span class="lw-badge l">' + esc(it.quality) + '</span>' : '') +
      '<span class="lw-badge r">' + layDurOf(it) + '</span>' +
      (fav ? '<span class="lw-fav" title="已收藏">★</span>' : '') +
      '<div class="lw-ov"><h3 class="lw-t">' + esc(layTitleOf(it)) + '</h3><div class="lw-m"><i></i>' + esc(it.author || it.role || '未知作者') + '</div></div>' +
      '<div class="lw-hov"><span class="lw-playb">▶</span>' +
        '<div class="lw-acts">' +
          '<button type="button" class="lw-act' + (fav ? ' on' : '') + '" data-lw="fav">' + (fav ? '★ 已收藏' : '★ 收藏') + '</button>' +
          '<button type="button" class="lw-act' + (watched ? ' done' : '') + '" data-lw="checkin">' + (watched ? '✓ 已看' : '✓ 打卡') + '</button>' +
          '<button type="button" class="lw-act" data-lw="detail">详情</button>' +
          '<button type="button" class="lw-act" data-lw="reveal">文件夹</button>' +
        '</div></div>' +
      '</article></div>';
  }
  // 布局主题的翻页手势：键盘 ← → 翻页（wall/bento 另支持鼠标滚轮），与底部翻页条按钮等价。
  // · carousel 不参与：它的滚轮 / 方向键已经用于在环形封面间切换影片（carSet）。
  // · mission / split 不劫持滚轮：这两套内部有滚动列表（候选列表 / 节目单）。
  // 弹窗、筛选抽屉、侧栏抽屉打开或输入框聚焦时不拦截。
  let layoutPagerNavBound = false;
  function bindLayoutPagerNav() {
    if (layoutPagerNavBound) return; layoutPagerNavBound = true;
    const flipTheme = () => {
      const t = document.documentElement.getAttribute('data-theme');
      return (t === 'wall' || t === 'bento' || t === 'mission' || t === 'split') ? t : '';
    };
    const canFlip = () => {
      if (!flipTheme()) return false;
      if ($$('.modal.show').length || S.filtersOpen || S.tp.open) return false;
      const app = $('#app'); if (app && app.classList.contains('mnav-open')) return false;
      const ae = document.activeElement;
      if (ae && /INPUT|TEXTAREA|SELECT/.test(ae.tagName)) return false;
      return true;
    };
    let wt = 0;
    window.addEventListener('wheel', e => {
      if (!canFlip() || window.innerWidth <= 1000) return; // 窄屏页面可上下滚动，不劫持滚轮
      const t = flipTheme();
      if (t !== 'wall' && t !== 'bento') return; // 指挥中心 / 分屏放映室内部有滚动列表，滚轮留给列表
      const now = Date.now(); if (now - wt < 420) return;
      const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
      if (!d || Math.abs(d) < 4) return;
      wt = now; e.preventDefault();
      gotoPage(S.page + (d > 0 ? 1 : -1));
    }, { passive: false });
    window.addEventListener('keydown', e => {
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      if (!canFlip()) return;
      e.preventDefault(); e.stopPropagation();
      gotoPage(S.page + (e.key === 'ArrowRight' ? 1 : -1));
    }, true);
  }
  function setupWallDecor() {
    if (wallReady) return; wallReady = true;
    const content = $('.content'), grid = $('#grid'); if (!content || !grid) return;
    bindLayoutPagerNav();
    const wall = document.createElement('div');
    wall.className = 'lwall'; wall.id = 'lwall';
    wall.innerHTML = '<div class="lwall-cols" id="lwallCols"></div>';
    content.insertBefore(wall, grid);
    const cols = $('#lwallCols');
    cols.addEventListener('click', e => {
      const card = e.target.closest('.lw-card'); if (!card) return;
      const id = card.dataset.id;
      const btn = e.target.closest('[data-lw]');
      const act = btn ? btn.dataset.lw : 'play';
      layAct(id, act);
      if (act === 'fav' || act === 'checkin') setTimeout(() => lwSyncItem(id), 220);
    });
    observeGridRebuild(() => { if (layIs('wall')) lwallRebuild(); });
    window.addEventListener('resize', () => {
      if (!layIs('wall')) return;
      if (wallColsFor(window.innerWidth) !== wallColsN) lwallRebuild();
    });
  }
  function lwallRebuild() {
    const colsEl = $('#lwallCols'), wall = $('#lwall'); if (!colsEl) return;
    const items = S.items || [];
    const wallEmpty = !items.length;
    if (wall) wall.classList.toggle('is-empty', wallEmpty);
    if (wallEmpty) { colsEl.innerHTML = ''; return; }
    wallColsN = wallColsFor(window.innerWidth);
    const buckets = Array.from({ length: wallColsN }, () => []);
    items.forEach((it, i) => buckets[i % wallColsN].push(it));
    const speeds = [62, 78, 56, 84, 68, 74];
    colsEl.innerHTML = buckets.map((list, ci) => {
      if (!list.length) return '';
      const half = list.map(lwTile).join('');
      return '<div class="lwall-col' + (ci % 2 ? ' rev' : '') + '"><div class="lwall-track" style="--spd:' + speeds[ci % speeds.length] + 's">' + half + half + '</div></div>';
    }).join('');
    // 翻页时整面墙做一次"翻面"入场（错落上浮），普通重绘（收藏/打卡同步等）不播
    if (wall && Date.now() - layPageFlipAt < 2500) {
      wall.classList.remove('is-flip'); void wall.offsetWidth; wall.classList.add('is-flip');
      clearTimeout(wallFlipTimer); wallFlipTimer = setTimeout(() => wall.classList.remove('is-flip'), 1000);
    }
    laySyncSelection();
  }
  function lwSyncItem(id) {
    const it = findItem(id); if (!it) return;
    const sel = '#lwallCols .lw-card[data-id="' + String(id).replace(/"/g, '\\"') + '"]';
    $$(sel).forEach(card => {
      const fb = card.querySelector('[data-lw="fav"]');
      if (fb) { fb.classList.toggle('on', !!it.favorite); fb.textContent = it.favorite ? '★ 已收藏' : '★ 收藏'; }
      const cb = card.querySelector('[data-lw="checkin"]');
      if (cb) { cb.classList.toggle('done', it.status === 'watched'); cb.textContent = it.status === 'watched' ? '✓ 已看' : '✓ 打卡'; }
      let st = card.querySelector('.lw-fav');
      if (it.favorite && !st) { st = document.createElement('span'); st.className = 'lw-fav'; st.title = '已收藏'; st.textContent = '★'; card.appendChild(st); }
      else if (!it.favorite && st) st.remove();
    });
  }
  function applyWallDecor(on) {
    if (on) { setupWallDecor(); layEnterTheme('wall', '竖幕海报流'); lwallRebuild(); }
    else layLeaveTheme('wall');
  }

  /* ============================ 磁贴拼贴墙（bento） ============================ */
  let bentoReady = false, bentoShift = 0, bentoFlipTimer = 0;
  function lbenTileHTML(kind, it, extra) {
    const h = layHue(it.id);
    const open = '<article class="lbt lt-' + kind + '" data-id="' + esc(it.id) + '" style="--h:' + h + ';--cg:hsl(' + h + ' 85% 60%)" tabindex="0">';
    if (kind === 'hero') {
      return open + layArt(it) + '<div class="lbt-shade"></div><span class="lbt-badge hot">精选</span>' +
        '<div class="lbt-body"><h3 class="lbt-t">' + esc(layTitleOf(it)) + '</h3>' +
        '<div class="lbt-sub">' + esc([laySubOf(it), it.author, it.role, it.quality, layDurOf(it)].filter(Boolean).join(' · ')) + '</div>' +
        '<div class="lbt-tags">' + (it.tags || []).slice(0, 3).map(t => '<span class="lay-chip">' + esc(t) + '</span>').join('') + layStatusPill(it) + '</div>' +
        '<span class="lbt-play" data-bact="play">▶ 立即播放</span></div></article>';
    }
    if (kind === 'cont') {
      const pct = it.duration > 0 ? Math.max(0, Math.min(100, (it.progress || 0) / it.duration * 100)) : 0;
      const label = extra && extra.label ? extra.label : '继续观看';
      const line = pct > 0 ? ('看到 ' + layDurOf({ duration: it.progress || 0 }) + ' · 共 ' + layDurOf(it)) : ('未看 · 时长 ' + layDurOf(it));
      return open + layArt(it) + '<div class="lbt-shade"></div><span class="lbt-badge">' + esc(label) + '</span><span class="lbt-hp">▶</span>' +
        '<div class="lbt-body"><h3 class="lbt-t">' + esc(layTitleOf(it)) + '</h3>' +
        '<div class="lbt-prog"><i style="width:' + pct.toFixed(1) + '%"></i></div>' +
        '<div class="lbt-left">' + esc(line) + '</div></div></article>';
    }
    return open + layArt(it) + '<div class="lbt-shade"></div><span class="lbt-badge">' + esc(it.quality || layDurOf(it)) + '</span><span class="lbt-hp">▶</span>' +
      '<div class="lbt-body"><h3 class="lbt-t">' + esc(layTitleOf(it)) + '</h3>' +
      '<div class="lbt-m">' + esc([it.role, it.author, layDurOf(it)].filter(Boolean).join(' · ')) + '</div></div></article>';
  }
  function lbenStatHTML() {
    const n = (S.items || []).length;
    const counts = (S.state && S.state.counts) || {};
    const totalAll = Number(counts.all != null ? counts.all : (S.total || n));
    const fst = (S.facets && S.facets.status) || {};
    const watched = Number(fst.watched != null ? fst.watched : (counts.watched || 0));
    const watching = Number(fst.watching != null ? fst.watching : (counts.watching || 0));
    const unwatched = Number(fst.unwatched != null ? fst.unwatched : (counts.unwatched || 0));
    const fav = Number((S.facets && S.facets.fav && S.facets.fav['1']) || counts.fav || 0);
    const total = Math.max(1, watched + watching + unwatched);
    const rows = [['已看', watched, 'w'], ['播放中', watching, 'p'], ['未看', unwatched, 'n']];
    const fmt = x => Number(x || 0).toLocaleString('en-US');
    return '<div class="lbt-stat">' +
      '<div class="lbt-sk">LIBRARY <em>// 当前筛选</em></div>' +
      '<div class="lbt-sv"><b>' + fmt(totalAll) + '</b><span>部 · ' + (fmtSize(S.totalBytes || 0) || '—') + ' · 收藏 ' + fmt(fav) + '</span></div>' +
      '<div class="lbt-bars">' + rows.map(r =>
        '<div class="lbt-barrow"><span class="k">' + r[0] + '</span><span class="trk"><i class="' + r[2] + '" style="width:' + (r[1] / total * 100).toFixed(1) + '%"></i></span><b>' + fmt(r[1]) + '</b></div>'
      ).join('') + '</div></div>';
  }
  function setupBentoDecor() {
    if (bentoReady) return; bentoReady = true;
    const content = $('.content'), grid = $('#grid'); if (!content || !grid) return;
    bindLayoutPagerNav();
    const wrap = document.createElement('div');
    wrap.className = 'lben'; wrap.id = 'lben';
    wrap.innerHTML =
      '<div class="lben-head">' +
        '<div class="lben-title">精选拼贴<em>主推 · 继续观看 · 库状态一屏看全</em></div>' +
        '<div class="lben-sp"></div>' +
        '<div class="lben-chips" id="lbenChips">' +
          '<button type="button" class="lben-chip on" data-preset="all">全部</button>' +
          '<button type="button" class="lben-chip" data-preset="fav">收藏</button>' +
          '<button type="button" class="lben-chip" data-preset="unwatched">未看</button>' +
          '<button type="button" class="lben-chip" data-preset="watching">播放中</button>' +
          '<button type="button" class="lben-chip" data-preset="watched">已看</button>' +
        '</div>' +
        '<button type="button" class="lben-shuffle" id="lbenShuffle">↻ 换一批</button>' +
      '</div>' +
      '<div class="lben-grid" id="lbenGrid"></div>';
    content.insertBefore(wrap, grid);
    $('#lbenChips').addEventListener('click', e => {
      const b = e.target.closest('.lben-chip'); if (!b) return;
      const o = document.querySelector('#nav [data-preset="' + b.dataset.preset + '"]');
      if (o) o.click();
    });
    observePreset(() => { if (layIs('bento')) syncPresetChips($('#lbenChips')); });
    $('#lbenShuffle').addEventListener('click', () => {
      bentoShift += 2;
      const g = $('#lbenGrid'); if (g) g.classList.add('shuffling');
      setTimeout(() => { lbenRebuild(); const g2 = $('#lbenGrid'); if (g2) g2.classList.remove('shuffling'); }, 180);
    });
    $('#lbenGrid').addEventListener('click', e => {
      const card = e.target.closest('[data-id]'); if (!card) return;
      const id = card.dataset.id;
      const btn = e.target.closest('[data-bact]');
      const act = btn ? btn.dataset.bact : 'play';
      layAct(id, act);
      if (act === 'fav' || act === 'checkin') setTimeout(() => { if (layIs('bento')) lbenRebuild(); }, 230);
    });
    observeGridRebuild(() => { if (layIs('bento')) lbenRebuild(); });
    window.addEventListener('resize', () => { if (layIs('bento')) { /* grid is CSS adaptive */ } });
  }
  function lbenRebuild() {
    const gridEl = $('#lbenGrid'), wrap = $('#lben'); if (!gridEl) return;
    const items = S.items || [];
    const empty = !items.length;
    if (wrap) wrap.classList.toggle('is-empty', empty);
    if (empty) { gridEl.innerHTML = ''; return; }
    const n = items.length;
    const at = k => items[(((k + bentoShift) % n) + n) % n];
    let cont = null, contLabel = '接着看';
    for (let k = 0; k < n; k++) { const it = at(k + 2); if (it.status === 'watching') { cont = it; contLabel = '继续观看'; break; } }
    if (!cont) cont = at(2);
    gridEl.innerHTML =
      lbenTileHTML('hero', at(0)) +
      lbenTileHTML('tall1', at(1)) +
      lbenTileHTML('cont', cont, { label: contLabel }) +
      lbenStatHTML() +
      lbenTileHTML('tall2', at(3)) +
      lbenTileHTML('wide', at(4)) +
      lbenTileHTML('sm', at(5)) +
      lbenTileHTML('med', at(6));
    // 翻页时整墙拼贴做一次错落入场（和「换一批」的洗牌区分开）；普通重绘不播
    if (Date.now() - layPageFlipAt < 2500) {
      gridEl.classList.remove('pagein'); void gridEl.offsetWidth; gridEl.classList.add('pagein');
      clearTimeout(bentoFlipTimer); bentoFlipTimer = setTimeout(() => gridEl.classList.remove('pagein'), 1200);
    }
    laySyncSelection();
  }
  function applyBentoDecor(on) {
    if (on) { setupBentoDecor(); layEnterTheme('bento', '磁贴拼贴墙'); syncPresetChips($('#lbenChips')); lbenRebuild(); }
    else layLeaveTheme('bento');
  }

  /* ============================ 指挥中心（mission） ============================ */
  let misReady = false, misIdx = 0, misSelId = '', misFlipTimer = 0;
  function setupMissionDecor() {
    if (misReady) return; misReady = true;
    const content = $('.content'), grid = $('#grid'); if (!content || !grid) return;
    bindLayoutPagerNav();
    const wrap = document.createElement('div');
    wrap.className = 'lmis'; wrap.id = 'lmis';
    wrap.innerHTML =
      '<div class="lmis-left">' +
        '<section class="lm-card lm-status">' +
          '<div class="lm-k">STATUS <b>// 库状态</b></div>' +
          '<div class="lm-gauge"><div class="lm-ring"><svg viewBox="0 0 104 104"><circle class="bgc" cx="52" cy="52" r="44"/><circle class="fgc" id="lmRing" cx="52" cy="52" r="44" stroke-dasharray="276.46" stroke-dashoffset="276.46"/></svg><div class="lm-ctr"><b id="lmPct">0%</b><span>已观看</span></div></div>' +
            '<div class="lm-stats">' +
              '<div class="lm-srow"><span>在架视频</span><b id="lmAll">—</b></div>' +
              '<div class="lm-srow"><span>已收藏</span><b class="amb" id="lmFav">—</b></div>' +
              '<div class="lm-srow"><span>已看打卡</span><b class="grn" id="lmWatched">—</b></div>' +
              '<div class="lm-srow"><span>播放中</span><b class="cy" id="lmWatching">—</b></div>' +
            '</div>' +
          '</div>' +
        '</section>' +
        '<section class="lm-card lm-dist">' +
          '<div class="lm-k">DISTRIBUTION <b>// 状态分布</b></div>' +
          '<div class="lm-bars" id="lmBars"></div>' +
        '</section>' +
        '<section class="lm-card lm-store">' +
          '<div class="lm-k">STORAGE <b>// 存储占用</b></div>' +
          '<div class="lm-sbar"><i id="lmSbar"></i></div>' +
          '<div class="lm-sl"><span id="lmStoreTxt">—</span><b id="lmPageInfo">—</b></div>' +
        '</section>' +
        '<section class="lm-card lm-tools">' +
          '<div class="lm-k">TOOLS <b>// 快捷操作</b></div>' +
          '<div class="lm-tool-grid">' +
            '<button type="button" data-mtool="rescan">↻ 重新扫描</button>' +
            '<button type="button" data-mtool="storage">◫ 空间占用</button>' +
            '<button type="button" data-mtool="backup">⛁ 数据备份</button>' +
            '<button type="button" data-mtool="dash">◈ 我的看板</button>' +
          '</div>' +
        '</section>' +
      '</div>' +
      '<div class="lmis-mid">' +
        '<div class="lmis-head">' +
          '<div class="lmis-title"><b>MISSION CONTROL <em>//</em> 指挥中心</b><span>视频库 · 主放映台</span></div>' +
          '<div class="lmis-sp"></div>' +
          '<div class="lm-tabs" id="lmTabs">' +
            '<button type="button" data-preset="all">全部</button>' +
            '<button type="button" data-preset="unwatched">未看</button>' +
            '<button type="button" data-preset="fav">收藏</button>' +
            '<button type="button" data-preset="watching">播放中</button>' +
          '</div>' +
        '</div>' +
        '<div class="lm-screen" id="lmScreen">' +
          '<div class="lay-art" id="lmArt"></div>' +
          '<div class="lm-scan" aria-hidden="true"></div>' +
          '<div class="lm-shade"></div>' +
          '<span class="lm-corner tl"></span><span class="lm-corner tr"></span><span class="lm-corner bl"></span><span class="lm-corner br"></span>' +
          '<div class="lm-live"><span class="rec"><i></i>PREVIEW</span><span id="lmSpec">—</span></div>' +
          '<div class="lm-sov">' +
            '<div class="lm-sinfo"><div class="lm-sk">NOW ON SCREEN · <span id="lmPos">01</span> / <span id="lmTot">00</span></div>' +
            '<h2 class="lm-stitle" id="lmTitle">—</h2><div class="lm-smeta" id="lmMeta"></div></div>' +
            '<div class="lm-sacts">' +
              '<button type="button" class="lm-btn primary" data-mact="play">▶ 页面播放</button>' +
              '<button type="button" class="lm-btn line" data-mact="detail">详情</button>' +
              '<button type="button" class="lm-btn line" data-mact="fav" id="lmFavBtn">☆ 收藏</button>' +
            '</div>' +
          '</div>' +
        '</div>' +
        '<div class="lm-queue"><div class="lm-qlabel">UP NEXT<b>候选队列</b></div><div class="lm-qlist" id="lmQueue"></div></div>' +
      '</div>' +
      '<div class="lmis-right">' +
        '<section class="lm-card lm-rightcard">' +
          '<div class="lm-rhead"><div class="lm-rh"><b>CANDIDATES</b><span id="lmCnt">共 0 部</span></div>' +
            '<div class="lm-rchips" id="lmRChips">' +
              '<button type="button" class="lm-rc on" data-preset="all">全部</button>' +
              '<button type="button" class="lm-rc" data-preset="unwatched">未看</button>' +
              '<button type="button" class="lm-rc" data-preset="fav">收藏</button>' +
              '<button type="button" class="lm-rc" data-preset="watching">播放中</button>' +
              '<button type="button" class="lm-rc" data-preset="watched">已看</button>' +
            '</div>' +
          '</div>' +
          '<div class="lm-list" id="lmList"></div>' +
        '</section>' +
      '</div>';
    content.insertBefore(wrap, grid);
    wrap.addEventListener('click', e => {
      const tool = e.target.closest('[data-mtool]');
      if (tool) { lmTool(tool.dataset.mtool); return; }
      const tab = e.target.closest('[data-preset]');
      if (tab) { const o = document.querySelector('#nav [data-preset="' + tab.dataset.preset + '"]'); if (o) o.click(); return; }
      const actBtn = e.target.closest('[data-mact]');
      if (actBtn) { lmAct(actBtn.dataset.mact); return; }
      const row = e.target.closest('.lm-row[data-i], .lm-q[data-i]');
      if (row) {
        const i = +row.dataset.i;
        if (S.batch) { const it = (S.items || [])[i]; if (it) layAct(it.id, 'play'); return; } // 批量模式：点行 = 勾选
        lmPick(i, true);
      }
    });
    wrap.addEventListener('mouseover', e => {
      if (S.batch) return;
      const row = e.target.closest('.lm-row[data-i], .lm-q[data-i]');
      if (row) { const i = +row.dataset.i; if (i !== misIdx) lmPick(i, false); }
    });
    observePreset(() => { if (layIs('mission')) { lmSyncTabs(); lmSyncStats(); } });
    observeGridRebuild(() => { if (layIs('mission')) lmisRebuild(); });
  }
  function lmTool(t) {
    const map = { rescan: '#btnRescan', storage: '#btnStorage', backup: '#openBackup', dash: '#openDash' };
    const el = $(map[t] || ''); if (el) el.click();
  }
  function lmSyncTabs() {
    syncPresetChips($('#lmTabs')); syncPresetChips($('#lmRChips'));
  }
  function lmSyncStats() {
    const counts = (S.state && S.state.counts) || {};
    const all = Number(counts.all || S.total || 0);
    const watched = Number(counts.watched || 0), watching = Number(counts.watching || 0), fav = Number(counts.fav || 0);
    const unwatched = Number(counts.unwatched != null ? counts.unwatched : Math.max(0, all - watched - watching));
    const pct = all > 0 ? Math.round(watched / all * 100) : 0;
    const fmt = x => Number(x || 0).toLocaleString('en-US');
    const set = (id, v) => { const el = $('#' + id); if (el) el.textContent = v; };
    set('lmAll', fmt(all)); set('lmFav', fmt(fav)); set('lmWatched', fmt(watched)); set('lmWatching', fmt(watching));
    set('lmPct', pct + '%');
    const ring = $('#lmRing'); if (ring) ring.style.strokeDashoffset = (276.46 * (1 - pct / 100)).toFixed(1);
    const bars = $('#lmBars');
    if (bars) {
      const tot = Math.max(1, watched + watching + unwatched);
      const rows = [['已看', watched, 'w'], ['播放中', watching, 'p'], ['未看', unwatched, 'n']];
      bars.innerHTML = rows.map(r =>
        '<div class="lm-bar"><div class="lm-bar-k"><span>' + r[0] + '</span><b>' + fmt(r[1]) + '</b></div>' +
        '<div class="lm-bar-trk"><i class="' + r[2] + '" style="width:' + (r[1] / tot * 100).toFixed(1) + '%"></i></div></div>'
      ).join('');
    }
    set('lmStoreTxt', '已用 ' + (fmtSize(S.totalBytes || 0) || '—') + ' · 全库 ' + fmt(all) + ' 部');
    set('lmPageInfo', '第 ' + (S.page || 1) + ' / ' + (S.pages || 1) + ' 页');
    const sb = $('#lmSbar'); if (sb) sb.style.width = Math.min(100, Math.max(4, (S.page || 1) / Math.max(1, S.pages || 1) * 100)) + '%';
  }
  function lmisRebuild() {
    const wrap = $('#lmis'); if (!wrap) return;
    const items = S.items || [];
    const empty = !items.length;
    wrap.classList.toggle('is-empty', empty);
    if (empty) { const l = $('#lmList'); if (l) l.innerHTML = ''; const q = $('#lmQueue'); if (q) q.innerHTML = ''; return; }
    let idx = misSelId ? items.findIndex(x => x.id === misSelId) : -1;
    if (idx < 0) { idx = Math.min(misIdx, items.length - 1); if (idx < 0) idx = 0; misIdx = idx; misSelId = items[idx].id; }
    else misIdx = idx;
    const list = $('#lmList');
    if (list) {
      list.innerHTML = items.map((it, i) =>
        '<button type="button" class="lm-row' + (i === misIdx ? ' on' : '') + '" data-i="' + i + '">' +
        '<span class="lm-rt lay-art" style="--h:' + layHue(it.id) + '">' + layThumb(it) + '</span>' +
        '<span class="lm-ri"><b>' + esc(layTitleOf(it)) + '</b><span>' + esc([it.role, it.author, layDurOf(it), laySizeOf(it)].filter(Boolean).join(' · ')) + '</span></span>' +
        '<span class="lm-rn">' + String(i + 1).padStart(2, '0') + '</span></button>').join('');
    }
    const cnt = $('#lmCnt'); if (cnt) cnt.textContent = '本页 ' + items.length + ' 部 / 共 ' + Number(S.total || items.length).toLocaleString('en-US') + ' 部';
    lmSyncStats(); lmSyncTabs();
    lmFillScreen(true);
    lmFillQueue();
    laySyncSelection();
    const on = list && list.querySelector('.lm-row.on');
    layScrollRow(list, on);
    // 翻屏：换页重建后三栏 HUD 做一次入场（收藏/打卡等普通重绘不播）
    if (Date.now() - layPageFlipAt < 2500) {
      wrap.classList.remove('is-pgflip'); void wrap.offsetWidth; wrap.classList.add('is-pgflip');
      clearTimeout(misFlipTimer); misFlipTimer = setTimeout(() => wrap.classList.remove('is-pgflip'), 900);
    }
  }
  function lmFillQueue() {
    const q = $('#lmQueue'); if (!q) return;
    const items = S.items || []; const n = items.length; if (!n) { q.innerHTML = ''; return; }
    const cells = [];
    for (let k = 1; k <= Math.min(4, n - 1); k++) {
      const i = (misIdx + k) % n, it = items[i];
      cells.push('<button type="button" class="lm-q' + (i === misIdx ? ' on' : '') + '" data-i="' + i + '">' +
        '<span class="lay-art" style="--h:' + layHue(it.id) + '">' + layThumb(it) + '</span>' +
        '<em>' + String(i + 1).padStart(2, '0') + '</em><span>' + esc(layTitleOf(it)) + '</span></button>');
    }
    q.innerHTML = cells.join('');
  }
  function lmFillScreen(alsoList) {
    const items = S.items || []; const it = items[misIdx]; if (!it) return;
    setLayArt($('#lmArt'), it);
    const set = (id, v) => { const el = $('#' + id); if (el) el.textContent = v; };
    set('lmTitle', layTitleOf(it));
    set('lmPos', String(misIdx + 1).padStart(2, '0'));
    set('lmTot', String(items.length).padStart(2, '0'));
    set('lmSpec', [it.quality, it.fps ? Math.round(it.fps) + 'FPS' : '', layDurOf(it)].filter(Boolean).join(' · '));
    const meta = $('#lmMeta'); if (meta) meta.innerHTML = layChipsHTML(it, true);
    const fav = $('#lmFavBtn');
    if (fav) { fav.textContent = it.favorite ? '★ 已收藏' : '☆ 收藏'; fav.classList.toggle('on', !!it.favorite); }
    if (alsoList) {
      $$('#lmList .lm-row').forEach(r => r.classList.toggle('on', +r.dataset.i === misIdx));
    }
    $$('#lmQueue .lm-q').forEach(r => r.classList.toggle('on', +r.dataset.i === misIdx));
  }
  function lmPick(i, scroll) {
    const items = S.items || []; if (!items[i]) return;
    misIdx = i; misSelId = items[i].id;
    lmFillScreen(true);
    if (scroll) layScrollRow($('#lmList'), $('#lmList .lm-row[data-i="' + i + '"]'));
  }
  function lmAct(act) {
    const items = S.items || []; const it = items[misIdx]; if (!it) return;
    layAct(it.id, act);
    if (act === 'fav') setTimeout(() => { if (layIs('mission')) { const cur = (S.items || [])[misIdx]; if (cur) lmFillScreen(true); } }, 220);
  }
  function applyMissionDecor(on) {
    if (on) { setupMissionDecor(); layEnterTheme('mission', '指挥中心'); lmisRebuild(); }
    else layLeaveTheme('mission');
  }

  /* ============================ 分屏放映室（split） ============================ */
  let splReady = false, splIdx = 0, splSelId = '', splFlipTimer = 0;
  function setupSplitDecor() {
    if (splReady) return; splReady = true;
    const content = $('.content'), grid = $('#grid'); if (!content || !grid) return;
    bindLayoutPagerNav();
    const wrap = document.createElement('div');
    wrap.className = 'lspl'; wrap.id = 'lspl';
    wrap.innerHTML =
      '<div class="lspl-left">' +
        '<div class="lspl-screen" id="spScreen">' +
          '<div class="lay-art" id="spArt"></div>' +
          '<div class="sp-grad"></div><div class="sp-flash"></div>' +
          '<div class="sp-top"><span class="sp-tg"><i></i>PREVIEW · 预览</span><span class="sp-tg" id="spSpec">—</span></div>' +
          '<button type="button" class="sp-play" id="spPlayBtn" aria-label="播放">▶</button>' +
          '<div class="sp-ctrl"><span class="sp-bar"><i id="spBar"></i></span><span class="sp-time" id="spTime">--:-- / --:--</span></div>' +
        '</div>' +
        '<div class="sp-info">' +
          '<h2 class="sp-title" id="spTitle">—</h2>' +
          '<div class="sp-sub" id="spSub"></div>' +
          '<div class="sp-meta" id="spMeta"></div>' +
          '<div class="sp-acts">' +
            '<button type="button" class="sp-btn gold" data-spact="play">▶ 立即播放</button>' +
            '<button type="button" class="sp-btn" data-spact="detail">详情</button>' +
            '<button type="button" class="sp-btn" data-spact="fav" id="spFav">☆ 收藏</button>' +
            '<button type="button" class="sp-btn" data-spact="reveal">打开文件夹</button>' +
          '</div>' +
        '</div>' +
      '</div>' +
      '<section class="lspl-panel">' +
        '<div class="sp-ph">' +
          '<div class="sp-ph1"><b>节目单</b><span id="spCount">—</span></div>' +
          '<div class="sp-rchips" id="spChips">' +
            '<button type="button" class="sp-chip on" data-preset="all">全部</button>' +
            '<button type="button" class="sp-chip" data-preset="fav">收藏</button>' +
            '<button type="button" class="sp-chip" data-preset="unwatched">未看</button>' +
            '<button type="button" class="sp-chip" data-preset="watching">播放中</button>' +
            '<button type="button" class="sp-chip" data-preset="watched">已看</button>' +
          '</div>' +
        '</div>' +
        '<div class="sp-list" id="spList"></div>' +
      '</section>';
    content.insertBefore(wrap, grid);
    wrap.addEventListener('click', e => {
      const chip = e.target.closest('[data-preset]');
      if (chip) { const o = document.querySelector('#nav [data-preset="' + chip.dataset.preset + '"]'); if (o) o.click(); return; }
      const actBtn = e.target.closest('[data-spact]');
      if (actBtn) { spAct(actBtn.dataset.spact); return; }
      if (e.target.closest('#spScreen') || e.target.closest('#spPlayBtn')) { spAct('play'); return; }
      const row = e.target.closest('.sp-row[data-i]');
      if (row) {
        const i = +row.dataset.i;
        if (S.batch) { const it = (S.items || [])[i]; if (it) layAct(it.id, 'play'); return; } // 批量模式：点行 = 勾选
        spPick(i, true);
      }
    });
    observePreset(() => { if (layIs('split')) syncPresetChips($('#spChips')); });
    observeGridRebuild(() => { if (layIs('split')) lsplRebuild(); });
  }
  function lsplRebuild() {
    const wrap = $('#lspl'); if (!wrap) return;
    const items = S.items || [];
    const empty = !items.length;
    wrap.classList.toggle('is-empty', empty);
    if (empty) { const l = $('#spList'); if (l) l.innerHTML = ''; return; }
    let idx = splSelId ? items.findIndex(x => x.id === splSelId) : -1;
    if (idx < 0) { idx = Math.min(splIdx, items.length - 1); if (idx < 0) idx = 0; splIdx = idx; splSelId = items[idx].id; }
    else splIdx = idx;
    const list = $('#spList');
    if (list) {
      list.innerHTML = items.map((it, i) => {
        const dot = it.status === 'watched' ? 'w' : (it.status === 'watching' ? 'p' : '');
        return '<button type="button" class="sp-row' + (i === splIdx ? ' on' : '') + '" data-i="' + i + '">' +
          '<span class="sp-th lay-art" style="--h:' + layHue(it.id) + '">' + layThumb(it) + '<em>' + layDurOf(it) + '</em></span>' +
          '<span class="sp-rt"><b>' + esc(layTitleOf(it)) + '</b><span><i class="' + dot + '"></i>' + esc([it.role, it.quality, it.fps ? Math.round(it.fps) + 'fps' : ''].filter(Boolean).join(' · ')) + '</span></span>' +
          '<span class="sp-st"><span>' + (it.status === 'watched' ? '已看' : (it.status === 'watching' ? '看到 ' + layDurOf({ duration: it.progress || 0 }) : '未看')) + '</span><span>' + laySizeOf(it) + '</span></span></button>';
      }).join('');
    }
    const cnt = $('#spCount'); if (cnt) cnt.textContent = '共 ' + Number(S.total || items.length).toLocaleString('en-US') + ' 部 · 第 ' + (S.page || 1) + ' / ' + (S.pages || 1) + ' 页 · 点击切换预览';
    spFillPreview();
    laySyncSelection();
    const on = list && list.querySelector('.sp-row.on');
    layScrollRow(list, on);
    // 换场：换页重建后预览屏与节目单做一次入场（勾选/收藏等普通重绘不播）
    if (Date.now() - layPageFlipAt < 2500) {
      wrap.classList.remove('is-pgflip'); void wrap.offsetWidth; wrap.classList.add('is-pgflip');
      clearTimeout(splFlipTimer); splFlipTimer = setTimeout(() => wrap.classList.remove('is-pgflip'), 900);
    }
  }
  function spFillPreview(flash) {
    const items = S.items || []; const it = items[splIdx]; if (!it) return;
    setLayArt($('#spArt'), it);
    const set = (id, v) => { const el = $('#' + id); if (el) el.textContent = v; };
    set('spTitle', layTitleOf(it));
    set('spSub', [laySubOf(it), it.author].filter(Boolean).join('  ·  '));
    set('spSpec', [it.quality, it.fps ? Math.round(it.fps) + 'FPS' : ''].filter(Boolean).join(' · '));
    const pct = it.duration > 0 && it.progress > 0 ? Math.max(0, Math.min(100, it.progress / it.duration * 100)) : 0;
    const bar = $('#spBar'); if (bar) bar.style.width = Math.max(4, pct) + '%';
    const time = $('#spTime'); if (time) time.textContent = (pct > 0 ? layDurOf({ duration: it.progress || 0 }) : '00:00') + ' / ' + layDurOf(it);
    const meta = $('#spMeta'); if (meta) meta.innerHTML = layChipsHTML(it, true);
    const fav = $('#spFav'); if (fav) { fav.textContent = it.favorite ? '★ 已收藏' : '☆ 收藏'; fav.classList.toggle('on', !!it.favorite); }
    $$('#spList .sp-row').forEach(r => r.classList.toggle('on', +r.dataset.i === splIdx));
    if (flash) { const sc = $('#spScreen'); if (sc) { sc.classList.remove('flash'); void sc.offsetWidth; sc.classList.add('flash'); } }
  }
  function spPick(i, flash) {
    const items = S.items || []; if (!items[i]) return;
    splIdx = i; splSelId = items[i].id;
    spFillPreview(flash);
    layScrollRow($('#spList'), $('#spList .sp-row[data-i="' + i + '"]'));
  }
  function spAct(act) {
    const items = S.items || []; const it = items[splIdx]; if (!it) return;
    layAct(it.id, act);
    if (act === 'fav') setTimeout(() => { if (layIs('split')) { const cur = (S.items || [])[splIdx]; if (cur) spFillPreview(false); } }, 220);
  }
  function applySplitDecor(on) {
    if (on) { setupSplitDecor(); layEnterTheme('split', '分屏放映室'); syncPresetChips($('#spChips')); lsplRebuild(); }
    else layLeaveTheme('split');
  }

  function applyTheme(t, persist) {
    if (!THEMES[t]) t = 'obsidian';
    document.documentElement.setAttribute('data-theme', t);
    document.documentElement.classList.toggle('layout-theme', LAYOUT_THEME_IDS.indexOf(t) >= 0);
    if (t === 'warm' || t === 'ink') document.documentElement.setAttribute('data-skin', 'cinnabar');
    else document.documentElement.removeAttribute('data-skin');
    if (persist) { try { localStorage.setItem('vl-theme', t); } catch (e) { /* 忽略隐私模式 */ } }
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.setAttribute('content', THEMES[t].color);
    const cur = document.getElementById('themeCur');
    if (cur) cur.textContent = THEMES[t].name;
    $$('[data-theme-set]').forEach(b => {
      const on = b.dataset.themeSet === t;
      b.classList.toggle('on', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    // 先让其它主题的装饰离开（只对当前生效者生效，负责还原筛选面板等状态），再让新主题进入
    const decors = { scifi: applyScifiDecor, warp: applyWarpDecor, cinema: applyCinemaDecor, carousel: applyCarouselDecor, wall: applyWallDecor, bento: applyBentoDecor, mission: applyMissionDecor, split: applySplitDecor };
    Object.keys(decors).forEach(k => { if (k !== t) decors[k](false); });
    if (decors[t]) decors[t](true);
    renderPager(); // 墙面主题（wall/bento）用专属翻面导航，其余主题回到经典页码条
    requestAnimationFrame(syncHeaderMetrics);
  }
  $$('[data-theme-set]').forEach(b => b.addEventListener('click', () => applyTheme(b.dataset.themeSet, true)));
  applyTheme(document.documentElement.getAttribute('data-theme'), false);

  /* ================= 默认播放方式（页面内 / mpv），记忆偏好 ================= */
  function applyPlayMode(m, persist) {
    m = m === 'mpv' ? 'mpv' : 'page';
    S.playMode = m;
    if (persist) { try { localStorage.setItem(PLAY_MODE_KEY, m); } catch (e) { /* 忽略隐私模式 */ } }
    $$('.psw').forEach(b => {
      const on = b.dataset.playmodeSet === m;
      b.classList.toggle('on', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    const t = playModeTitle();
    $$('#grid .card .wbar [data-act="play"]').forEach(b => { b.title = t; b.setAttribute('aria-label', t); });
    if (S.detail && $('#modalDetail').classList.contains('show')) renderDetail();
    if (persist) toast(m === 'mpv' ? '默认播放：mpv 独立窗口' : '默认播放：页面内播放器');
  }
  $$('.psw').forEach(b => b.addEventListener('click', () => applyPlayMode(b.dataset.playmodeSet, true)));
  applyPlayMode(S.playMode, false);

  /* ================= 启动 ================= */
  syncHeaderMetrics();
  let hdrRaf = 0;
  window.addEventListener('scroll', () => {
    if (hdrRaf) return;
    hdrRaf = requestAnimationFrame(() => { hdrRaf = 0; updateListbarStuck(); });
  }, { passive: true });
  window.addEventListener('resize', () => { requestAnimationFrame(syncHeaderMetrics); });
  if (window.ResizeObserver) {
    const ro = new ResizeObserver(() => syncHeaderMetrics());
    const tb = $('.topbar'), lb = $('.listbar');
    if (tb) ro.observe(tb);
    if (lb) ro.observe(lb);
  }
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(syncHeaderMetrics);
  parseParams(new URLSearchParams(location.hash.replace(/^#/, '')));
  syncControls();
  renderSkeleton();
  refreshState(true);
  setInterval(() => { if (!document.hidden) refreshState(false, true); }, 2000);
  /* ================= 新功能：详情扩展 / 播放器增强 ================= */
  function renderDetail() { renderDetailBase(); renderDetailWithExtras(); }
  function renderDetailWithExtras() {
    renderDetailBase();
    const it = S.detail; if (!it) return;
    const rate = it.rating || 0;
    const stars = [1, 2, 3, 4, 5].map(n => `<button class="xstar${n <= rate ? ' on' : ''}" data-xrate="${n}" title="${n} 星">★</button>`).join('');
    const html = `<div class="detail-sec" id="dExtra">
      <h4>我的评分、备注与稍后再看</h4>
      <div class="d-meta-row">
        <span class="xstars">${stars}${rate ? '<button class="btn sm" data-xrate="0">清除评分</button>' : ''}</span>
        <button class="btn sm${it.watch_later ? ' primary' : ''}" data-xlater="1">${it.watch_later ? '✓ 已在稍后再看' : '＋ 稍后再看'}</button>
      </div>
      <textarea id="dNote" class="dnote" maxlength="500" placeholder="写点笔记…（离开输入框后自动保存）">${esc(it.note || '')}</textarea>
    </div>
    <div class="detail-sec" id="dRelated"><h4>相关推荐</h4><div class="dloading">加载中…</div></div>`;
    const body = $('#detailBody');
    body.insertAdjacentHTML('beforeend', html);
    const rid = it.id;
    api('/api/videos/' + encodeURIComponent(rid) + '/related').then(res => {
      if (!S.detail || S.detail.id !== rid) return;
      const host = $('#dRelated'); if (!host) return;
      const groups = res.groups || [];
      if (!groups.length) { host.remove(); return; }
      host.innerHTML = '<h4>相关推荐</h4>' + groups.map(g => `<div class="rel-group">
        <button class="rel-head" data-relkey="${esc(g.param)}" data-relval="${esc(g.value)}">${esc(g.label)} · 共 ${g.count} 部 →</button>
        <div class="rel-items">${(g.key === 'folder' ? (g.items || []) : (g.items || []).slice(0, 6)).map(x => `<button class="rel-item" data-relid="${esc(x.id)}" title="${esc(x.title_zh || x.title || x.name)}">
          ${x.has_thumb ? `<img loading="lazy" src="/api/thumb/${esc(x.id)}?v=${x.thumb_ver}" alt="">` : '<span class="rel-ph">▶</span>'}</button>`).join('')}</div>
      </div>`).join('');
    }).catch(() => { const host = $('#dRelated'); if (host) host.remove(); });
  }

  $('#detailBody').addEventListener('click', async e => {
    const it = S.detail; if (!it) return;
    const id = it.id;
    const rb = e.target.closest('[data-xrate]');
    if (rb) {
      const val = parseInt(rb.dataset.xrate, 10) || 0;
      try {
        const res = await api('/api/videos/' + encodeURIComponent(id) + '/meta', { method: 'POST', body: { rating: val } });
        it.rating = res.item.rating || val; patchVideo(id, { rating: it.rating }); renderDetail(); refreshState();
      } catch (err) { toast('评分失败：' + err.message, true); }
      return;
    }
    const lb = e.target.closest('[data-xlater]');
    if (lb) {
      const val = !it.watch_later;
      try {
        await api('/api/videos/batch', { method: 'POST', body: { ids: [id], action: val ? 'watchLater' : 'unwatchLater' } });
        it.watch_later = val; patchVideo(id, { watch_later: val }); renderDetail(); refreshState(); refreshCard(id);
        toast(val ? '已加入稍后再看' : '已移出稍后再看');
      } catch (err) { toast('操作失败：' + err.message, true); }
      return;
    }
    const rh = e.target.closest('[data-relkey]');
    if (rh) {
      const f = defaultFilters();
      const key = rh.dataset.relkey, val = rh.dataset.relval;
      if (key === 'role') f.roles = [val];
      else if (key === 'author') f.authors = [val];
      else f.q = val;
      closeModal('modalDetail');
      S.filters = f; S.page = 1;
      applyFiltersChange();
      return;
    }
    const ri = e.target.closest('[data-relid]');
    if (ri) { closeModal('modalDetail'); openDetail(ri.dataset.relid); return; }
  });
  $('#detailBody').addEventListener('change', async e => {
    if (e.target.id !== 'dNote') return;
    const it = S.detail; if (!it) return;
    try {
      const res = await api('/api/videos/' + encodeURIComponent(it.id) + '/meta', { method: 'POST', body: { note: e.target.value } });
      it.note = res.item.note || ''; patchVideo(it.id, { note: it.note });
      toast('笔记已保存');
    } catch (err) { toast('保存失败：' + err.message, true); }
  });

  /* ---- 播放器增强：倍速 / 画中画 / 字幕 / 音量记忆 / 快捷键 ---- */
  const xRate = Math.max(0.25, Math.min(4, parseFloat(localStorage.getItem('vl-rate') || '1') || 1));
  const xVol = Math.max(0, Math.min(1, parseFloat(localStorage.getItem('vl-volume') || '1')));
  const xRateSel = $('#pRateSel'), xSubSel = $('#pSubSel');
  if (xRateSel) { if (!Array.from(xRateSel.options).some(o => parseFloat(o.value) === xRate)) { const o = document.createElement('option'); o.value = String(xRate); o.textContent = xRate + 'x'; xRateSel.appendChild(o); } xRateSel.value = String(xRate); }
  function applyPlayerPrefs() { try { pVideo.playbackRate = parseFloat(xRateSel.value) || 1; } catch (e) {} try { pVideo.volume = xVol; } catch (e) {} }
  pVideo.addEventListener('loadedmetadata', applyPlayerPrefs);
  if (xRateSel) xRateSel.addEventListener('change', () => { const r = parseFloat(xRateSel.value) || 1; pVideo.playbackRate = r; try { localStorage.setItem('vl-rate', String(r)); } catch (e) {} });
  pVideo.addEventListener('volumechange', () => { try { localStorage.setItem('vl-volume', String(pVideo.volume)); } catch (e) {} });

  function clearPlayerSubs() {
    $$('track', pVideo).forEach(t => t.remove());
    if (xSubSel) { xSubSel.innerHTML = '<option value="">字幕：关</option>'; xSubSel.value = ''; }
  }
  function loadPlayerSubs(id) {
    clearPlayerSubs();
    if (!id || !xSubSel) return;
    api('/api/videos/' + encodeURIComponent(id) + '/subs').then(res => {
      if (S.player.id !== id) return;
      const tracks = res.tracks || [];
      const auto = tracks.find(t => /chi|zh|chs|cht|中/i.test((t.lang || '') + ' ' + (t.title || ''))) || tracks[0];
      tracks.forEach((t, i) => {
        const o = document.createElement('option');
        const val = t.source === 'ext' ? ('ext:' + t.title) : ('embed:' + t.idx);
        o.value = val;
        o.textContent = (t.title || t.lang || (t.codec || '').toUpperCase() || ('字幕 ' + (i + 1)));
        xSubSel.appendChild(o);
      });
      if (auto) { xSubSel.value = auto.source === 'ext' ? ('ext:' + auto.title) : ('embed:' + auto.idx); applySubtitleChoice(); }
    }).catch(() => {});
  }
  function applySubtitleChoice() {
    $$('track', pVideo).forEach(t => t.remove());
    const val = xSubSel ? xSubSel.value : '';
    if (!val || !S.player.id) return;
    const tr = document.createElement('track');
    tr.kind = 'subtitles'; tr.label = val; tr.srclang = 'zh';
    tr.src = '/api/subtitle/' + encodeURIComponent(S.player.id) + '?track=' + encodeURIComponent(val);
    tr.default = true;
    tr.addEventListener('load', () => { if (tr.track) tr.track.mode = 'showing'; });
    pVideo.appendChild(tr);
    if (tr.track) { try { tr.track.mode = 'showing'; } catch (e) {} }
  }
  if (xSubSel) xSubSel.addEventListener('change', applySubtitleChoice);
  const pPipBtn = $('#pPip');
  function togglePip() {
    if (!document.pictureInPictureEnabled) { toast('当前浏览器不支持画中画', true); return; }
    if (document.pictureInPictureElement) { document.exitPictureInPicture().catch(() => {}); return; }
    if (pVideo.requestPictureInPicture) pVideo.requestPictureInPicture().catch(() => toast('无法进入画中画', true));
  }
  if (pPipBtn) pPipBtn.addEventListener('click', togglePip);
  document.addEventListener('keydown', e => {
    const mp = $('#modalPlayer');
    if (!mp || !mp.classList.contains('show')) return;
    const ae = document.activeElement;
    if (ae && ['INPUT', 'TEXTAREA', 'SELECT'].includes(ae.tagName)) return;
    if (e.ctrlKey || e.metaKey || e.altKey || isImeKey(e)) return;
    const k = e.key;
    if (k === ' ') { e.preventDefault(); if (pVideo.paused) pVideo.play().catch(() => {}); else pVideo.pause(); }
    else if (k === 'ArrowRight') { e.preventDefault(); pVideo.currentTime = Math.min((pVideo.duration || 1e9), pVideo.currentTime + (e.shiftKey ? 30 : 5)); }
    else if (k === 'ArrowLeft') { e.preventDefault(); pVideo.currentTime = Math.max(0, pVideo.currentTime - (e.shiftKey ? 30 : 5)); }
    else if (k === 'ArrowUp') { e.preventDefault(); pVideo.volume = Math.min(1, pVideo.volume + 0.05); }
    else if (k === 'ArrowDown') { e.preventDefault(); pVideo.volume = Math.max(0, pVideo.volume - 0.05); }
    else if (k === 'm' || k === 'M') { pVideo.muted = !pVideo.muted; }
    else if (k === 'f' || k === 'F') {
      if (playerFsElement()) { exitPlayerFullscreen(); }
      else if (isPlayerMobile()) enterPlayerFullscreen();
      else { const w = mp.querySelector('.player-wrap') || pVideo; if (w.requestFullscreen) w.requestFullscreen().catch(() => {}); }
    }
    else if (k === 'p' || k === 'P') { togglePip(); }
    else if (k === 'c' || k === 'C') { if (xSubSel && xSubSel.options.length > 1) { xSubSel.selectedIndex = (xSubSel.selectedIndex + 1) % xSubSel.options.length; applySubtitleChoice(); } }
    else if (k === 'n' || k === 'N') { const P = S.player; if (P.idx < P.ids.length - 1) { P.idx++; playPlayerCurrent(); } }
    else if (k === 'b' || k === 'B') { const P = S.player; if (P.idx > 0) { P.idx--; playPlayerCurrent(); } }
  });

  /* ================= 新功能：库体检 / 备份 / 规则 / 去重 / 清洗 / 看板 / 任务 ================= */
  const $openModal = openModal, $closeModal = closeModal;

  function openHealth() {
    openModal('modalHealth');
    const body = $('#healthBody');
    body.innerHTML = '<div class="dloading">正在体检…</div>';
    api('/api/health').then(res => { S.health = res; renderHealth(); }).catch(e => { body.innerHTML = '<div class="dloading">体检失败：' + esc(e.message) + '</div>'; });
  }
  function renderHealth() {
    const d = S.health || { sections: [] };
    const groups = [];
    d.sections.forEach(s => { let g = groups.find(x => x.name === s.group); if (!g) { g = { name: s.group, items: [] }; groups.push(g); } g.items.push(s); });
    const qs = d.sections.find(s => s.key === 'quality_mismatch');
    const qfix = (qs && qs.fixable > 0) ? `<div class="reparse-box" id="qualityFixBox">
      <div><b>画质字段批量校正</b><small>「画质字段与实测不符」${qs.count} 部${qs.bytes ? '（' + fmtSize(qs.bytes) + '）' : ''}，其中 ${qs.fixable} 部可按实测分辨率一键回写为正确画质（如「其它」→ 2160P）${qs.skipped ? '，另有 ' + qs.skipped + ' 部缺少实测分辨率将跳过' : ''}。只改画质字段，应用前自动备份。</small></div>
      <button class="btn sm" id="btnQualityFix" type="button">预览并校正…</button>
    </div>` : '';
    $('#healthBody').innerHTML = qfix + groups.map(g => `<h4 class="xsec-title">${esc(g.name)}</h4><div class="xcards">` + g.items.map(s => {
      const clickable = s.modal || s.params;
      return `<button class="xcard ${esc(s.severity || 'info')}" data-hkey="${esc(s.key)}" ${clickable ? '' : 'disabled'}>
        <span class="xc-num">${s.count}</span>
        <span class="xc-title">${esc(s.title)}</span>
        <span class="xc-sub">${s.bytes ? fmtSize(s.bytes) : (s.params ? '点击查看列表' : (s.modal ? '点击打开' : '正常'))}</span>
      </button>`;
    }).join('') + '</div>').join('') + '<p class="tip">体检只做只读统计；点击卡片可跳转到对应列表或处理工具。「画质字段批量校正」会按实测分辨率回写画质字段（应用前自动备份）。</p>';
  }
  function healthAction(s) {
    if (!s) return;
    if (s.modal === 'dupCleaner') { openDups(); return; }
    if (s.modal === 'renameClean') { openRenameClean(); return; }
    if (s.modal === 'rules') { openRules(); return; }
    if (s.modal === 'cache') { openCache(); return; }
    if (s.modal === 'transcode') { window.open('/api/transcode/candidates?format=csv', '_blank'); return; }
    if (s.params) {
      const f = defaultFilters();
      Object.keys(s.params).forEach(k => { f[k] = s.params[k] === '1' ? true : s.params[k]; });
      closeModal('modalHealth'); S.filters = f; S.page = 1; applyFiltersChange();
    }
  }
  /* 画质字段批量校正：先预演分布，再确认回写 */
  async function qualityFixPreview() {
    const btn = $('#btnQualityFix');
    if (btn) { btn.disabled = true; btn.textContent = '统计中…'; }
    try {
      const res = await api('/api/quality/fix', { method: 'POST', body: { dry_run: true } });
      const rep = res.report || {};
      const box = $('#qualityFixBox'); if (!box) return;
      if (!rep.affected) {
        box.classList.add('qf-open');
        box.innerHTML = `<div class="qf-main"><b>暂无可自动校正的画质</b>
            <small>${rep.skipped ? `剩余 ${rep.skipped} 部缺少实测分辨率（多为无法解码的文件），无法按实测回写；可先处理体检里的「无法解码」。` : '所有视频的画质字段都已与实测分辨率一致。'}</small></div>
          <div class="qf-acts"><button class="btn sm" id="btnQualityFixCancel" type="button">知道了</button></div>`;
        return;
      }
      const rows = (rep.groups || []).map(g => `<span class="qf-row">${esc(g.from || '（空）')} → <b>${esc(g.to)}</b> · ${g.count} 部</span>`).join('');
      box.classList.add('qf-open');
      box.innerHTML = `<div class="qf-main"><b>确认按实测分辨率校正 ${rep.affected} 部视频？</b>
          <div class="qf-list">${rows}</div>
          <small>涉及 ${fmtSize(rep.bytes || 0)}${rep.skipped ? `；另有 ${rep.skipped} 部缺少实测分辨率，将跳过` : ''}。只改「画质」字段，不动标签、合集、评分与播放进度；确认后先自动保存快照，再写入。</small></div>
        <div class="qf-acts"><button class="btn sm primary" id="btnQualityFixApply" type="button">确认校正 ${rep.affected} 部</button><button class="btn sm" id="btnQualityFixCancel" type="button">取消</button></div>`;
    } catch (e) {
      toast('统计失败：' + e.message, true);
      if (btn) { btn.disabled = false; btn.textContent = '预览并校正…'; }
    }
  }

  async function qualityFixApply() {
    const btn = $('#btnQualityFixApply');
    if (btn) { btn.disabled = true; btn.textContent = '校正中…'; }
    try {
      const res = await api('/api/quality/fix', { method: 'POST', body: { dry_run: false, confirm: true } });
      const n = (res.report && res.report.affected) || 0;
      toast(`已按实测分辨率校正 ${n} 部视频的画质字段（已自动备份）`);
      refreshState(true); loadVideos(false);
      openHealth();
    } catch (e) {
      toast('校正失败：' + e.message, true);
      if (btn) { btn.disabled = false; btn.textContent = '确认校正'; }
    }
  }

  $('#healthBody').addEventListener('click', e => {
    if (e.target.closest('#btnQualityFix')) { qualityFixPreview(); return; }
    if (e.target.closest('#btnQualityFixApply')) { qualityFixApply(); return; }
    if (e.target.closest('#btnQualityFixCancel')) { renderHealth(); return; }
    const card = e.target.closest('[data-hkey]'); if (!card || card.disabled) return;
    const sec = ((S.health || {}).sections || []).find(x => x.key === card.dataset.hkey);
    healthAction(sec);
  });
  const btnHealth = $('#openHealth'); if (btnHealth) btnHealth.addEventListener('click', openHealth);

  /* ---- 缓存 ---- */
  function openCache() {
    openModal('modalCache');
    const body = $('#cacheBody'); body.innerHTML = '<div class="dloading">统计缓存…</div>';
    api('/api/cache').then(cs => {
      const row = (label, part, key) => `<div class="cache-row"><b>${label}</b><span>${cs[key].count} 个文件 · ${fmtSize(cs[key].bytes)}</span>
        <button class="btn sm" data-cacheclear="${key}">清空</button>${(key === 'proxy' || key === 'remux') ? `<button class="btn sm" data-cacheold="${key}">清理 30 天未用</button>` : ''}</div>`;
      body.innerHTML = row('代理缓存 (data/proxy)', cs.proxy, 'proxy') + (cs.remux ? row('无损换封装缓存 (data/remux)', cs.remux, 'remux') : '') + row('缩略图 (data/thumbs)', cs.thumbs, 'thumbs') + row('临时文件 (data/tmp)', cs.tmp, 'tmp') +
        `<div class="cache-set"><label>代理缓存上限 <select id="cacheMaxGb" class="sel"><option value="5">5 GB</option><option value="10">10 GB</option><option value="20">20 GB</option><option value="50">50 GB</option><option value="0">不限</option></select></label>
        <label><input type="checkbox" id="cacheEvict" ${cs.auto_evict ? 'checked' : ''}> 超上限自动淘汰最久未用</label><button class="btn sm primary" id="cacheSave">保存设置</button></div>
        <p class="tip">清空缓存不会删除视频，也不会改动标签/收藏/进度；再次播放时会重新生成代理。</p>`;
      const sel = $('#cacheMaxGb'); if (sel) { const v = String(Math.round(cs.max_gb || 0)); sel.value = Array.from(sel.options).some(o => o.value === v) ? v : '20'; }
      $('#cacheSave').addEventListener('click', async () => {
        try { await api('/api/settings/cache', { method: 'PUT', body: { max_gb: parseFloat($('#cacheMaxGb').value) || 0, auto_evict: $('#cacheEvict').checked } }); toast('缓存设置已保存'); }
        catch (err) { toast(err.message, true); }
      });
    }).catch(e => { body.innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; });
  }
  $('#cacheBody').addEventListener('click', async e => {
    const b = e.target.closest('[data-cacheclear],[data-cacheold]'); if (!b) return;
    const target = b.dataset.cacheclear || b.dataset.cacheold;
    const old = b.dataset.cacheold ? 30 : 0;
    if (!window.confirm('确认清理缓存？再次播放时会重新生成，不影响视频与用户数据。')) return;
    b.disabled = true;
    try {
      const res = await api('/api/cache/clear', { method: 'POST', body: { target, older_than_days: old } });
      toast('已清理 ' + res.removed + ' 个文件，释放 ' + fmtSize(res.freed_bytes));
      openCache(); refreshState(true);
    } catch (err) { toast('清理失败：' + err.message, true); b.disabled = false; }
  });

  /* ---- 数据与备份 ---- */
  function openBackup() {
    openModal('modalBackup'); $('#backupBody').innerHTML = '<div class="dloading">加载备份列表…</div>'; loadBackups();
  }
  async function loadBackups() {
    try {
      const res = await api('/api/backups');
      const items = res.items || [];
      const qs = buildParams(true).toString();
      $('#backupBody').innerHTML = `<div class="xrow">
          <button class="btn primary sm" id="btnBackupNow">立即备份</button>
          <a class="btn sm" href="/api/export?format=csv&scope=filtered&${esc(qs)}" target="_blank" rel="noopener">导出当前筛选 CSV</a>
          <span class="tip">自动备份在启动、改名、删除、重解析与规则应用前生成；快照保存在 data/backups。</span></div>
        <div class="bak-list">${items.length ? items.map(it => `<div class="bak-row">
          <span class="bak-name">${esc(it.name)}</span><span class="bak-meta">${esc(it.reason || '')} · ${it.total || 0} 部 · ${fmtSize(it.bytes)} · ${fmtTime(it.created)}</span>
          <button class="btn sm" data-bakrestore="${esc(it.name)}">恢复</button><button class="btn sm danger" data-bakdel="${esc(it.name)}">删除</button>
        </div>`).join('') : '<div class="dloading">还没有备份</div>'}</div>
        <p class="tip">恢复会先用当前状态生成 pre-restore 快照，再整体替换索引（不删除任何视频文件）；恢复后页面会自动刷新。</p>`;
    } catch (e) { $('#backupBody').innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; }
  }
  $('#backupBody').addEventListener('click', async e => {
    const now = e.target.closest('#btnBackupNow');
    if (now) { now.disabled = true; try { await api('/api/backups', { method: 'POST', body: { label: '' } }); toast('已创建备份'); loadBackups(); } catch (err) { toast(err.message, true); now.disabled = false; } return; }
    const rs = e.target.closest('[data-bakrestore]');
    if (rs) {
      const name = rs.dataset.bakrestore;
      const typed = window.prompt('恢复会用该备份整体替换当前索引。请输入「恢复」二字确认：\n' + name, '');
      if (typed !== '恢复') return;
      try { const r = await api('/api/backups/restore', { method: 'POST', body: { name, confirm: 'RESTORE' } }); toast('已恢复：' + r.restored + ' 部，正在刷新…'); setTimeout(() => location.reload(), 800); }
      catch (err) { toast('恢复失败：' + err.message, true); }
      return;
    }
    const del = e.target.closest('[data-bakdel]');
    if (del) {
      if (!window.confirm('删除这份备份快照？')) return;
      try { await api('/api/backups/' + encodeURIComponent(del.dataset.bakdel), { method: 'DELETE' }); loadBackups(); } catch (err) { toast(err.message, true); }
    }
  });
  const btnBackup = $('#openBackup'); if (btnBackup) btnBackup.addEventListener('click', openBackup);

  /* ---- 自动整理规则 ---- */
  function openRules() {
    openModal('modalRules'); $('#rulesBody').innerHTML = '<div class="dloading">加载规则…</div>';
    api('/api/rules').then(res => {
      const rs = res.rules || { version: 1, rules: [] };
      $('#rulesBody').innerHTML = `<p class="tip">规则按优先级从上到下执行；自动标签会记入账本：你手工删掉的自动标签不会被再次加回。先点「试跑」查看影响，再「应用」。</p>
        <textarea id="rulesJson" class="xcode" spellcheck="false">${esc(JSON.stringify(rs, null, 2))}</textarea>
        <div class="xrow"><button class="btn sm" id="btnRulesDry">试跑（只读）</button><button class="btn sm primary" id="btnRulesSave">保存</button><button class="btn sm" id="btnRulesApply">应用规则…</button><button class="btn sm" id="btnRulesReset">恢复默认</button><a class="btn sm" href="/api/rules/export" target="_blank" rel="noopener">导出</a></div>
        <div id="rulesResult"></div>`;
    }).catch(e => { $('#rulesBody').innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; });
  }
  function rulesJson() { try { return JSON.parse($('#rulesJson').value); } catch (e) { toast('JSON 格式错误：' + e.message, true); return null; } }
  function renderDryRun(d) {
    const hits = Object.keys(d.rule_hits || {}).map(k => `${k}: ${d.rule_hits[k]}`).join(' · ');
    const changed = Object.keys(d.changed_tags || {}).map(k => `${esc(k)} ×${d.changed_tags[k]}`).join('  ');
    const samples = (d.samples || []).filter(s => (s.added && s.added.length) || (s.removed && s.removed.length)).slice(0, 10);
    $('#rulesResult').innerHTML = `<div class="dry-sum">影响 ${d.affected} 部 · 新增 ${d.added_count} 条 · 移除 ${d.removed_count} 条<br><small>${esc(hits)}</small>${changed ? '<br><small>' + changed + '</small>' : ''}</div>
      ${samples.length ? '<div class="dry-list">' + samples.map(s => `<div class="dry-row"><span>${esc(s.name)}</span>${(s.added || []).map(t => `<b class="add">+${esc(t)}</b>`).join('')}${(s.removed || []).map(t => `<b class="rm">-${esc(t)}</b>`).join('')}</div>`).join('') + '</div>' : ''}`;
  }
  $('#rulesBody').addEventListener('click', async e => {
    if (e.target.closest('#btnRulesDry')) {
      const body = rulesJson(); if (!body) return;
      try { renderDryRun(await api('/api/rules/dryrun', { method: 'POST', body })); } catch (err) { toast(err.message, true); }
    } else if (e.target.closest('#btnRulesSave')) {
      const body = rulesJson(); if (!body) return;
      try { const r = await api('/api/rules', { method: 'PUT', body }); renderDryRun(r.dryrun); toast('规则已保存'); } catch (err) { toast(err.message, true); }
    } else if (e.target.closest('#btnRulesApply')) {
      const body = rulesJson(); if (!body) return;
      if (!window.confirm('应用规则会先自动备份，然后重算全库自动标签（不影响手动标签）。继续？')) return;
      try { const r = await api('/api/rules/apply', { method: 'POST', body }); toast('已开始应用规则（任务 ' + r.job.id + '）'); closeModal('modalRules'); } catch (err) { toast(err.message, true); }
    } else if (e.target.closest('#btnRulesReset')) {
      if (!window.confirm('恢复默认规则？')) return;
      try { const r = await api('/api/rules/reset', { method: 'POST', body: {} }); $('#rulesJson').value = JSON.stringify(r.rules, null, 2); renderDryRun(r.dryrun); toast('已恢复默认规则'); } catch (err) { toast(err.message, true); }
    }
  });
  const btnRules = $('#openRules'); if (btnRules) btnRules.addEventListener('click', openRules);

  /* ---- 重复文件清理 ---- */
  function openDups() {
    openModal('modalDup'); const body = $('#dupBody'); body.innerHTML = '<div class="dloading">扫描重复文件…</div>';
    api('/api/duplicates/scan', { method: 'POST', body: {} }).then(d => { S.dups = d; renderDups(); }).catch(e => { body.innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; });
  }
  function renderDups() {
    const d = S.dups || { groups: [] }, body = $('#dupBody');
    const kindLabel = { exact: '完全重复', near: '高度疑似', version: '多版本' };
    const groups = d.groups || [];
    body.innerHTML = `<div class="dup-sum"><span>可清理 <b>${d.clean_groups || 0}</b> 组 · <b>${d.clean_files || 0}</b> 个文件 · 可回收 <b>${fmtSize(d.savings_bytes || 0)}</b></span>
        <button class="btn sm" id="btnDupRescan">重新扫描</button></div>
      ${groups.length ? groups.map((g, gi) => `<div class="dup-group ${esc(g.kind)}">
        <div class="dup-head"><b>${kindLabel[g.kind] || g.kind}</b>${g.savings ? `<span>可回收 ${fmtSize(g.savings)}</span>` : ''}</div>
        ${g.items.map(it => {
          const isKeep = it.id === g.keep_id;
          const disabled = g.kind === 'version';
          return `<label class="dup-item"><input type="checkbox" data-dupdel="${esc(it.id)}" ${isKeep || disabled ? '' : 'checked'} ${disabled || isKeep ? 'disabled' : ''}>
            ${it.has_thumb ? `<img loading="lazy" src="/api/thumb/${esc(it.id)}?v=0" alt="">` : '<span class="rel-ph">▶</span>'}
            <span class="dup-name">${isKeep ? '<b class="keep">建议保留</b> ' : ''}${esc(it.name)}</span>
            <span class="dup-meta">${it.w}×${it.h} · ${fmtSize(it.size)} · ${fmtDur(it.duration)}</span></label>`;
        }).join('')}</div>`).join('') : '<div class="dloading">没有发现重复文件</div>'}
      <div class="xrow"><select id="dupMode" class="sel"><option value="recycle">移到回收站（可还原）</option><option value="library">仅从库中移除</option></select><button class="btn sm danger" id="btnDupApply">清理选中项…</button></div>
      <p class="tip">多版本（不同分辨率）默认全部保留；每组至少保留一个文件，建议保留项不可勾选。</p>`;
  }
  $('#dupBody').addEventListener('click', async e => {
    if (e.target.closest('#btnDupRescan')) { openDups(); return; }
    if (!e.target.closest('#btnDupApply')) return;
    const ids = $$('#dupBody [data-dupdel]:checked').map(x => x.dataset.dupdel);
    if (!ids.length) { toast('没有勾选要清理的文件', true); return; }
    if (!window.confirm('确认清理 ' + ids.length + ' 个文件？会先自动备份，清理后可在回收站还原。')) return;
    try { const r = await api('/api/duplicates/apply', { method: 'POST', body: { remove_ids: ids, mode: $('#dupMode').value } }); toast('已开始清理（任务 ' + r.job.id + '）'); closeModal('modalDup'); } catch (err) { toast('清理失败：' + err.message, true); }
  });

  /* ---- 批量文件名清洗 ---- */
  function openRenameClean() {
    openModal('modalRenameClean');
    $('#renameCleanBody').innerHTML = `<div class="rc-opts">
        <label><input type="checkbox" id="rcAds" checked> 去广告前缀/TG/推特</label>
        <label><input type="checkbox" id="rcCap" checked> 去容量串【42V9.4G】</label>
        <label><input type="checkbox" id="rcPlat" checked> 去平台站名前缀</label>
        <label><input type="checkbox" id="rcTech"> 去技术后缀 (-h265/-x264)</label>
        <label><input type="checkbox" id="rcSp"> 合并多余空格</label>
        <button class="btn sm primary" id="btnRcPreview">生成预览</button></div>
      <div id="rcResult"></div>`;
  }
  function rcRules() { return { strip_ads: $('#rcAds').checked, strip_capacity: $('#rcCap').checked, strip_platform: $('#rcPlat').checked, strip_tech: $('#rcTech').checked, norm_spaces: $('#rcSp').checked }; }
  $('#renameCleanBody').addEventListener('click', async e => {
    if (e.target.closest('#btnRcPreview')) {
      const host = $('#rcResult'); host.innerHTML = '<div class="dloading">生成预览…</div>';
      try {
        const r = await api('/api/rename/preview', { method: 'POST', body: { rules: rcRules() } });
        const ok = (r.items || []).filter(x => x.status === 'ok');
        S.rcItems = (r.items || []).filter(x => x.status !== 'unchanged');
        host.innerHTML = `<div class="dup-sum"><span>共 ${r.total} 部可改 · 可执行 <b>${r.ok_count}</b> 部</span></div>
          ${S.rcItems.length ? `<div class="rc-list">${S.rcItems.map(it => `<label class="rc-row ${esc(it.status)}"><input type="checkbox" data-rcid="${esc(it.id)}" ${it.status === 'ok' ? 'checked' : 'disabled'}>
            <span class="rc-old">${esc(it.old_name)}</span><span class="rc-arrow">→</span><span class="rc-new">${esc(it.new_name)}</span>${it.reason ? `<span class="rc-reason">${esc(it.reason)}</span>` : ''}</label>`).join('')}</div>
            <div class="xrow"><button class="btn sm danger" id="btnRcApply">执行重命名选中项…</button></div>` : '<div class="dloading">没有需要清洗的文件名</div>'}`;
      } catch (err) { host.innerHTML = '<div class="dloading">' + esc(err.message) + '</div>'; }
    } else if (e.target.closest('#btnRcApply')) {
      const ids = $$('#rcResult [data-rcid]:checked').map(x => x.dataset.rcid);
      if (!ids.length) { toast('没有勾选', true); return; }
      if (!window.confirm('确认重命名 ' + ids.length + ' 个文件？会先自动备份；标签/收藏/进度/合集保留。')) return;
      try { const r = await api('/api/rename/clean/apply', { method: 'POST', body: { ids, rules: rcRules() } }); toast('已开始重命名（任务 ' + r.job.id + '）'); closeModal('modalRenameClean'); } catch (err) { toast('失败：' + err.message, true); }
    }
  });

  /* ---- 我的看板 ---- */
  function fmtHMS(sec) { sec = Math.round(sec || 0); const h = Math.floor(sec / 3600), m = Math.floor(sec % 3600 / 60); return h > 0 ? h + ' 小时 ' + m + ' 分' : m + ' 分钟'; }
  function openDash() {
    openModal('modalDash'); const body = $('#dashBody'); body.innerHTML = '<div class="dloading">统计中…</div>';
    api('/api/stats').then(st => {
      const maxDay = Math.max(1, ...(st.daily || []).map(d => d.seconds));
      const bars = (st.daily || []).map(d => `<span class="bar" title="${esc(d.date)} · ${fmtHMS(d.seconds)}" style="height:${Math.max(2, d.seconds / maxDay * 100)}%"></span>`).join('');
      const topList = (arr, title) => `<div class="dash-col"><h4>${title}</h4>${(arr || []).length ? arr.map(x => `<div class="dash-li"><span>${esc(x.name)}</span><b>${x.count}</b></div>`).join('') : '<span class="tip">暂无数据</span>'}</div>`;
      body.innerHTML = `<div class="dash-cards">
          <div class="dash-card"><b>${fmtHMS(st.total_seconds)}</b><span>累计观看</span></div>
          <div class="dash-card"><b>${fmtHMS(st.today_seconds)}</b><span>今日观看</span></div>
          <div class="dash-card"><b>${st.watched}</b><span>已看打卡</span></div>
          <div class="dash-card"><b>${st.watching}</b><span>观看中</span></div>
          <div class="dash-card"><b>${st.later}</b><span>稍后再看</span></div>
          <div class="dash-card"><b>${st.rated}</b><span>已评分</span></div>
        </div>
        <h4 class="xsec-title">近 30 天观看时长</h4><div class="dash-bars">${bars || '<span class="tip">暂无观看记录</span>'}</div>
        <div class="dash-grid">${topList(st.top_roles, '最常看的角色')}${topList(st.top_authors, '最常看的作者')}</div>
        <h4 class="xsec-title">最近播放</h4><div class="dash-recent">${(st.recent || []).map(x => `<span class="dash-recent-item">${esc(x.title_zh || x.title || x.name)}</span>`).join('') || '<span class="tip">暂无</span>'}</div>`;
    }).catch(e => { body.innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; });
  }
  const btnDash = $('#openDash'); if (btnDash) btnDash.addEventListener('click', openDash);

  /* ---- 退出服务（优雅关闭后台进程） ---- */
  const btnQuitApp = $('#btnQuitApp');
  if (btnQuitApp) btnQuitApp.addEventListener('click', async () => {
    if (!window.confirm('退出视频库服务？\n\n退出后后台进程结束，本页面将无法继续使用。\n需要时重新双击「视频库-Rust.exe」即可再次启动。')) return;
    try {
      await api('/api/shutdown', { method: 'POST', body: {} });
    } catch (err) {
      const msg = String((err && err.message) || '');
      if (/403|403|forbidden|仅本机|safe mode|blocked/i.test(msg)) { toast('退出失败：' + msg, true); return; }
      // 服务已退出导致连接被断开也算成功
    }
    showQuitOverlay();
  });
  function showQuitOverlay() {
    if ($('#quitOverlay')) return;
    const o = document.createElement('div');
    o.id = 'quitOverlay';
    o.innerHTML = '<div class="quit-card"><div class="quit-logo"><svg viewBox="0 0 24 24" width="26" height="26"><path d="M8.2 5.6v12.8a.9.9 0 0 0 1.37.77l10.4-6.4a.9.9 0 0 0 0-1.54L9.57 4.83A.9.9 0 0 0 8.2 5.6z" fill="currentColor"/></svg></div><b>视频库服务已退出</b><span>后台进程已停止，可以关闭此页面了。<br>需要时重新双击「视频库-Rust.exe」即可再次启动。</span></div>';
    document.body.appendChild(o);
  }

  /* ---- 任务浮层 ---- */
  let lastJobStatus = {};
  async function pollJobs() {
    try {
      const res = await api('/api/jobs');
      const jobs = res.jobs || [], dock = $('#jobDock');
      let refresh = false;
      jobs.forEach(j => { const prev = lastJobStatus[j.id]; if (prev && prev !== j.status && (j.status === 'done' || j.status === 'failed' || j.status === 'canceled')) { refresh = true; if (j.status === 'done') toast('任务完成：' + j.title); else toast('任务' + (j.status === 'failed' ? '失败' : '取消') + '：' + j.title + (j.error ? '（' + j.error + '）' : ''), j.status === 'failed'); } lastJobStatus[j.id] = j.status; });
      const active = jobs.filter(j => j.status === 'running');
      if (!active.length) { dock.hidden = true; }
      else {
        dock.hidden = false;
        dock.innerHTML = active.map(j => { const pct = j.total > 0 ? Math.round(j.done / j.total * 100) : 0; return `<div class="job-row"><span class="job-title">${esc(j.title)}</span><span class="job-bar"><i style="width:${pct}%"></i></span><span class="job-pct">${pct}%</span></div>`; }).join('');
      }
      if (refresh) { refreshState(true); loadVideos(false); }
    } catch (e) { /* ignore */ }
  }
  setInterval(() => { if (!document.hidden) pollJobs(); }, 2500);
  pollJobs();


  /* ---- UX0: mobile drawer button + modal focus management ---- */
  (function () {
    const app = $('#app'), tb = $('.topbar');
    if (tb && !$('#btnMenu')) {
      const b = document.createElement('button');
      b.id = 'btnMenu'; b.className = 'mnav-btn'; b.type = 'button'; b.setAttribute('aria-label', '菜单'); b.textContent = '☰';
      tb.insertBefore(b, tb.firstChild);
      b.setAttribute('aria-controls', 'nav'); b.setAttribute('aria-expanded', 'false');
      b.addEventListener('click', () => app.classList.toggle('mnav-open'));
      $('#app .side').addEventListener('click', e => { if (e.target.closest('.navi,[data-col],[data-view-id]')) app.classList.remove('mnav-open'); });
      const mclose = $('#btnMenuClose');
      if (mclose) mclose.addEventListener('click', () => app.classList.remove('mnav-open'));
      const mask = $('#msheetMask');
      if (mask) mask.addEventListener('click', () => {
        app.classList.remove('mnav-open');
        if (S.filtersOpen) { S.filtersOpen = false; syncControls(); }
      });
      document.addEventListener('keydown', e => {
        if (e.key === 'Escape' && app.classList.contains('mnav-open')) app.classList.remove('mnav-open');
      });
      // 抽屉 / 筛选底部面板打开时：显示遮罩并锁定页面滚动（≤1120px 筛选为底部弹层；抽屉仅 ≤1000px 生效）
      const mq = window.matchMedia('(max-width:1120px)');
      const syncSheet = () => {
        const mOpen = app.classList.contains('mnav-open');
        const fOpen = S.filtersOpen && mq.matches;
        const open = mOpen || fOpen;
        if (mask) mask.classList.toggle('show', open);
        const wasOpen = document.documentElement.classList.contains('m-sheet-open');
        document.documentElement.classList.toggle('m-sheet-open', open);
        // 抽屉 / 底部筛选面板靠 html{overflow:hidden} 锁滚动（部分手机浏览器会因此丢掉页面滚动位置）：
        // 打开前记住位置，全部关闭且没有弹窗时恢复到原位。
        if (open && !wasOpen) overlayRememberScroll();
        else if (!open && wasOpen && !$$('.modal.show').length) overlayRestoreScroll();
        b.setAttribute('aria-expanded', mOpen ? 'true' : 'false');
        syncOverlayHistory();
      };
      new MutationObserver(syncSheet).observe(app, { attributes: true, attributeFilter: ['class'] });
      if (mq.addEventListener) mq.addEventListener('change', syncSheet); else mq.addListener(syncSheet);
      window.addEventListener('pagehide', () => document.documentElement.classList.remove('m-sheet-open'));
      syncSheet();
    }
    let lastFocus = null;
    const origOpen = openModal, origClose = closeModal;
    openModal = function (id) {
      lastFocus = document.activeElement;
      if (!$$('.modal.show').length) overlayRememberScroll(); // 第一个弹窗打开前记住列表滚动位置
      origOpen(id);
      const m = document.getElementById(id);
      if (m) {
        const dlg = m.querySelector('.dialog') || m;
        if (!dlg.hasAttribute('tabindex')) dlg.setAttribute('tabindex', '-1');
        m.setAttribute('role', 'dialog'); m.setAttribute('aria-modal', 'true');
        setTimeout(() => { try { dlg.focus({ preventScroll: true }); } catch (e) {} }, 0);
      }
      document.documentElement.style.overflow = 'hidden';
      syncOverlayHistory();
    };
    closeModal = function (id) {
      origClose(id);
      if (!$$('.modal.show').length) {
        document.documentElement.style.overflow = '';
        overlayRestoreScroll(); // 弹窗全关：恢复打开前的滚动位置，避免安卓全屏/溢出锁定时被重置到顶部
        if (lastFocus && lastFocus.focus) { try { lastFocus.focus({ preventScroll: true }); } catch (e) {} }
        lastFocus = null;
      }
      syncOverlayHistory();
    };
    document.addEventListener('keydown', e => {
      if (e.key !== 'Tab') return;
      const m = $$('.modal.show').pop(); if (!m) return;
      const f = $$('button,[href],input,select,textarea,[tabindex]:not([tabindex="-1"])', m).filter(x => !x.disabled && x.offsetParent !== null);
      if (!f.length) return;
      const first = f[0], last = f[f.length - 1], ae = document.activeElement;
      if (!m.contains(ae)) { e.preventDefault(); first.focus(); return; }
      if (e.shiftKey && ae === first) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && ae === last) { e.preventDefault(); first.focus(); }
    });
  })();


  /* ---- collection manual ordering ---- */
  let colMgr = { name: '', items: [], total: 0 };
  async function openColMgr() {
    const cols = (S.state && S.state.collections) || [];
    const c = cols.find(x => x.id === S.filters.collection);
    if (!c) { toast('请先选择一个合集', true); return; }
    openModal('modalColMgr');
    $('#colMgrTitle').textContent = '调整合集顺序 · ' + c.name;
    const body = $('#colMgrBody');
    body.innerHTML = '<div class="dloading">加载中…</div>';
    try {
      const r = await api('/api/videos?collection=' + encodeURIComponent(c.id) + '&pageSize=200&page=1&sort=role&dir=asc');
      colMgr = { name: c.name, items: (r.items || []).slice(), total: r.total || 0 };
      renderColMgr();
    } catch (e) { body.innerHTML = '<div class="dloading">' + esc(e.message) + '</div>'; }
  }
  function renderColMgr() {
    const body = $('#colMgrBody');
    const more = colMgr.total > colMgr.items.length ? `<p class="tip">合集共 ${colMgr.total} 部，这里只列出前 ${colMgr.items.length} 部；保存时其余视频保持原有相对顺序排在后面。</p>` : '';
    body.innerHTML = `<p class="tip">用 ↑ ↓ 调整顺序，保存后合集内（按合集查看时）按新顺序显示。</p>` + more +
      `<div class="cm-list">${colMgr.items.map((it, i) => `<div class="cm-row">
        <span class="cm-idx">${i + 1}</span><span class="cm-name" title="${esc(it.name)}">${esc(it.title_zh || it.title || it.name)}</span>
        <button class="btn sm" data-cmup="${i}" ${i === 0 ? 'disabled' : ''}>↑</button><button class="btn sm" data-cmdown="${i}" ${i === colMgr.items.length - 1 ? 'disabled' : ''}>↓</button>
      </div>`).join('')}</div>
      <div class="xrow"><button class="btn primary sm" id="btnColMgrSave">保存顺序</button></div>`;
  }
  $('#colMgrBody').addEventListener('click', async e => {
    const up = e.target.closest('[data-cmup]'), dn = e.target.closest('[data-cmdown]');
    if (up || dn) {
      const i = parseInt((up || dn).dataset.cmup || (up || dn).dataset.cmdown, 10);
      const j = up ? i - 1 : i + 1;
      if (j < 0 || j >= colMgr.items.length) return;
      const t = colMgr.items[i]; colMgr.items[i] = colMgr.items[j]; colMgr.items[j] = t;
      renderColMgr();
      return;
    }
    if (e.target.closest('#btnColMgrSave')) {
      const btn = e.target.closest('#btnColMgrSave'); btn.disabled = true;
      try {
        await api('/api/collections/reorder', { method: 'POST', body: { name: colMgr.name, ids: colMgr.items.map(x => x.id) } });
        toast('合集顺序已保存'); closeModal('modalColMgr'); refreshState(true); loadVideos(false);
      } catch (err) { toast('保存失败：' + err.message, true); btn.disabled = false; }
    }
  });

})();
