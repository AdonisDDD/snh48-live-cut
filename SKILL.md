---
name: snh48-live-cut
description: 偶像直播与电台切片。安装后配置、成员偏好、关键词与语境判断、连麦与应援色、串行复核与整场直发模式、账号、清单下载、素材登记、转录选段、剪辑修改、封面、复核投稿、合集、清理和复盘均可单独触发。仅开发工具或维护规则时不自动触发。
---

# 操作入口

中文沟通，推荐 Astra 6.3。在目标工作区运行 `./idolcut`。下表省略此前缀。下表工作流命令及 `account list` 可在末尾加 `--json` 读取 `status` 和 `next`。仅按需打开链接。时间、判断、状态和下一步以命令结果为准。

| 意图 | 入口与边界 |
| --- | --- |
| 初始化或更新 | `setup --json` 全检，单项用 `setup --for local\|replay\|transcribe\|publish\|season --json`。[初装](references/project.md#安装后配置)或[升级](references/project.md#升级已有项目)。凭据仅本机输入或扫码。只配置不查场、不下载、不投稿 |
| 添加、改色、切换 | 添加用 `member 成员`，改色用 `color 成员`，只有 `use 成员` 切换主播。同名指定 ID。明确色名时用 `color 成员 --name 色名…` 精确匹配[色卡](references/roster.md#成员与点色) |
| 查看设计、检查成片 | `preview design 成员 radio` 或 `preview design 成员 live 场次 秒数`，成片用 `preview report 目录 --cuts`。[审片与恢复](references/editing.md#本地剪辑与审片) |
| 是否有回放 | `check-live [成员] [--date 日期]` 默认北京时间昨天。`has_replay` 合计，`has_live` 视频，`has_radio` 电台。未知不能算零。[未接入](references/replay.md) |
| 已剪、列出、下载 | `status 成员 --live-id ID`、`list 日期 成员`、`download 日期 成员 --live-id ID`。[范围](references/editing.md#查清单判断范围和去重) |
| 原件、转录 | `register ID 文件名 [类型 时间]`、`analyze ID`。原件在 Source，失败保留断点。[选段](references/editing.md#理解整场与自主选段) |
| 本地审片 | `preview text` 查转录、`preview frames` 抽帧、`preview audio` 回听。[参数](references/editing.md#理解整场与自主选段) |
| 制作或修改 | `render --next 方案.json`，续做传直播 ID。`cut ID revise 版本 --line 3 --text "新字幕"`。[方案](references/editing.md#方案与修改)与[质检](references/editing.md#制作当前一条并质检) |
| 成员设置 | `settings 成员 --json` 查 `profile.mode` 和偏好。明确要求时用 `settings 成员 serial --json` 或 `settings 成员 direct --json` 改模式。用 `settings 成员 update` 合并偏好。[按成员入库](references/roster.md#成员设置) |
| 关注主题 | `settings global keywords` 或 `settings 成员 keywords` [按范围维护](references/roster.md#关注主题)。选段时由 Codex [判断语境](references/editing.md#逐条判断关注主题)，用 `plan keywords 方案.json --json` 核对 |
| 制作并投稿 | `workflow 方案.json 去向 --json` 串行锁定当前条。已授权直发且模式为 `direct` 时，在 `--json` 前加 `--publish-all`。续做用直播 ID 替代方案路径。[去向与授权](references/publishing.md#复核和授权) |
| 串行锁定、通过 | `cut ID seal 版本 去向`。按[授权](references/publishing.md#复核和授权)交付，明确通过后 `cut ID publish 版本 --advance`。只推进核验通过的本条 |
| 恢复、检查 | `queue --json`、`audit pending` 或 `audit BV号`。[对账](references/publishing.md#中断恢复)、[合集](references/publishing.md#投稿前确认合集)、[退稿](references/publishing.md#退稿处理) |
| 收尾 | `cleanup 批次 --json` 预览，使用同次 `--apply --preview-id 标识`。[清理条件](references/publishing.md#清理) |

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

所有阶段优先调用已有 Rust 程序，禁止用临时脚本代办。能力不足时暂停受影响的制作，先在 Skill 内补齐通用 Rust 实现、命令说明及测试，验证后续做。成员配色只从数据库读取，禁止直接改库或把成员色写入源码。

修改源码时直接编辑源文件，禁止编写脚本修改源码。允许使用 Rust 官方工具（如 `rustfmt`）直接格式化源码。禁止使用 Python，所有新增程序统一使用 Rust。

项目已有专用回放、场景或离线名册时沿用项目接入。按[代码与配置边界](references/project.md#共享代码和项目适配)维护，成员参数由数据库命令读写。

## 全流程

核对原范围和 `queue --json` 的 `member_id`、`mode`、`jobs`。换成员后重新读取。改模式本身不授权投稿。成员 ID 与直播 ID 定位，`edit_status=done` 即已剪，缺文件也不重下，`skipped` 单列。仅正式投稿流程在下载前 `batch begin ID…`。已有批次按原授权续做。理解整场、选段并创作，不要求先批整套方案。未绑定仍可剪。

逐条核实[连麦成员与配色](references/editing.md#连麦成员与配色)。**直发必须先补齐全部应援色**。本场剩余切片中只要有一人身份未核实、缺色或配色无效，就暂停整场直发。按 ID 复用有效配色，缺色时按用户指定色名精确匹配或等待点选。禁止用中性色、主播颜色或跳过该条来绕过。补齐后在原授权范围内按原进度继续。

先读 `queue --json` 的 `keywords.global` 和 `keywords.member`。有规则时从理解原片起就关注其含义。结合前后文、画面、原声和剪后效果逐条判断，检查暗示和同词异义。由 Codex 在制作前写入语境判断，不能把词面扫描当结论。串行交付时将相关、存疑或未核实项用 **【关键词提醒】** 单列。直发跳过相关或存疑条目，继续其余已核实无关的条目，单列 `keyword_skips`。缺少依据时先补齐再直发。

- `serial`（默认）只制作当前一条，检查画面、封面和字幕，锁定并等待用户通过。投稿核验后再剪下一条。
- `direct` 且任务已授权直发时，先核对全场方案、原声字幕、设计、账号和去向，每场一次执行 `workflow 方案.json 去向 --publish-all --json`，不先运行 `render --next`。按 `receipts` 汇报，不逐条等用户。旧待审版本和退稿返修仍单独复核。只剪不投时不用此命令。

无法核实的部分须明示。仅公开、娱乐区 tid=137 和 human_type2=1002，保留 AI剪辑 标签并独立核实声明。修改或换绑后重新复核。提交不明只按原账号对账。审核中且核验通过可续剪，明确退稿单列后继续。中断按[队列恢复](references/publishing.md#中断恢复)，不自动重投。批次结束保留处理记录和回执，只清理本批满足条件的生成物。
