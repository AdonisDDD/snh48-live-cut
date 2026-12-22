---
name: snh48-live-cut
description: 偶像直播与电台切片。原生观看、独立候选库、补选、安装配置、成员偏好、关键词、连麦与应援色、逐条复核与整场直发、账号、清单下载、素材登记、辅助转录、剪辑修改、封面、复核投稿、重发上次失败的切片、合集、清理和复盘均可单独触发。仅开发工具或维护规则时不自动触发。
---

# 操作入口

中文沟通，推荐 Astra 6.3。在目标工作区运行 `./idolcut`。下表省略此前缀。下表工作流命令及 `account list` 可在末尾加 `--json` 读取 `status` 和 `next`。仅按需打开链接。时间、判断、状态和下一步以命令结果为准。

| 意图 | 入口与边界 |
| --- | --- |
| 初始化或更新 | `setup --json` 全检，单项用 `setup --for local\|replay\|transcribe\|publish\|season --json`。[初装](references/project.md#安装后配置)或[升级](references/project.md#升级已有项目)。凭据仅本机输入或扫码。只配置不查场、不下载、不投稿 |
| 添加、改色、切换 | 添加用 `member 成员`，改色用 `color 成员`，只有 `use 成员` 切换主播。重名用 `members find 姓名 --team 队伍 --generation 期数` 核实唯一 ID。明确色名时用 `color 成员 --name 色名…` 精确匹配[色卡](references/roster.md#成员与点色) |
| 查看设计、检查成片 | `preview design 成员 radio` 或 `preview design 成员 live 场次 秒数`，成片用 `preview report 目录 --cuts`。[审片与恢复](references/editing.md#本地剪辑与审片) |
| 查看和固定竖屏模板 | `settings 成员 --json` 查 `profile.creatives.live.portrait_template`。当前成员用 `design inspect live 名称` 核实。用户确认采用后才可[固定模板](references/editing.md#固定模板和按内容配图) |
| 是否有回放 | `check-live [成员] [--date 日期]` 默认北京时间昨天。`has_replay` 合计，`has_live` 视频，`has_radio` 电台。查完没命中就报 0 场。请求报错时说明原因。[查询接口](references/replay.md) |
| 已剪、列出、下载 | `status 成员 --live-id ID`、`list 日期 成员`、`download 日期 成员 --live-id ID`。[范围](references/editing.md#查清单判断范围和去重) |
| 观看、只出方案、补选 | 原件在 Source，用 `register ID 文件名 [类型 时间]` 登记。先读[独立观看](references/viewing.md)，从 `watch 成员ID 直播ID status` 续做。使用 video-tool:video-understanding，纯音频原生听取。不得以转录、抽帧或同意标志替代。只到候选库就结束 |
| 从候选制作 | `watch 成员ID 直播ID select` 按版本与事件编号生成草稿。核对[制作要求](references/editing.md#方案与修改)。`analyze ID` 只提供辅助线索 |
| 本地审片 | `preview text` 查转录、`preview frames` 抽帧、`preview audio` 回听。[参数](references/editing.md#理解整场与自主选段) |
| 制作或修改 | `render --next 方案.json`，续做传直播 ID。`cut ID revise 版本 --line 3 --text "新字幕"`。[方案](references/editing.md#方案与修改)与[质检](references/editing.md#制作当前一条并质检) |
| 标题预检 | `plan titles 方案.json --json` 离线检查标题字段。命中时按 `ordinal` 和 `field` 改写，核对未收录的艺名与译名。详见[标题规则](references/editing.md#字幕标题与封面) |
| 成员设置 | `settings 成员 --json` 查 `profile.mode` 和偏好。明确要求时用 `settings 成员 serial --json` 或 `settings 成员 direct --json` 改模式。用 `settings 成员 update` 合并偏好。[按成员入库](references/roster.md#成员设置) |
| 关注主题 | `settings global keywords` 或 `settings 成员 keywords` [按范围维护](references/roster.md#关注主题)。独立观看仅标注。制作时用 `plan keywords 方案.json --json` [判断语境](references/editing.md#逐条判断关注主题) |
| 制作并投稿 | `workflow 方案.json [去向] --json` 串行锁定当前条。省略去向时默认入集，须能唯一核实目标。已授权直发且模式为 `direct` 时，在 `--json` 前加 `--publish-all`。续做用直播 ID 替代方案路径。[去向与授权](references/publishing.md#复核和授权) |
| 串行锁定、通过 | `cut ID seal 版本 [去向]`。按[授权](references/publishing.md#复核和授权)交付，明确通过后 `cut ID publish 版本 --advance`。只推进核验通过的本条 |
| “重发这条”“重发上次失败的那条”“继续上次投稿” | 由 Agent [定位原稿并处理重发](references/publishing.md#按用户指令重发)。明确要求现在发送且唯一匹配已审核版本时，核对通过就执行一次。无需用户运行命令、查编号或再次确认。询问能否重发或约定以后再发时不投稿 |
| 恢复、检查 | `queue --json`、`audit pending` 或 `audit BV号`。锁定小节的新稿按[本机整秒规则](references/publishing.md#新稿十分钟后检查并入集)到期核验，计时中断用 `season resume`。[对账](references/publishing.md#中断恢复)、[合集](references/publishing.md#投稿前确认合集)、[退稿](references/publishing.md#退稿处理) |
| 替换已公开视频 | 按[单 P 换片](references/publishing.md#已公开单-p-换片)核对原 BV。仅换视频用 `--video-only`，保留原封面和标题。固定版式试样先从原片复现并比对。受理后用 `audit BV号 --replacement --json` 核实公开版本 |
| 收尾 | `cleanup 批次 --json` 预览，使用同次 `--apply --preview-id 标识`。[清理条件](references/publishing.md#清理) |

## 所有成员的切片默认规则

独立观看先核实隐私授权。本地路径交给原生工具可能上传文件。禁止联网或权限不足时保留断点。第一阶段只按内容与证据选段，保留风险项和全部备选。制作阶段再查模式和授权。新稿以 `art.headline` 为唯一封面主标题，投稿沿用 `YYMMDD 成员名：封面主标题`，正文只移除视觉换行。已投稿件保留原状。

直播、电台、本地预览、导出、逐条制作、直发和返修均沿用以下规则。成员创意只定构图、配色与动效。通用行为由 [Rust 渲染器](scripts/render/mod.rs) 和 [标题检查](scripts/titles.rs) 执行。发现缺陷先修通用实现，补齐[契约和验证](references/verification.md)，禁止用 Agent 逐条替换逻辑。

- 每个发言段提供校对整句、原片起止时间及发言人。程序自动分短语，按原声依次高亮，允许多行。正文、当前短语、说话人均只填色，禁止描边。不要手排推进、复制同句模拟动画或用固定关键词替代推进。
- **重音跟着原声走**。Codex 回听每条直播和电台，给确有强调的发言标注原片起音和强度，填入 `art.beats`。普通句不放大。Rust 统一控制短语变色、整句轻抬淡入、重音放大回落和停顿前淡出，按实际字形限制幅度。按[字幕规则](references/editing.md#字幕标题与封面)检查起音、峰值和回落。
- **重点词底色单独控制**。Codex 从原声选少量关键用词或笑点，按[底色规则](references/editing.md#重点词底色)填入 `art.marks`。程序在对应词的字底铺一笔发言人的浅色，跟读变色移走时底色可以继续保留。底色不触发放大或重新分词。不要逐句铺底、使用描边或把章节的装饰线画到字幕上。
- **竖屏直播由 Codex 主动按内容配题图**。先读成员固定模板，保留底板、字体、布局和装饰风格。每条独立设计题图和章节，按情节换图，不提前揭晓笑点。题图写在本条方案，禁止把具体角色或物品固化为每日默认图。无需用户供图，不设图意审核或额外直发确认。按[题图规则](references/editing.md#固定模板和按内容配图)处理未接入的题图区。
- 已固定的模板跨日期、批次和升级沿用。遇到同名画面变化、资源缺失或解析失败时恢复原实现，禁止退回基础布局、照文字重画、自动改指纹或擅自换版。试样只用于本地比较，不改变默认项。
- 非连续剪点按时间跨度只让人物视频交叉叠化，前段淡出同时后段淡入。竖屏只动左侧，横屏只动实际视频区，禁止整幅变暗或过黑。章节、题图、表情和字幕按各自的原声时间变化。电台保留原有构图、真实波形和独立表情。程序按连续选段测量响度和真峰值，逐个剪点回听。
- 短标题、封面标题、画面主题、投稿与合集单集标题不得出现 K-pop 人名，包括本名、艺名、各语种译名及别称。取内容、动作或情境作标题。程序拦截已收录的别名，另核对语境和图片内文字，存疑就改写。原声字幕忠实保留，关注主题另行判断。

## 任务边界

所有成员的直播和电台使用真人封面时，优先选表情放松、自然生动且清晰的画面。按[封面选帧要求](references/editing.md#字幕标题与封面)对比相邻帧，尽量避开表情紧绷、眨眼或说话时嘴型不自然的瞬间。

先按本次授权分流。只剪不投优先于成员默认模式。整场指覆盖全场选段，不代表投稿授权。未加 `--publish-all` 的 workflow 始终逐条复核。直发遇到 `direct_scope_changed` 时按[中断恢复](references/publishing.md#中断恢复)核对变化，禁止自动续权。

| 任务 | 操作 |
| --- | --- |
| 本地单条 | `export --local-only 方案.json --clip 序号`，序号从 1 开始 |
| 本地整场 | `export --local-only 方案.json`，身份或配色待补的条目保留，其余继续。按[本地剪辑与审片](references/editing.md#本地剪辑与审片)恢复和交付 |
| 逐条投稿 | 正式建批，每次只制作当前一条，复核通过后按授权投稿 |
| 整场直发 | 成员为 direct 且已明确授权，先核实全场，再执行 --publish-all |

本地任务不建正式批次，不运行 plan save、workflow、seal 或发布命令，不更改长期模式和正式进度。暂停或要求保留时保留进度和文件。放弃、重做、变更投稿设置须明确决定。

所有阶段优先调用已有 Rust 程序，禁止用临时脚本代办。能力不足时暂停受影响的制作，先在 Skill 内补齐通用 Rust 实现、命令说明及形式化证明。禁止自动化测试，保留旧测试源码。成员配色只从数据库读取，禁止直接改库或把成员色写入源码。

修改源码时直接编辑源文件，禁止编写脚本修改源码。允许使用 Rust 官方工具（如 `rustfmt`）直接格式化源码。禁止使用 Python，所有新增程序统一使用 Rust。

项目已有专用回放、场景或离线名册时沿用项目接入。按[代码与配置边界](references/project.md#共享代码和项目适配)维护，成员参数由数据库命令读写。

## 全流程

按成员 ID 与直播 ID 定位登记原片。先按[独立观看](references/viewing.md)完成原生观看和判断，读取 `watch` 返回的 `rules`。已剪或跳过的场次仍可分析、补选。缺原片先核实来源，不自动重下。只观看或只出方案交付候选库后结束。

制作从 `select` 生成的方案取材。仅正式制作发布时核对原范围和 `queue --json` 的 `member_id`、`mode`、`jobs`，按需建批。换成员后重新读取。改模式本身不授权投稿。已有批次按原授权续做。未绑定仍可本地剪辑。

逐条核实[连麦成员与配色](references/editing.md#连麦成员与配色)。**直发必须先补齐全部应援色**。本场剩余切片中只要有一人身份未核实、缺色或配色无效，就暂停整场直发。按 ID 复用有效配色，缺色时按用户指定色名精确匹配或等待点选。禁止用中性色、主播颜色或跳过该条来绕过。补齐后在原授权范围内按原进度继续。

正式制作时复核 `queue --json` 的 `keywords.global` 和 `keywords.member`。结合前后文、画面、原声和剪后效果逐条判断，检查暗示和同词异义。由 Codex 在制作前写入语境判断，不能把词面扫描当结论。串行交付时将相关、存疑或未核实项用 **【关键词提醒】** 单列。直发跳过相关或存疑条目，继续其余已核实无关的条目，单列 `keyword_skips`。缺少依据时先补齐再直发。

- `serial`（默认）只制作当前一条，检查画面、封面和字幕，锁定并等待用户通过。投稿核验后再剪下一条。
- `direct` 且任务已授权直发时，先核对全场方案、原声字幕、设计、账号和去向，每场一次执行 `workflow 方案.json 去向 --publish-all --json`，不先运行 `render --next`。按 `receipts` 汇报，不逐条等用户。旧待审版本和退稿返修仍单独复核。只剪不投时不用此命令。

先读当前成员的 `season cached --json`。按[合集规则](references/publishing.md#投稿前确认合集)首次配置或刷新，已有确认记录时跳过常规投稿前联网查集。投稿、查集、添加、回读各用独立登录副本，禁止把投稿文件交给其他工具。

无法核实的部分须明示。仅公开、娱乐区 tid=137 和 human_type2=1002，保留 AI剪辑 标签并独立核实声明。修改或换绑后重新复核。中断按[队列恢复](references/publishing.md#中断恢复)看 `delivery`。明确未提交时用 `cut 直播ID retry 版本号 --check --json` 核对本地原版。审核依据未变且本次发送获准，串行去掉 `--check` 直接重签并上传，直发只按原范围用 `--resume-version`。无需先 restore、重新渲染或重新审核。仅源码升级不改变已审核内容。结果不明只按原账号对账，禁止自动重投。已有回执只补核验和合集，合集未完成单列并保护文件。审核中且稿件核验通过可续剪，明确退稿单列后继续。批次结束保留处理记录和回执，只清理本批满足条件的生成物。
