# 视频库 · Rust 版

> 本地视频库（原 `video-library-go`）的 Rust 重写版本：同一套 HTTP API 与 `data/library.json` 数据格式，
> 前端 `web/` 原样复用，后端全部用 Rust 重新实现。

单文件可执行程序，零外部服务依赖：添加本机文件夹 → 自动扫描解析 → 生成缩略图 → 分面筛选 / 标签 / 收藏 / 打卡 / 合集 / 智能视图 → 页内播放（H.264 代理 / HEVC 无损换封装）/ mpv 原画播放 → 自动整理规则 / 库体检 / 重复清理 / 备份还原。

## 构建与运行

```bat
:: 需要 Rust 工具链（stable，x86_64-pc-windows-gnu 或 msvc）
cargo build --release
:: 产物：target\release\video-library-rust.exe
```

```bat
:: 运行（默认自动打开浏览器 http://127.0.0.1:8770/）
video-library-rust.exe
video-library-rust.exe --port 9000 --no-browser
:: 局域网模式：监听 0.0.0.0，启用 token 鉴权；--lan-write 放开远程写操作
video-library-rust.exe --lan --lan-write
```

发布 exe 是 Windows GUI 子系统（`main.rs` 里 `windows_subsystem = "windows"` 仅对 release 生效）：**双击运行不弹黑色终端窗口**，只自动打开浏览器页面；端口已被占用（已有实例在运行）时直接打开现有页面后退出，不会报错弹窗。从 cmd / 批处理启动时会 `AttachConsole` 挂回父控制台，终端里照常看到启动日志、可按 Ctrl+C 停止；没有终端可看时，致命错误与 panic 追加到 `data/_startup_err.log`。调试用 `cargo run`（debug 构建）仍为控制台子系统，日志直接打印。

托盘图标（任务栏通知区，资源管理器重启后自动恢复；`--no-tray` 可关闭）：左键单击 / 双击打开视频库页面；右键弹出**自绘圆角菜单**（WS_EX_LAYERED + UpdateLayeredWindow 逐像素绘制：圆角卡片、柔和投影、跟随系统深/浅色、矢量图标、悬停高亮；支持鼠标点击 / 点空白或 Esc 关闭 / ↑↓ 选择 + Enter 确认），菜单依次为
状态行（`已收录 N 部 · 端口 8770`，扫描时显示`正在扫描…`）、**打开视频库**（默认项）、**复制本机访问地址**（`--lan` 模式下变为`复制局域网访问链接`，带访问令牌）、**立即备份数据**（后台生成 `data/backups/library-*.json.gz` 快照，完成后气泡提示）、**重新扫描全部目录**、**打开数据目录**、**退出视频库**。复制链接 / 备份 / 重扫的结果都会用托盘气泡反馈。

退出服务：① 托盘右键菜单「退出视频库」；② 网页侧栏底部「退出」按钮（确认后调用本机专属接口 `POST /api/shutdown`，非本机 403）。两者都走 axum 优雅关闭，并结束仍在运行的代理转码/封装 ffmpeg。也可以直接结束进程（任务管理器或 `taskkill /F /IM 视频库-Rust.exe`）。

环境变量：`PORT`（默认 8770）、`MPV_EXE`、`FFPROBE_EXE`、`FFMPEG_EXE`。
`web/` 通过 `include_dir!` 编译期嵌入可执行文件；`role_map.json` / `title_zh.json` / `title_zh_words.json` 同样内嵌。
数据目录为 exe 同级 `data/`（`library.json`、`rules.json`、`thumbs/`、`proxy/`、`remux/`、`subs/`、`backups/`、`lan_token.txt`）。
可直接把旧版 Go 的 `data/` 拷贝过来复用，`library.json` 格式完全兼容（`parser_ver` 低于 10 时启动自动迁移）。

## 代码结构

| 文件 | 职责 |
|---|---|
| `src/main.rs` | CLI、监听地址、局域网 URL、启动流程 |
| `src/model.rs` | 全部数据结构（与 Go 版 JSON 字段一一对应：Video / Storage / Facets / PageResult / StateResp …） |
| `src/store.rs` | 存储引擎：JSON 原子持久化、迁移、筛选匹配、排序、分页、分面、状态、空间统计；标签/批量/进度/待归类 |
| `src/parser.rs` | 文件名解析流水线（角色归一、作者提取、标题中文名、作品月份、分档）——逐函数移植自 Go |
| `src/rules.rs` | 自动整理规则引擎（`data/rules.json` 默认规则包、dry-run、应用、自动标签对账） |
| `src/extras.rs` | 智能视图、合集、评分备注、统计、关联推荐、库体检、画质校正、作者归一、重复检测、忽略表、孤儿数据迁移 |
| `src/library.rs` | 扫描、ffprobe 探测、缩略图、代理转码 / 换封装任务、重命名 / 删除 / 回收站、mpv 启动 |
| `src/media.rs` | 字幕轨道与 WebVTT 转换、批量文件名清洗、合集排序 / M3U 导出 |
| `src/backup.rs` | gzip 快照备份、恢复、缓存统计与清理、自动淘汰 |
| `src/jobs.rs` | 后台任务中心（串行写任务、进度、取消） |
| `src/handlers.rs` / `src/handlers_extra.rs` | axum 路由与全部 HTTP handler、静态资源、Range 文件服务、局域网鉴权中间件 |
| `src/util.rs` | 时间/日期、SHA1 id、路径规范化、URL query 编解码、自然排序等 |
| `web/` | 前端（与 Go 版保持一致） |

### 前端主题：星舰（scifi）

侧栏「主题」里新增「星舰」主题（`web/theme-scifi.css` 样式 + `web/app.js` 里的 HUD 装饰逻辑），可随时切回任意旧主题、互不影响；所有样式都限定在 `html[data-theme="scifi"]` 下，静态资源版本升到 `ui41`：

- **视觉**：深空星野 + 星云光晕 + 透视地平线网格，青 `#38e8ff` / 紫 `#8c7dff` / 品红 `#ff4fd8` 霓虹，全息玻璃面板、切角卡片、光扫/扫描线微动效。
- **新布局（桌面端）**：侧栏变为悬浮玻璃「指挥台」；顶部新增 `VIDEO DECK // 全息媒体舱` HUD 读数条（检索结果 / 链路状态 / 舰内时间，实时同步列表计数与扫描状态）；筛选面板移到右侧「扫描阵列」；全息视频墙列宽 ≥272px（开筛选 3 列 / 关筛选 4 列）。
- **更方便挑片观看**：卡片悬停出现中央霓虹大播放键 + 扫描线；桌面端卡片底部常显操作坞（播放 / 收藏 / 打卡 / 详情 / 文件夹），不必再在缩略图上找悬浮按钮；播放器 / 详情弹窗同步换成全息玻璃风格。
- **适配**：≤1000px 隐藏 HUD 条与地平线网格，保持移动端抽屉侧栏与底部筛选面板；`prefers-reduced-motion` 下关闭动效。

### 前端主题：跃迁（warp）

侧栏「主题」里第 10 个主题「跃迁」——与「星舰」完全不同的**无侧栏全宽布局**（`web/theme-warp.css` + `app.js` 里的 `applyWarpDecor`），随时可切回其他主题：

- **取消常驻侧栏**：侧栏改为滑出式「导航舱」抽屉（顶栏 ☰ 打开、点遮罩/关闭键/选完自动收起），文件夹树、合集、主题选择器等都在抽屉里；主区域变成全宽。
- **顶部全宽 WARP 指挥舱**（JS 注入 `#warpDeck`）：品牌圆徽 + 6 个主筛选 Tab（全部视频 / 收藏 / 稍后再看 / 未看 / 播放中 / 已看打卡，实时同步计数与选中态）+ 状态灯/时钟；下方第二条圆角指令栏是大搜索胶囊 + 播放/连播/随机/批量等胶囊按钮。
- **全宽影院墙**：紧凑海报卡（桌面端关筛选 5 列 / 开筛选 4 列），标题单行、标签单行不换行；悬停弹出中央霓虹播放键 + 缩略图底部胶囊操作条（播放/收藏/打卡/详情/文件夹）；筛选面板打开时位于左侧「筛选条件」面板。
- **配色**：深空靛紫底 + 极光流带动画 + 薄荷青 `#5cffd6` / 热力粉 `#ff3d9a` / 电光紫 `#8c6bff`，圆润胶囊风格（区别于星舰的切角硬朗 HUD）。
- **适配**：≤1000px 隐藏指挥舱，保留手机端抽屉 / 底部筛选与原有网格规则，仅换皮肤；`prefers-reduced-motion` 下停止动画。

### 前端主题：放映厅（cinema）

侧栏「主题」里第 10 个主题「放映厅」（`web/theme-cinema.css` + `app.js` 里的 `applyCinemaDecor`），骨架与之前所有主题都不同，可随时切回其他主题：

- **顶部 Lightbox 灯箱导航条**（JS 注入 `#cinemaMarquee`）：金色灯泡边线 + 品牌胶片圆徽 + 文字式主筛选导航（全部 / 收藏 / 稍后再看 / 未看 / 播放中 / 已看，实时同步计数）+ `ON AIR` 状态灯与时钟。
- **全宽「银幕」Hero**（JS 注入 `#cinemaHero`）：聚焦视频的缩略图铺底 + 暖黑渐层，叠加大号衬线标题、原名、角色/作者/画质/时长/观看状态、标签 chips 与主操作——**▶ 立即放映 / 详情 / 打开文件夹 / 收藏**；右下角是金色片号（第 N 部 / 共 M 部）。
- **横向「胶片长廊」**：`#grid` 改为横向滚动胶片条（上下有胶片齿孔装饰），卡片更宽（约 280–352px）——悬停或滑到哪张，银幕就亮哪张，浏览即预览；支持滚轮横移、左右大箭头翻片、吸附停靠；卡片悬停上浮 + 金色辉光 + 底部操作条。
- **筛选面板改为右侧抽屉**：默认收起，点「筛选」滑出（遮罩 / ✕ 关闭筛选 / 点空白关闭）；侧栏改为左侧滑出「资料」抽屉（☰ 打开，选完自动收起）。
- **配色**：暖黑放映厅 + 金色 `#ffb648` + 丝绒红 `#e0453f` + 奶油字 `#f5e9d6`，衬线标题 + 等宽片号，暖光暗角与胶片颗粒背景。
- **适配**：≤1000px 隐藏灯箱条与箭头，银幕压缩为 240px、卡片约 78vw 横滑，保留手机抽屉与底部筛选；`prefers-reduced-motion` 下关闭动效。
- **精简主题**：移除「米纸（paper）」与「神奈川（kanagawa）」两套旧主题（样式、CSS 文件、选择器入口与默认回退一并清理，默认回退到「玄夜」）。

### 前端布局主题（五套新骨架：环形放映台 / 竖幕海报流 / 磁贴拼贴墙 / 指挥中心 / 分屏放映室）

在第 10 个主题「放映厅」之后又新增 5 套**页面骨架完全不同**的布局主题（`web/theme-layouts.css` 公用外壳 + 各自 `theme-*.css` + `app.js` 里的 `setup*Decor` / `apply*Decor`），可随时切回任意旧主题、不影响旧主题：

| 主题（id） | 骨架与交互 |
|---|---|
| 环形放映台 `carousel` | 顶部品牌筛选条 + 3D 景深封面轮播（`#grid` 当景深舞台，真实卡片按到中心距离做 `translateZ/rotateY`）：中间大卡常驻播放圆钮，两侧斜置封面；点侧边封面 / 箭头 / 底部缩略条 / 滚轮 / ← → 键切换；下方银幕信息面板显示标题、原名、元信息、标签与「立即播放 / 详情 / 收藏 / 文件夹」；背景随当前影片色晕染，鼠标移动有轻微 3D 倾斜 |
| 竖幕海报流 `wall` | 5 列（1280 以下 4 列 / 手机 3 列）3:4 竖版海报墙，每列以不同速度上下无缝循环流淌，覆盖整屏；鼠标进入海报墙自动暂停，悬停海报放大并露出 播放 / 收藏 / 打卡 / 详情 / 文件夹；点击海报即播 |
| 磁贴拼贴墙 `bento` | 12×6 不等格 Bento 拼贴：主推大屏（5×4）+ 竖版海报（3×3）+ 继续观看（4×2 带进度）+ 库状态统计磁贴（4×2，真实数据：当前结果总数/体积/收藏 + 已看/播放中/未看分布条）+ 大小普通卡；顶部预设 chips 与「↻ 换一批」洗牌 |
| 指挥中心 `mission` | 三栏 HUD：左栏库状态（已看率环形仪表 + 收藏/已看/播放中计数、状态分布条、存储占用、重新扫描/空间占用/数据备份/我的看板快捷按钮）；中栏 MISSION CONTROL 主放映屏（大预览 + 扫描线 + 四角取景框 + 标题/元信息/播放/详情/收藏）+ 候选队列（后 4 部）；右栏候选列表（本页全部），悬停或点击即时切换主屏预览 |
| 分屏放映室 `split` | 左 60% 常驻预览屏（大画面 + PREVIEW 标/清晰度 + 播放圆钮 + 进度条/时间）+ 标题/原名/元信息/操作按钮；右侧「节目单」面板（本页全部：缩略图 + 标题 + 角色/清晰度/帧率 + 状态/大小 + 预设 chips），点任意一行左侧立即切换预览并闪白过渡，点画面或「立即播放」才播放 |

- 这 5 套主题共用 `web/theme-layouts.css` 外壳：满屏 `100vh` 应用框架（内容区各自内部滚动）、顶部品牌 + 快速筛选条（`#layBar`，与侧栏预设同步计数）、侧栏 = 左侧滑出资料抽屉（☰）、筛选面板 = 右侧滑出抽屉（遮罩 / ✕ 关闭筛选）；pager 保留在每个布局底部。
- 所有操作（播放 / 详情 / 收藏 / 打卡 / 文件夹 / 预设筛选 / 排序 / 分页 / 搜索）都代理到真实卡片动作与现有筛选状态；`renderCards` 重绘后通过 `#grid` 的 MutationObserver 自动重建各自视图。
- 静态资源版本升到 `ui42`；测试覆盖 1440 / 1280 / 390 宽度与主题来回切换（筛选抽屉状态自动还原）、无 JS 报错。

## 与 Go 版的对应关系

- **API**：路由表、请求/响应 JSON 字段与 Go 版逐一对齐（`/api/state`、`/api/videos`、`/api/orig/{id}`、`/api/proxy/*`、`/api/remux/*`、`/api/rules*`、`/api/backups*` 等全部端点）。
- **数据格式**：`library.json` 的字段、`omitempty` 语义、视频 id（规范化路径 sha1 前 12 位）、根目录 id（`r` + sha1 前 9 位）与 Go 版一致，可无缝读取既有库。
- **解析规则**：`parser.rs` 逐函数对照 `parse.go` / `rolenorm.go` / `author.go` / `titlezh.go` / `workmonth.go` 移植，`PARSER_VERSION = 10`。
- **前端**：`web/` 目录原样复用（静态资源版本 ui42），接口完全兼容。

## 实现差异（有意为之的取舍）

- HTTP 框架换成 `axum` + `tokio`，并发模型从 goroutine 改为 async task + 阻塞线程池（扫描/探测/缩略图在 `spawn_blocking` 中执行）。
- 缩略图用 `ffmpeg` 抽帧（失败回退 `mpv --vo=image`），不再做 JPEG 质量打分优选；`data/thumbs/{id}.jpg` 命名与读取逻辑不变。
- 回收站通过 PowerShell 调用 `Microsoft.VisualBasic.FileIO.FileSystem.DeleteFile(..., SendToRecycleBin)`，行为与 `SHFileOperationW` 一致。
- mpv 窗口置前由 `src/winfocus.rs` 复刻 Go 版 `winfocus_windows.go`（`open_mpv` 起进程后异步调用）：Alt 键解锁前台锁定 + TOPMOST/NOTOPMOST 顶 Z 序 + 附加到当前前台线程输入队列后 `SetForegroundWindow` + `SwitchToThisWindow` 兜底，窗口慢启动时最多重试 3 次。
- Shell 接口选中文件在 Rust 版中简化：仅 `explorer.exe /select,"<path>"`，不再强制前台。注意 explorer 只按原始命令行解析参数，必须用 `CommandExt::raw_arg` 原样拼接 `/select,"<路径>"`；用 `Command::arg` 会让 Rust 按 CRT 规则把整串再包一层引号并转义内部引号（`"/select,\"G:\..."`），explorer 解析失败后不会打开任何窗口。
- 代理转码/换封装用 `tokio::process` 启动 ffmpeg，取消时 `taskkill /T /F` 终止进程树，进度通过 `-progress pipe:1` 解析。
- 重复检测（精确/近似/多版本）在 Rust 版中是简化实现：按「大小+时长」「规范化文件名+时长」「同角色同编号」分组，评分保留项规则一致。

## 从 Go 版迁移数据（首次运行显示库为空时看这里）

程序以 **exe 所在目录** 作为数据根（`exe 同级 data/`）。新目录的 `data/` 初始为空，所以首次双击出来是空库。
把旧 Go 项目的数据拷过来即可（`video-library-go/data/` → `video-library-rust/data/`）：

```bat
robocopy "C://Users//yzx//PycharmProjects//video-library-go//data" "C://Users//yzx//PycharmProjects//video-library-rust//data" ^
  library.json lan_token.txt backups thumbs /E
```

- 必需：`library.json`（索引与用户数据）、`thumbs/`（缩略图，缺失会重新抽帧）
- 可选：`backups/`、`lan_token.txt`（局域网固定链接）、`rules.json`、`subs/`
- `proxy/`、`remux/`、`tmp/` 是缓存，不需要迁
- 启动后会自动对已有根目录做一次增量扫描（同 Go 版行为），完成后总数/合集/标签立即可见

## 测试

- 单元测试：`cargo test`（12 个解析子系统测试全部通过；另有 3124 条生成用例与 Go 版逐字节差分对拍 0 差异）。
- 端到端测试：`tests/e2e_core.py`（55 项：扫描入库、解析、缩略图、Range 播放、收藏/标签/进度/评分、合集、智能视图、规则、查重、备份、重命名、移出库与恢复等）与 `tests/e2e_extra.py`（31 项：HEVC 识别、旁挂字幕转 VTT、H.264 代理转码、HEVC 无损换封装、规则校验、画质校正、作者归一、文件名清洗、备份恢复、缓存清理等）。
  - 运行方式：启动服务 `video-library-rust.exe --port 8897 --no-browser` 后执行 `python tests/e2e_core.py`（脚本内路径与端口按本机测试目录写死，可按需修改）。
- 兼容性验证：直接加载 Go 版真实 `data/library.json`（11188 条视频 / 236 个合集 / 89 个标签），`/api/state`、`/api/videos` 筛选分页与分面计数结果一致。

## 构建产物

`build.bat` 会把 `target/release/video-library-rust.exe` 复制为项目根目录的 `视频库-Rust.exe`（约 5.9 MB 单文件，前端与词表已内嵌）。

exe 带应用图标与版本信息（资源管理器/任务栏/文件属性可见）：`assets/app.ico`（16/24/32/48/64/128/256 七种尺寸）由 `build.rs` 在构建时解析并生成 `.rsrc` 资源节（RT_ICON + RT_GROUP_ICON + `VS_VERSIONINFO`），以 COFF 目标文件形式交给链接器，不依赖 windres / rc.exe。想换图标只需替换 `assets/app.ico`（或用 `python assets/make_icon.py` 重新生成，需 numpy + Pillow，`assets/icon-256.png` 为预览图）再 `cargo build --release`。

## 许可

个人项目，仅供本地使用。
