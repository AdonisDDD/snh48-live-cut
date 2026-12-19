# 离线验证和契约边界

从独立 Skill 仓库根目录运行。事先准备 Rust 工具链、已缓存的 Cargo 依赖、FFmpeg、ffprobe 和中文字体。证明工具与对应版本的 Rust 另行安装。下列命令假定 `verus` 可从 PATH 找到。

```sh
mkdir -p .tmp
export TMPDIR="$PWD/.tmp" CARGO_NET_OFFLINE=true
cargo test --offline --locked --manifest-path tests/Cargo.toml --target-dir .tmp/tests
verus --crate-type lib scripts/domain/mod.rs
```

[流程测试](../tests/journey.rs)在临时工作区安装模板，用合成视频、电台和[本地替身](../tests/fixture.rs)验证用户路径。项目维护者应另跑实际工作项目的 Rust 单元测试，覆盖回放适配、分片缓存和成员专属场景。不要把工作项目的账号、名册、录播和美术文件放入测试目录。

## 业务判断与执行位置

契约与可执行代码共用[领域入口](../scripts/domain/mod.rs)和[判断函数](../scripts/domain/policy.rs)。表中业务模块位于 `templates/project/live/src`，渲染器位于 `scripts/render`。按调用点核对实参，编解码和数据库的观测值需要独立验证。

| 要求 | 契约函数 | 业务调用点和验证条件 |
| --- | --- | --- |
| U01 任务范围 | task | local::run、pipeline::workflow。独立导出不可产生投稿任务，整场直发还须明确请求 |
| U02 直发预检 | remaining_ready | pipeline::workflow。剩余序号连续且完整，每条身份配色、场景、语境均已核实 |
| U03 参与者和颜色 | same_cast、cast_ready | guests::inspect。含主播的两个有序 ID 序列完全相同 |
| U04 身份声明 | declared_cast、speaker_known | guests::participants。明确空数组才是单人，成员正数、去重、排除主播，发言人属于本条 |
| U05 精确配色 | unique_match、palette_valid、toggle、rank、dark、tint | profile::named、名册 penlight、色卡和 scene。唯一命中、范围、无重复、顺序和亮度规则 |
| U06 身份迁移 | import_member | profile::colors、import_legacy。唯一正 ID 且没有现存目标行 |
| U07 成员设置 | member_write、update_host | profile::settings、work::run。写入一行并核对未改字段，点色不能切换主播 |
| U08 默认创意 | default_design | designs::select。事务内核对唯一默认项及其成员、节目和名称 |
| U09 语境与时间 | keyword_scope、unique_match、review_decision、alias_allowed、aligned、keyword_overlap | keywords::Review、Text、aligned_tokens 和 preview。主题消歧，时间严格递增且落在段内，失配回退整段 |
| U10 判断失效 | review_current、keyword_action | keywords::Scan。逐项比较转录、原片、规则、候选、视觉、完整标题及参与者，证据不全禁止直发 |
| U11 剪点和补帧 | valid、media_window、round_frames、source_time、cut_frames | render::Part、Rate、encoder、waveform 和 preview::report。区间向内取整，输出帧数按最近偶数处理平局，剪点不越界 |
| U12 真人封面 | cover_valid、completed_prefix、retain、candidate_order | plan::update、render::preflight。剩余视频必须选帧，历史前缀仍受签名和位置约束 |
| U13 场景回退 | scene_allowed | scene::design。指定场景和直发使用的默认场景必须有实现 |
| U14 独立续剪 | resume_item、local_next | local::run、summary。待补项可单独恢复，已制作项的输入须相同 |
| U15 复核 | local_review、review_target | local::current、preview::report。比对本地输入和文件，正式版本只检查方案中对应条目 |
| U16 共享依赖 | dependency、release_chain | cleanup::remove、decisions。未关闭且待处理或未复核的本地任务保护共享素材，返修链逐级核对 |
| U17 跨进程授权 | resume_scope、direct_allowed | pipeline::workflow、posting::publish。核实账号代次、配置、去向、方案、输出和关键词，范围变化须重新授权 |
| U18 制作凭据 | output_current、recover_output | ledger::verify_package、posting::Review。锁定和提交必须与同一任务、实际成片、输入和候选匹配 |
| U19 状态推进 | change、transition、outcome、continue_run | work::change、cut::finish、rejection::defer、pipeline::workflow。只前进一位或结束，跳过和退稿均不计成功 |
| U20 审核结果 | audit_result、checked、settled、collection_action | audit::check、cleanup::decisions。最新稿件可见且各项核验通过才可按公开稿清理，错误另行撤销资格 |
| U21 回执及防重 | authorize、authorize_attempt、record_receipt、recover_aid、reconcile_attempt | posting::publish、Review::receipt、audit::recover。每版本一次提交尝试，核实原账号后补缺失回执 |
| U22 合集 | remind、fill_scope | audit::check、fill。首条符合条件时提醒，限定原账号、成员、批次、目标，重复提醒由数据库唯一键拦截 |
| U23 分页 | replay_page、replay_presence | query::presence 与项目适配器。未证实结束时不得以零场作答。具体游标规则在项目内验证 |
| U24 清单刷新 | replay_consistent、needs_download、processed | query::run、recordings::remember、refresh。刷新后再判定是否需要下载，元数据冲突时保留原记录 |
| U25 清理预览 | preview_matches、cleanup_scope、removable | control::route、cleanup::preview_id、remove。核对成员、执行前后标识、归属、共享依赖和保留设置 |
| U26 审片文件 | preview_owned | preview::finish。限定本次登记的预览路径，已有文件身份须一致 |
| U27 本机输入 | credential_text | configure。只接受非空且逐字节在 33 至 126 的输入 |
| U28 安装 | replace、retire、restore、recovery_safe | scripts/installer 的 upgrade::sync 和 rollback。只撤下已识别的旧模板，冲突时保留现场 |
| U29 恢复动作 | queue_next、local_next、exit_code、readiness | control、local、reply、setup。业务阶段和检查结果映射到可行动作、退出码及分项就绪状态 |
| U30 媒体断点 | complete_playlist | media::verify_playlist。通用部分要求清单完整结束，分片格式、缓存身份、分组及回收由工作项目验证 |

## 证明以外的验收

Verus 验证纯函数的前后条件、循环不变量和整数边界。验证器统计包含循环等验证单元，不能换算为整套程序的证明比例。色卡切换的前提是传入有效且无重复的选择，GUI 从空表逐次调用。数据库约束、事务隔离、路径身份、摘要读取与比较、外部接口返回和授权来源均须另行核查。

- 以独立进程替换文件、修改配置、切换绑定和模拟回执丢失，检查旧版本不能投稿、重复执行不会多投。测试只使用隔离数据库和本地替身。
- 自定义画面的本地依赖写入 `cover_asset`、`assets` 或工作项目的 `scene_assets`。未声明的动态依赖和系统字体变化需要人工检查。
- 实际渲染后解码验证时长、帧数、区间外测试音与测试画面。真人表情、发言人归属、文字语境、色彩可读性和剪点听感仍须逐条审片。
- 只有用户授权相应业务时才查询真实服务、登录或投稿。离线替身通过不会确认真实账号有效、远端审核状态或平台当前行为。
