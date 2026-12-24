---
name: snh48-live-cut
description: 偶像直播与电台切片。原生观看、独立候选库、补选、安装配置、成员偏好、关键词、连麦与应援色、逐条复核与整场直发、账号、清单下载、素材登记、辅助转录、剪辑修改、封面、复核投稿、重发上次失败的切片、合集、清理和复盘均可单独触发。仅开发工具或维护规则时不自动触发。
---

# 操作入口

观看中断先用 `watch 成员ID 直播ID status --json` 完整复验。续页原样传回 `continuation`，断链或声音缓存异常按[断点与调用](references/viewing.md#断点与调用)诊断恢复。缺口须区分画面概览、局部精审和全程理解。仅当前格式的同源已核实证据可用。

中文沟通。在目标工作区运行 `./idolcut`，下表省略此前缀。先按意图定位步骤，查[完整工作流、函数与参数来源](references/workflow.md)确认可用入口、输入、返回值和停止条件。只有支持结构化回执的命令才在末尾加 `--json`。

**固定参数只能写在 Rust 源码里。** 技能指令、参考页、示例和配置模板不指定固定值。Agent 只传任务变量、用户选择、实际观察、内容判断、原样回传的程序结果和有依据的授权动作。用 Rust 返回的 `tool_args` 调用视频工具，按 `request` 留证。默认值、阈值、编码、画布、动效、分区、标签和定时规则由 Rust 生成或校验，缺能力先补 Rust。禁止用示例猜数据、把确认写成默认值或将成员参数固化到通用代码。

| 意图 | 入口与边界 |
| --- | --- |
| 初始化或更新 | `setup --json` 全检，单项用 `setup --for local\|replay\|transcribe\|publish\|season --json`。[初装](references/project.md#安装后配置)或[升级](references/project.md#升级已有项目)。凭据仅本机输入或扫码。只配置不查场、不下载、不投稿 |
| 添加、改色、切换 | 添加用 `member 成员`，改色用 `color 成员`，只有 `use 成员` 切换主播。重名用 `members find 姓名 --team 队伍 --generation 期数` 核实唯一 ID。明确色名时用 `color 成员 --name 色名…` 精确匹配[色卡](references/roster.md#成员与点色) |
| 查看设计、检查成片 | `preview design 成员 radio` 只看设计示意，视频用 `preview design 成员 live 场次 秒数`。已保存候选整条试剪用 `preview clip 成员 类型 场次 序号`。导出后用 `preview report 目录 --cuts [正式版已保存方案]`。[审片与恢复](references/editing.md#本地剪辑与审片) |
| 查看和固定竖屏模板 | `settings 成员 --json` 查 `profile.creatives.live.portrait_template`。当前成员用 `design inspect live 名称` 核实。用户确认采用后才可[固定模板](references/editing.md#固定模板和按内容配图) |
| 是否有回放 | `check-live [成员] [--date 日期]`，直播和电台默认联网查发起时往前 24 小时，按返回的起止时刻汇报。明确指定日期按北京时间开播日查。`has_replay` 合计，`has_live` 视频，`has_radio` 电台。仅完整查询没命中才报 0 场。请求报错时说明原因。[查询接口](references/replay.md) |
| 已剪、列出、下载 | `status 成员 --live-id ID`、`list [成员]` 默认最近 24 小时，也可用 `list 日期 成员`。下载用 `download 开播日 成员 --live-id ID`。[范围](references/editing.md#查清单判断范围和去重) |
| 观看、只出方案、补选 | 原件在 Source，用 `register ID 文件名 [类型 时间]` 登记。先读[独立观看](references/viewing.md)，从 `watch 成员ID 直播ID status` 续做。新任务通读全文和全场声音特征，直播另用 video-tool:video-understanding 概览无声副本。所有候选、疑点和必要语境用原片联合精看或电台原声精听。只出方案到候选库结束 |
| 从候选制作 | 续剪先读 `watch 成员ID 直播ID overview`，用 `select` 按版本与事件编号取相关语境和草稿。合并已有美术字段。核对[制作要求](references/editing.md#方案与修改)。`analyze ID` 只提供辅助线索 |
| 本地审片 | `preview native` 准备原生请求。原片、试剪、复审、返修与换片一律用 Video Understanding。整场视频概览仅传一份彩色无声副本。电台只传需核实的原声区间。精看、听校、选帧和实际剪辑回到原片。成片按[审片规则](references/editing.md#理解整场与自主选段)完整听看。按时长分窗，续页只换游标。静态图用 `view_image` |
| 制作或修改 | `render --next 方案.json`，续做传直播 ID。`cut ID revise 版本 --line-id 字幕标识 --text "新字幕"`。[方案](references/editing.md#方案与修改)与[质检](references/editing.md#制作当前一条并质检) |
| 标题预检 | `plan titles 方案.json --json` 离线检查标题字段。命中时按 `ordinal` 和 `field` 改写，核对未收录的艺名与译名。详见[标题规则](references/editing.md#字幕标题与封面) |
| 成员设置 | `settings 成员 --json` 查 `profile.mode` 和偏好。明确要求时用 `settings 成员 serial --json` 或 `settings 成员 direct --json` 改模式。用 `settings 成员 update` 合并偏好。[按成员入库](references/roster.md#成员设置) |
| 关注主题 | `settings global keywords` 或 `settings 成员 keywords` [按范围维护](references/roster.md#关注主题)。独立观看仅标注。制作时用 `plan keywords 方案.json --json` [判断语境](references/editing.md#逐条判断关注主题) |
| 制作并投稿 | `workflow 方案.json [去向] --json` 制作当前条。省略去向时默认入集，须能唯一核实目标。已授权直发且模式为 `direct` 时，在 `--json` 前加 `--publish-all`。遇到 `review_creative` 先[复审成片](references/editing.md#成片创作复审)，按[去向与授权](references/publishing.md#复核和授权)继续 |
| 串行锁定、通过 | `cut ID seal 版本 [去向] --review 复审.json`。按[授权](references/publishing.md#复核和授权)交付，明确通过后 `cut ID publish 版本 --advance`。只推进核验通过的本条 |
| “重发这条”“重发上次失败的那条”“继续上次投稿” | 由 Agent [定位原稿并处理重发](references/publishing.md#按用户指令重发)。明确要求现在发送且唯一匹配已审核版本时，核对通过就执行一次。无需用户运行命令、查编号或再次确认。询问能否重发或约定以后再发时不投稿 |
| 恢复、检查 | `queue --json`、`audit pending` 或 `audit BV号`。锁定小节的新稿按[程序计时](references/publishing.md#新稿到期检查并入集)核验，计时中断用 `season resume`。[对账](references/publishing.md#中断恢复)、[合集](references/publishing.md#投稿前确认合集)、[退稿](references/publishing.md#退稿处理) |
| 替换已公开视频 | 按[单 P 换片](references/publishing.md#已公开单-p-换片)核对原 BV。仅换视频用 `--video-only`，保留原封面和标题。固定版式试样先从原片复现并比对。受理后用 `audit BV号 --replacement --json` 核实公开版本 |
| 收尾 | `cleanup 批次 --json` 预览，使用同次 `--apply --preview-id 标识`。[清理条件](references/publishing.md#清理) |

## 所有成员的切片默认规则

直播与电台从候选进入制作时，逐条读 `select` 或 `plan show` 返回的 `authoring.clips`。结合整场语境，先做[导演式分镜](references/editing.md#导演式分镜)，再按[画面标注](references/editing.md#画面标注)填写当前模板支持的内容。无重音或重点词可分别填空数组，无需解释空值。Rust 不代填答案，不使用顶层同名特效字段。重做、补剪和返修同样执行。交付或投稿前由 Agent [复审实际成片](references/editing.md#成片创作复审)，有问题自主返修，保持原授权边界。

按每条返回的 `format` 分工。节目类型取自场次登记，画面方向由 Rust 按原片旋转后的尺寸判断。不要根据文件扩展名、导出画布或封面外观推断原片类型。

- **竖屏直播**（`portrait`）按人物区保留看清的互动和反应，依据当前模板安排题图。试剪用 `live`。
- **横屏直播**（`landscape`）保留原场景、多人位置和画面文字，核对视频区与字幕带。省略 `art.chapters`，不套用竖屏固定模板。试剪也用 `live`。
- **电台**（`radio`）只听原声，记录语气、停顿、笑声和环境声，省略 `cover_at`、`art.video_rect`。按模板独立决定章节与[角色表演](references/editing.md#电台角色表演)。仅在 `reactions.required` 为真时填 `art.reactions`，可自由组合部件或用 `[]` 保持原样。封面保留原设计。试剪用 `radio`。

两类视频直播都从原视频选封面，省略 `art.reactions`。画外、被遮挡或听到但没看清的真人表情不作推断。电台成片的合成画面只能用于复审后期创作。

独立观看先核实隐私授权。本地路径交给原生工具可能上传文件。禁止联网或权限不足时保留断点。第一阶段只按内容与证据选段，保留风险项和全部备选。制作阶段再查模式和授权。新稿以 `art.headline` 为唯一封面主标题，核对 Rust 返回的完整标题与封面原文。已投稿件保留原状。

直播、电台、本地预览、导出、逐条制作、直发和返修均沿用以下规则。成员创意只定构图、配色与动效。通用行为由 [Rust 渲染器](scripts/render/mod.rs) 和 [标题检查](scripts/titles.rs) 执行。发现缺陷先修通用实现，补齐[契约和验证](references/verification.md)，禁止用 Agent 逐条替换逻辑。

- 每个发言段提供校对整句、原片起止时间及发言人。正文只写原话，多人切片由 Rust 给每句添加发言人标签和标点。程序自动分短语，按原声依次高亮，允许多行。正文、当前短语、说话人均只填色，禁止描边。不要手排推进、复制同句模拟动画或用固定关键词替代推进。
- **重音跟着原声走**。Codex 回听后只标确有强调的原片起音和强度，填入 `art.beats`。普通句不放大。Rust 按字形限制放大幅度，缓慢回落，剩余时间很短时保持峰值至换句或剪点。按[字幕规则](references/editing.md#字幕标题与封面)检查起音、峰值和衔接。
- **重点词底色单独控制**。Codex 从原声选少量关键用词或笑点，按[底色规则](references/editing.md#重点词底色)填入 `art.marks`。程序在对应词的字底铺一笔发言人的浅色，跟读变色移走时底色可以继续保留。底色不触发放大或重新分词。不要逐句铺底、使用描边或把章节的装饰线画到字幕上。
- **竖屏直播由 Codex 主动按内容配题图**。先读成员固定模板，保留底板、字体、布局和装饰风格。每条独立设计题图和章节，按情节换图，不提前揭晓笑点。题图写在本条方案，禁止把具体角色或物品固化为每日默认图。无需用户供图，不设图意审核或额外直发确认。按[题图规则](references/editing.md#固定模板和按内容配图)处理未接入的题图区。
- 已固定的模板跨日期、批次和升级沿用。遇到同名画面变化、资源缺失或解析失败时恢复原实现，禁止退回基础布局、照文字重画、自动改指纹或擅自换版。试样只用于本地比较，不改变默认项。
- 非连续剪点按时间跨度只让人物视频交叉叠化，前段淡出同时后段淡入。竖屏只动左侧，横屏只动实际视频区，禁止整幅变暗或过黑。章节、题图和字幕按各自的原声时间变化。电台保留原有构图和真实波形。程序按连续选段测量响度和真峰值，逐个剪点回听。
- 短标题、封面标题、画面主题、投稿与合集单集标题不得出现 K-pop 人名，包括本名、艺名、各语种译名及别称。取内容、动作或情境作标题。程序拦截已收录的别名，另核对语境和图片内文字，存疑就改写。原声字幕忠实保留，关注主题另行判断。

## 任务边界

视频直播按[封面选帧要求](references/editing.md#字幕标题与封面)对比相邻帧，优先选表情自然、清晰的画面。电台使用成员的封面设计和指定素材，原声没有可供选取的真人画面，省略 `cover_at`。

先按本次授权分流。只剪不投优先于成员默认模式。整场指覆盖全场选段，不代表投稿授权。未加 `--publish-all` 的 workflow 始终逐条复核。直发遇到 `direct_scope_changed` 时按[中断恢复](references/publishing.md#中断恢复)核对变化，禁止自动续权。

| 任务 | 操作 |
| --- | --- |
| 本地单条 | `export --local-only 方案.json --clip 序号`，按本次方案的条目顺序选择 |
| 本地整场 | `export --local-only 方案.json`，身份或配色待补的条目保留，其余继续。按[本地剪辑与审片](references/editing.md#本地剪辑与审片)恢复和交付 |
| 逐条投稿 | 正式建批，每次只制作当前一条，复核通过后按授权投稿 |
| 整场直发 | 成员为 direct 且已明确授权，先核实全场，再执行 --publish-all |

本地任务不建正式批次，不运行 plan save、workflow、seal 或发布命令，不更改长期模式和正式进度。暂停或要求保留时保留进度和文件。放弃、重做、变更投稿设置须明确决定。

所有阶段优先调用已有 Rust 程序，禁止用临时脚本代办。能力不足时暂停受影响的制作，先在 Skill 内补齐通用 Rust 实现、命令说明及形式化证明。禁止自动化测试，保留旧测试源码。成员配色只从数据库读取，禁止直接改库或把成员色写入源码。

修改源码时直接编辑源文件，禁止编写脚本修改源码。允许使用 Rust 官方工具（如 `rustfmt`）直接格式化源码。禁止使用 Python，所有新增程序统一使用 Rust。

项目已有专用回放、场景或离线名册时沿用项目接入。按[代码与配置边界](references/project.md#共享代码和项目适配)维护，成员参数由数据库命令读写。

## 全流程

按成员 ID 与直播 ID 定位登记原片。先按[独立观看](references/viewing.md)恢复断点和规则。直播分别核实全文、全场画面与候选音画，特别检查无对白互动、动作、情绪反应和转录异常。多人、指代不明或可能漏看时扩看原片。内容和字幕以原声为准。概览不请求音频，不计审听，不要求连续听完全场直播。按 `selection_guidance` 估算整场精选条数，随看点密度小幅浮动，保留全部备选。用户指定的范围优先。补剪复用已有观察和候选，缺原片先核实来源，不自动重下。

制作从 `select` 生成的方案取材。仅正式制作发布时核对原范围和 `queue --json` 的 `member_id`、`mode`、`jobs`，按需建批。换成员后重新读取。改模式本身不授权投稿。已有批次按原授权续做。未绑定仍可本地剪辑。

逐条核实[连麦成员与配色](references/editing.md#连麦成员与配色)。**直发必须先补齐全部应援色**。本场剩余切片中只要有一人身份未核实、缺色或配色无效，就暂停整场直发。按 ID 复用有效配色，缺色时按用户指定色名精确匹配或等待点选。禁止用中性色、主播颜色或跳过该条来绕过。补齐后在原授权范围内按原进度继续。

正式制作时复核 `queue --json` 的 `keywords.global` 和 `keywords.member`。直播核实原声与可见画面，电台核实原声与前后文。另查封面、字幕、后期图文和剪后组合，留意暗示和同词异义。由 Codex 在制作前写入语境判断，不能把词面扫描当结论。串行交付时将相关、存疑或未核实项用 **【关键词提醒】** 单列。直发跳过相关或存疑条目，继续其余已核实无关的条目，单列 `keyword_skips`。缺少依据时先补齐再直发。

- `serial`（默认）只制作当前一条，检查画面、封面和字幕，锁定并等待用户通过。投稿核验后再剪下一条。
- `direct` 且任务已授权直发时，先核对全场方案、原声字幕、设计、账号和去向，用 `workflow 方案.json 去向 --publish-all --json` 启动，不先运行 `render --next`。每次遇到新成片，Agent 自主复审，通过后用 `workflow 直播ID 原去向 --publish-all --resume-version 版本 --review 复审.json --json` 继续，直到本场完成或遇到真实阻塞。累计核对各次回执，不逐条等用户。旧待审版本和退稿返修仍单独复核。只剪不投时不用此命令。

先读当前成员的 `season cached --json`。按[合集规则](references/publishing.md#投稿前确认合集)首次配置或刷新，已有确认记录时跳过常规投稿前联网查集。投稿、查集、添加、回读各用独立登录副本，禁止把投稿文件交给其他工具。

无法核实的部分须明示。只支持公开投稿，按程序回显核对分区和标签，独立核实创作声明。修改或换绑后重新复核。中断按[队列恢复](references/publishing.md#中断恢复)看 `delivery`。明确未提交时用 `cut 直播ID retry 版本号 --check --json` 核对本地原版。审核依据未变且本次发送获准，串行去掉 `--check` 直接重签并上传，直发只按原范围用 `--resume-version`。无需先 restore、重新渲染或重新审核。仅源码升级不改变已审核内容。结果不明只按原账号对账，禁止自动重投。已有回执只补核验和合集，合集未完成单列并保护文件。审核中且稿件核验通过可续剪，明确退稿单列后继续。批次结束保留处理记录和回执，只清理本批满足条件的生成物。
