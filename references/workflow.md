# Agent 工作流与函数传参

从用户要的结果进入相应阶段，做到授权终点。一次任务可以只查场、只看、只改一行字幕或只查一条回执。完整制作的顺序是核对范围、定位原片、原生观看、保存候选、选择制作内容、校对和设计、制作、质检。只有包含投稿的任务才继续到发布、核验和批次收尾。

## 调用方式

Agent 在工作目录调用 `./idolcut`，由[启动器](../templates/project/idolcut)定位程序、按源码变更重编并转发参数。[入口](../templates/project/live/src/common.rs)的 `main → run` 分派给各 Rust 模块。`check-live` 在 `main` 单独处理，其余工作流由 `run`、[control::route](../templates/project/live/src/control.rs) 和 [work::run](../templates/project/live/src/work.rs) 按命令分派。表中省略 `./idolcut` 前缀。函数名用于查源码，Agent 无需加载 Rust 库、写 SQL 或组装 FFmpeg、上传器的内部命令。

| 数据从哪里来 | 如何传入 | 谁负责判断 |
| --- | --- | --- |
| 本次对话 | 命令名、成员、日期、类型、要做的条目、去向及授权动作 | Agent 解析范围。用户决定修改长期设置、投稿、放弃、重做、换片及保留意愿 |
| 上次回执 | 按原类型回传 ID、路径、版本、摘要、游标和指纹 | Rust 校验归属与状态。Agent 核实与本次对象一致，过期先重读 |
| 实际观察 | 观看页、语境判断、候选库通过标准输入传 JSON。制作内容写入选出的本地方案副本 | Agent 看、听、判断并写作。Rust 校验结构、覆盖、引用和时序 |
| 用户偏好 | 用成员设置、点色、账号和创意命令读写。投稿偏好留在工作项目 | Agent 按确认内容维护。Rust 读取对应成员的记录，用户在本机输入凭据 |
| 跨任务固定的参数 | 由 Rust 直接取值、推导或生成工具参数。Agent 不补写到指令、配置或方案 | 开发时改生产函数、校验与证明。授权必须另有依据 |

命令中方括号标可选部分，省略号表示按需重复。文件名、文案和原因各自作为完整参数传递，包含空格时正确引用。不得将用户文字拼成可执行脚本。成员和场次在方案中是十进制字符串，候选事件号、候选库版本和制作序号各有用途。不要把目录顺序当作 `clip_id`，也不要混用观看代次、方案修订和成片版本。

**读返回值。** [reply::start / finish](../templates/project/live/src/reply.rs) 支持在 `setup`、`member`、`use`、`color`、`settings`、`profile`、`status`、`list`、`download`、`register`、`watch`、`analyze`、`preview`、`plan`、`export`、`batch`、`queue`、`render`、`workflow`、`cut`、`job`、`posts`、`audit`、`season`、`rejected`、`cleanup` 和 `account list` 末尾加 `--json`。先看退出结果、`status`、`error`、`next`，再读业务字段和逐条结果。`check-live` 有独立 JSON 协议。其余如 `members`、`design`、`submit`、`zone` 和其他账号命令按各自输出读取。切勿把 `next` 当授权或直接当命令执行。

**同一场的类型写法随入口变化。** 查清单和创意使用 `live` 或 `radio`，手工登记使用“视频”或“电台”及带时区的 RFC 3339 时间，投稿预览的 `--kind` 使用“直播”或“电台”。按实际节目选择。相对日期以程序解析出的开播日为准。

## 准备和设置

| 入口与可变输入 | 实际调用与结果 | Agent 自行完成 |
| --- | --- | --- |
| `--help`、`--version`、`--skill-dir`、`--source-key` | 启动器与 `common::run` 返回能力、安装位置、版本或构建标识 | 先核对当前项目。只在升级或历史审核需要时保留原构建信息 |
| `sh "$SKILL_DIR/scripts/install"` 加本次安装动作 | [安装器](../scripts/installer/src/main.rs)按 `--onboard`、`--build` / `--upgrade`、`--files-only`、`--protect-git`、`--roster`、`--media`、`--palette`、`--bili` 或 `--bili-archive 本机包` 处理 | 独立工作目录按需安装。只有获准取依赖时加 `--online`。先合并实际冲突，再逐项传 `--merged 相对路径`。独立开发项目保留自己的接入 |
| `db init`、`setup [--for 范围]` | [setup::databases / check](../templates/project/live/src/setup.rs) 初始化数据库，检查本地条件。范围可选 local、replay、transcribe、publish、season | 按 `missing` 和 `readiness` 补当前任务依赖。文件存在不能证明登录有效 |
| `configure [--token-only 或 --bili-only]`、`account login`、`account manage`、`account import-legacy` | [configure::run](../templates/project/live/src/configure.rs) 与 [account::run](../templates/project/live/src/account.rs) 负责本机配置 | 引导用户用 Setup.command 或 BilibiliLogin.command 输入、扫码或管理。迁移旧登录按实际需要，绝不收发凭据 |
| `members init`、`members refresh`、`members import 完整快照 [--allow-removed 已确认ID列表]`、`members sync` | [members::run](../templates/project/live/src/members.rs) 调用 [roster::run_with](../templates/roster/src/lib.rs)。来源按需用 `--from 路径`、`--online` 或 `--yaya-cache` | 优先本地名册。只在明确授权或安装引导确认已加载时读客户端缓存。更新、导入、移除分别核对 |
| `members find 姓名 [--team 队伍 --generation 期数]`、`member 成员`、`color [成员] [--name 色名…]`、`use 成员` | [work::run](../templates/project/live/src/work.rs) 与 [profile](../templates/project/live/src/profile.rs) 解析成员、调用色卡、保存或切换。指定色名时须给成员 | 核对唯一身份和色序。补查来源和重名筛选分开。只有 `use` 切换主播，添加及点色不切换 |
| `profile`、`settings 成员 [serial 或 direct]`、`settings 成员 update` | `profile::brief / settings` 返回身份、模式、颜色、账号、创意和偏好。更新从标准输入读含变更字段的对象，可含 `live`、`radio`、`season` | 只改用户指定项，保留其余字段。变更模式不能授予本次投稿权限 |
| `settings 范围 keywords`，按意图接 `add 词…`、`remove 键…`、`person 对方成员 别名…` 或 `update` | [keywords::settings / person](../templates/project/live/src/keywords.rs)。范围是 global 或成员。update 从标准输入读含 `term`、`meaning`、`aliases`、`context` 的规则数组 | 核实名字、昵称、同音词和易混语境，先读后合并，回读生效范围。匹配只提示线索 |
| `design list`、`design save 类型 名称 构思`、`design use 类型 名称`、`design inspect live 名称`、`design pin live 名称 预览指纹` | [designs::run](../templates/project/live/src/designs.rs) 处理当前成员的直播或电台创意及竖屏模板 | 为不同成员和类型独立构图。明确采用后才固定，指纹来自实际试样比对。资源或指纹不符先排查 |

## 从定位原片到入库

| 入口与可变输入 | 实际调用与结果 | Agent 自行完成 |
| --- | --- | --- |
| `status 成员 [--live-id 场次]` | [recordings::report / single](../templates/project/live/src/recordings.rs) 核对本地素材和制作状态 | 分清文件是否存在、是否已剪、能否续看。已剪仍可独立分析 |
| `check-live [成员] [--date 日期]` | [query::check_live](../templates/project/live/src/query.rs) 默认调项目 `LOOKUP` 联网查清单。默认读 `range.start/end`，指定日期读 `date`。核对 `counts`、`items`、`has_replay`、`has_live`、`has_radio` | 只问有没有回放就到此结束。区分确实没命中、部分结果和无法查询 |
| `list [成员]` 或 `list 起日 成员 [--to 止日]`，可加 `--kind 类型`、`--live-id 场次` | 项目 `replay::run` 通过共享 `query` 解析范围、登记清单和检查素材，只有下载才可能取详情 | 两种查询默认按开播时刻筛选发起时往前 24 小时。下载按实际开播日、成员和直播 ID 限定。支持清单复用的项目可按[查询指南](editing.md#查询清单和获取素材时先检查项目)传入已验清单。禁网时保持离线 |
| `register 场次 文件名 [类型 带时区时间]` | `work::register` 绑定当前主播和 Source 内原件。已有记录可复用元数据。变更原件时核对完整信息后才加 `--replace` | 先查当前主播。手工登记要求核对归属，已登记素材观看时无须切换。用户原件始终保留 |
| `watch 成员ID 直播ID overview / status / next / evidence / history` | [watch::run](../templates/project/live/src/watch.rs) 加载原片和断点。`overview` 查摘要、话题和推荐，`status` 查全库，`evidence` 查页面，`history` 查旧版库 | 核实隐私和传送权限，读来源、代次、规则、缺口和下一步。独立分析阶段不读发布模式、账号及队列 |
| `analyze 直播ID或已登记路径` | [pipeline::analyze](../templates/project/live/src/pipeline.rs) 复用或生成辅助转录、定位 `keyword_signals` | 仅按需检索，回听核实。转录、照片和抽帧均不能充当视频观看覆盖 |

**一次观看循环。** 以下操作都以 `watch 成员ID 直播ID` 开头。每次成功后读最新返回，若当前已给出具体工具请求就直接处理，避免重复取引用。

1. `status` 确认 `standard`、来源、代次、规则、缺口和阻塞。遇到 `resolve_block` 先查原因。断链或声音缓存异常先用 `diagnose`，仅在回执指向 `recover` 时恢复，然后重读 `status`。新任务按[直播与电台混合理解](viewing.md#直播与电台混合理解)用 `prepare` 准备本地素材，`transcript` 查同源完整转录，通读后登记 `change.hybrid`。显式选择 `full` 时直接用 `next`，换模式或参数从空游标开始。
2. `next=get_metadata` 时，核实允许传送后调用宿主 Video Understanding 的 `get_metadata(返回.tool_args)`。本机路径可能上传整份文件。把返回的来源引用、时长、音轨、尺寸和帧率交给 `record` 的 `change.metadata`。
3. `next=video_view` 时执行 [Request::video_args](../templates/project/live/src/watch.rs) 生成的 `video_view(返回.tool_args)`。直播全场仅观察画面，每五秒一帧，不填原声和审听区间。按页保留真实返回、时间戳和观察。`auto_continue` 时可按原生游标连续取页，将实际审阅的页面按序放入 `change.pages`。每页 `request` 只换游标，Rust 逐页验证、提交及回读，按成功页数推进代次。中断查 `status`。
4. 直播仅上传一次整场无声副本，按同一引用概览。电台不上传整场，按原片区间精听，画面证据留空。局部精审及已有断点见[断点与调用](viewing.md#断点与调用)。超过理解时长才连续分窗。翻页沿用同一引用、窗口和参数。页内时间用媒体局部纳秒，核对 `piece.span` 和 `original_ns` 后换算到原片。不可把请求区间当作实测覆盖。
5. `record` 和 `catalog` 从标准输入读 `{source_key, generation, change}`。前两项原样取最新返回。连续交页还须在外层带回最新 `continuation`。每次只提交一种变化。缺口交 `change.gap` 的 `scope`、`range`、`reason`，按实际类型用 `overview`、`focus` 或 `full`。阻塞解除后交字符串 `resume`。必须核实累计疑点和 `context_ns` 要求，详见[断点与调用](viewing.md#断点与调用)。
6. 到 `review_signals` 查 `signals`，按需展开 `signal-detail` 或 `bins`，结合全文及直播画面提交 `change.triage`。到 `review_candidates` 用 `change.focus` 核实全部候选、疑点及语境，视频用原片联合精看，电台局部精听。核对各项覆盖，无活动窗口和阻塞后合并同一事件，按 `selection_guidance` 精选并保留备选。`catalog` 的 `change` 含最新 `evidence`、`rules`，另填整场判断 `reason`、话题时间轴 `timeline` 与 `choices`。字段见[候选及后续选择](viewing.md#候选及后续选择)。无看点可交代理由并保存空库。
7. **只看或只出方案就交付并结束。** 报告真实覆盖、缺口、推荐及备选、原片时间、具体经过、剪法和风险。仅当要制作时才用 `select`，从标准输入传 `{source_key, version, ids}`。按有序事件号取得 `path`、`selection`、`authoring`。`Record::select` 生成草稿。剪点变更先修订候选，规则变化先重判，原片变化按剩余有效证据补看。

### 一页视频怎么传参

以下为单页字段流向。批量提交时仅在外层给出起始代次，各数组项沿用单页形状。下一批以最新回执为准。实际传 JSON 时保留数字、数组、对象和布尔类型。

| 当前步骤 | 交给谁 | 参数如何组成 |
| --- | --- | --- |
| `./idolcut watch 成员ID 直播ID next --json` | Rust | 命令行只给这场的两个 ID。读取返回的 `next`，恢复中的窗口可能直接进入看视频这一步 |
| 请求素材信息 | `get_metadata` | 整个 `tool_args` 就是工具的参数对象，内含本次 `path`。不在外面再套一层同名字段 |
| 记录素材信息 | `watch … record --json` 的标准输入 | 复制本次 `source_key`、`generation`。将工具返回的 `source_ref`、`duration_seconds`、`has_audio`、`width`、`height`、`source_fps` 放入 `change.metadata` |
| 观看一页 | `video_view` | 用最新的 `tool_args`。包含 `source_ref`、`start`、`end`、`modalities`，有画面时另含 `fps`、`resolution`，续页时还有 `cursor`。工具区间单位为秒，字段由 Rust 组装 |
| 记录这一页 | `watch … record --json` 的标准输入 | 复制发起本页时的 `source_key`、`generation` 和 `request`。前两项放顶层，最后一项放在 `change.page.request`。在 `change.page` 同层补上本页返回的游标、实测帧与原声区间、实际审阅区间和 Agent 写的三项观察。这里的时间用分片局部纳秒 |
| 处理回执 | Agent | 看新 `next`。有后一页则继续看，有缺口则准备下一窗，有阻塞则按原因处理。覆盖完整后才能合并事件并交候选库 |

其中 `request.cursor` 表示本页**从哪里开始**，`change.page.next_cursor` 表示工具实际返回的**下一页从哪里开始**。这两个值可能不同。工具没有提供可靠的帧时间或音频边界时保留缺口，不能把请求范围抄作已审阅范围。

## 从候选到成片

### Agent 要写的内容

按 `authoring.clips` 的序号逐条读取[画面标注要求](editing.md#画面标注)。重音和重点词数组听校后可分别为空。章节按模板能力填写。真人表情仅从视频观察，电台后期角色表情由模板能力决定。真实制作、单条本地试剪和重新导出都会核对。

打开 `select` 返回的本地草稿。保留 `member_id`、`live_id`、各条 `watch`、`parts` 及已有的 `revision`、`clip_id`。剪点、字幕、重音、章节及角色事件均用原片秒数。按 `format` 区分竖屏直播 `portrait`、横屏直播 `landscape`、电台 `radio`。前两者从原视频选封面，后者省略 `cover_at` 和 `art.video_rect`。`authoring` 只供读取。

| 字段 | 依据及责任 |
| --- | --- |
| `title`、`art.headline`、`art.topic` | Agent 写短目录名、唯一封面主标题及按需使用的主题。Rust 从登记信息与封面主标题生成正式标题。人工核查词表以外的别名和图中文字 |
| `guests`、`lines` | 核实实际进入本条的连麦者 ID，确认无人连麦才交空数组。逐句听校。主播用 `[起点,终点,正文]`，连麦者用 `[起点,终点,正文,null,发言人ID]`。正文只填原话。Rust 查库配色，为多人切片中的每句添加发言人标签，并负责对齐、分短语、排版和高亮 |
| `storyboard.intent`、`storyboard.parts` | 直播和电台都要按[导演式分镜](editing.md#导演式分镜)逐段写镜头数组，每镜填原片 `at`、`source`、`purpose`、`treatment`。依据实际内容选择剪法 |
| `cover_at`、`art.chapters`、`layers` | 视频直播对比相邻帧选封面，电台省略 `cover_at`。按情节写章节、画题图、安排图层。读 `authoring.drawing` 获取画区与字数边界。固定模板来自成员设置 |
| `art.reactions` | 直播省略。电台 `source` 只记可听内容，后期设计写在 `treatment`。仅当 `reactions.required` 为真时按 [部件表和强度范围](editing.md#电台角色表演)填写事件数组，保持原样写 `[]`。通道之间可以重叠 |
| `art.beats`、`art.marks` | 按听到的重音写 `at`，从 `authoring.beat_levels` 选对应 `level`。按原词和发音写底色的 `at`、`word`，按需写 `occurrence`、`end`。Rust 控制实际动效、字形和边界 |

### 检查、制作和修订

| 入口与参数 | 实际调用及下一步 |
| --- | --- |
| `plan titles 方案路径`、`plan keywords 方案路径或直播ID [--review]` | [plan::check_remaining](../templates/project/live/src/plan.rs) 查标题别名。[keywords::plan_review](../templates/project/live/src/keywords.rs) 返回依据、线索和主题 ID。核对原话和指代，直播另查原画面。独立检查剪后图文与组合含义。带 `--review` 从标准输入交数组，逐项带回 `basis`，另填 `verdict`、`topics`、`reason`。相关、存疑、无关分别用 related、uncertain、unrelated。缺证据先补齐 |
| `preview native 媒体路径 [起点 终点]`、`preview text 转录路径 [起点 终点]` | [preview::run](../templates/project/live/src/preview.rs) 提供原生工具请求。按[审片规则](editing.md#理解整场与自主选段)处理 `native_review`。原片按节目类型取音画或原声，所有成片均核对完整音画。静态封面用 `view_image` |
| `preview design 成员 radio`、`preview design 成员 live 场次 秒数 [--clip 序号]` | 电台只看设计示意。视频可看所选时刻，指定候选后看实际字幕。静帧无法判断完整动效 |
| `preview clip 成员 类型 场次 序号 [--headline 文案] [--art 试样文件] [--task 任务名]` | 已存候选按原片整条渲染。竖屏和横屏用 `live`，电台用 `radio`。检查字幕推进、重音慢回落或保持、换人、封面及剪点。试样仅供本地查看。固定模板试排和复现只用于竖屏直播 |
| `export --local-only 方案路径 [--supplement] [--clip 序号]`、`export status 目录` | [local::run / status](../templates/project/live/src/local.rs) 独立导出、核对复用、报告缺项。省略序号处理整份。只剪不投不建正式批次。补剪仅在明确要求且符合原场次状态时使用 |
| `preview report 导出目录 --cuts [方案路径]`、`export review 目录 序号 复审.json`、`export close 目录 --confirmed` | 正式版须提供已保存方案。本地按目录取回分镜。Agent 按 [creative_reviews](editing.md#成片创作复审) 逐镜实听实看并登记。报告时长、大小、视频、封面、待补项和未核实项。结束或明确放弃后才关闭，关闭保留成片 |
| `preview review 任务名 复审.json` | 仅为正式换片预览登记创作复审，通过才可交给换片程序。试样与用户授权单独处理 |
| `queue --json`、`batch list`、`batch begin 直播ID…` | [control::route](../templates/project/live/src/control.rs) 读取当前成员、余下任务、模式、主题、版本和回执。[ledger::begin](../templates/project/live/src/ledger.rs) 按正式范围建批。正式方案在缺批次时也可由 `plan::prepare` 建批，已有进度先恢复 |
| `plan save`、`plan show 直播ID --json`、`render --next 方案路径或直播ID`、`cut 直播ID show` | 初稿可由标准输入给 `plan save`。show 返回路径、修订、字幕标识和 `authoring`。也可把方案路径直接给 `pipeline::render`。续做用已保存的直播 ID。`render_plan` 只生成当前一条，Agent 质检后再锁定 |
| `cut 直播ID revise 版本 [--line-id 标识 --text 新正文]` | [work::run](../templates/project/live/src/work.rs) 支持按返回的 `line_id` 或 `--line 行号` 改字并重渲染。整条修改先退回，另存修订副本再渲染。重新质检和复核 |
| `plan amend 新方案 --confirmed`、`plan supplement 补剪方案 --confirmed` | 用户决定增删、合并、重排时保留已处理前缀和原有 ID。正式补剪须检查开放批次、串行状态和已投稿记录。新项不伪造 ID |
| `cut 直播ID skip 版本`、`job 直播ID skip`、`job 直播ID reset --confirmed 原因` | 分别对应明确放弃当前条、整场余项、明确要求重做。暂停保留原进度。旧入口 `job 直播ID review` 只改制作状态，不能用于登记观看 |

只有 `analyze 直播ID`、`plan keywords`、`export --local-only`、`export status` 支持在尾部、`--json` 之前加 `--local-member 成员ID`。其他依赖当前主播的命令须先核对身份。细节见[制作与质检](editing.md)。

## 投稿、核验与恢复

**正式发布前。** 只做本地导出时跳过本节。账号、去向、稿件和任务范围分别核实。只通过标题、只批准试样、已设置直发、用户说“整场”均不能单独授权投稿。

| 入口与参数 | 调用、结果和 Agent 责任 |
| --- | --- |
| `account list`、`account check UID`、`account recent UID`、`account bind 成员ID UID [合集ID/小节ID]`、`account unbind 成员ID` | `account::run` 列本机账号、联网核身或查近期记录。按用户明确对应关系绑定和解绑。旧稿核原 UID。各操作的独立登录副本由程序管理 |
| `submit --check-config`、`submit 成片目录 --recording 原片路径 --kind 类型 [--check]` | [posting::preview](../templates/project/live/src/posting.rs) 只做本地预检。可按本条实际情况预览 `--source`、`--statement`、`--dynamic`、`--dtime`。预览选项不会改正式配置。核对用户版权、转载来源及声明，分区和标签交 Rust 处理 |
| `season cached --json`、`season list`、`season sections 合集ID`、`season configure 合集ID/小节ID` | [audit::cached / configure / default_target](../templates/project/live/src/audit.rs) 核对当前绑定下的去向。缺目标才联网定位。`suggested_title` 只是名称线索。锁定去向可用核实的小节、明确单投的 standalone 或等待建集的 awaiting-season。省略去向须能唯一确定 |
| `workflow 方案路径或直播ID [去向]` 后接 `cut 直播ID seal 版本 [去向] --review 复审.json` | 串行先制作当前一条，再复审并锁定。Agent 查实际视频、封面、字幕、时长、大小、完整标题、账号、分区、声明和去向。相关、存疑或证据不足时单列【关键词提醒】。交付并等待该版反馈 |
| `cut 直播ID publish 版本 [--advance]`、`cut 直播ID verified BV号` | 当前完整锁定版已获批准后，`cut::submit → posting::publish` 复查身份、许可和文件，上传并持久化回执。核验后才推进。已自动推进时不重复执行 verified。收到修改要求就退回本条，暂停不跳过 |
| `workflow 方案路径或直播ID [去向] --publish-all` | 仅在成员模式与本次直发授权都满足时执行。Agent 先核全场、字幕、设计、会出现的所有连麦者及配色，缺身份或配色则整场暂停。Rust 按序制作，跳过已判相关或存疑的条目，返回待复审成片 |
| `workflow 直播ID 原去向 --publish-all --resume-version 版本 --review 复审.json` | 仅用于原范围内未锁定的直发新成片。Agent 复审通过后继续，命令会投稿并推进。遇到下一条 `review_creative` 继续复审，汇总各次 `receipts`、`keyword_skips`。已锁定版本走中断恢复 |
| `posts`、`audit pending`、`audit BV号 [--aid AV号]`、`zone BV号 [--aid AV号] [--uid UID]` | posts 读本地，audit 按待办或指定原稿核实，zone 核对分区等信息。分别汇报回执、审核中、公开、退稿、`archive_verified`、`verified` 与未完成合集。失败和未知不算成功 |
| `season resume`、`season add BV号 合集ID/小节ID`、`season fill 批次 合集ID/小节ID` | Rust 登记定时待办，按 `audit::timer` 核实公开及查缺后加入并回读。中断后按原范围恢复。未建集按 `season_reminders` 提醒，用户建好后核对本批，手工已入集的只核实。添加结果不明先查证 |
| `season waive 原合集ID/小节ID BV号… --confirmed` | 用户明确决定不再补集，且原账号、公开稿和查缺均核实后，才按指定 BV 结束本地待办。不改线上稿件 |

### 出错时按真实阶段选择

先执行 `queue --json`，用成员、直播 ID、版本和稿号定位同一条，读 `jobs` 中的 `phase`、`next` 和 `delivery`。核实旧进程已退出。用户指明重发时由 Agent 找原稿，禁止自行换成另一条可重试稿件。

| 观察到的状态 | 动作与参数 |
| --- | --- |
| 渲染中断 | `cut 直播ID recover 版本` 核对原文件，按返回回到制作或复核。锁定依据改变要重新制作和审核 |
| 处于提交中且有明确未提交证据 | `cut 直播ID retry 版本 --check --json` 调 `posting::check_retry` 只读核对。当前版获准、依据一致、结果合格后，串行用 `cut 直播ID retry 版本 [--advance]`。仅需终结旧尝试用 `cut 直播ID restore 版本` |
| 续用原直发版本 | `workflow 直播ID 原去向 --publish-all --resume-version 版本` 会继续处理剩余范围，先核实仍获授权。原范围改变时停止，重新明确授权后才可单独用 `--reauthorize`，不能与恢复版本合用 |
| 已有回执或提交结果未知 | 有未登记回执用 `cut 直播ID recover-receipt 版本`。结果不明仅按原账号对账，确认已投才用 `cut 直播ID receipt BV号 [--aid AV号]` 补回执。独立确认未产生稿件后才可本机交互执行 `cut 直播ID unsubmitted 版本 --confirmed-no-post`，未知不重投 |
| 已投、审核中、已公开或仅合集待办 | 已登记回执只补核验和合集。根据回执判断能否继续剪下一条。查不到旧稿、接口失败、合集异常都不能推断从未投稿 |
| 平台明确退稿 | 说明实际原因并继续其余任务。按用户决定调用 `rejected revise BV号` 或 `rejected abandon BV号`。返修走新版本复核，保留原回执 |
| 已公开单 P 换片、同步单集标题 | 从已核对的原候选 `preview clip` 取得任务名。复现已固定试样时用 `--story 题图文件 --match-video 原任务 --task 新任务`。按[换片步骤](publishing.md#已公开单-p-换片)构建独立 [replace](../scripts/uploader/replace.rs)，传 `BV号 --task 任务名` 和授权范围内的 `--video-only` 或 `--title 完整标题`。仅同步单集用 `BV号 --sync-episode 单集ID --title 完整标题`。先预览，核对同一计划且获准后再加 `--confirm 摘要` |
| 换片已受理 | `audit BV号 --replacement` 只读核对新版本、摘要与单集。旧记录缺依据时，必须有换片前独立证据和授权才用 `audit BV号 --original-episode 原单集ID`。用普通 `audit BV号` 登记核验。受理与公开分开汇报 |

## 收尾与复盘

| 范围 | 入口及影响 |
| --- | --- |
| 预览 | 按任务名核对已看完且不需返修后用 `preview finish 任务名 --reviewed`，只处理该任务登记的预览 |
| 独立观看 | `watch 成员ID 直播ID resources` 预览，明确获准释放相应文件后才调用 `release`，从标准输入交当前 `preview_id` 和反映实际确认的布尔字段 `confirmed`。未结、共享或归属不明的继续保留 |
| 正式批次 | `batch keep 批次` 保留，明确解除后才用 `batch release 批次`。`cleanup 批次` 先预览，再用 `cleanup 批次 --apply --preview-id 本次标识`，禁止联网时用 `--offline`。[cleanup::run](../templates/project/live/src/cleanup.rs) 按归属、文件身份、共享依赖、回执和保留要求处理。冲突时重新预览 |
| 汇报与复盘 | 用 `status`、`queue`、`posts`、观看历史、方案和实际审片记录对照。Agent 总结取舍、漏项、返修、用户反馈和可复用设计。已公开、审核中、未知、跳过、待补集及暂留原因单列。保留数据库记录、回执、成员资源、用户原件和受保护材料 |

程序能验证输入之间是否一致。实际是否看清听准、语境判断是否准确、视频选帧是否自然、电台角色与原声是否协调、剪后是否改变原意，由 Agent 结合原片和成片负责。登录、授权、明确放弃和风格采用等用户决定不能由程序推断。
