# 离线验证和契约边界

从独立 Skill 仓库根目录运行。事先准备 Rust 工具链、已缓存的 Cargo 依赖、FFmpeg、ffprobe 和中文字体。证明工具与对应版本的 Rust 另行安装。下列命令假定 `verus` 可从 PATH 找到。

```sh
mkdir -p .tmp
export TMPDIR="$PWD/.tmp" CARGO_NET_OFFLINE=true
verus --no-cheating --crate-type lib --out-dir .tmp scripts/domain/mod.rs
```

开发验证使用形式化证明。既有测试源码只留作静态盘点，不新增、改写、运行或借用，禁止自动化测试、回环、合成媒体和归档流程验收。独立列出一般性证明、有限范围命题、固定命题、外部条件与缺口。编译、格式、静态检查和清单核对分别报告。

### 工作流参数的证明范围

[工作流](workflow.md)描述 Agent 的变量和调用顺序。以下各项是生产函数的性质。下文历史契约里的数字用于说明证明边界，不能用作 Agent 默认参数或配置模板。

| 生产函数 | 调用点和保证 |
| --- | --- |
| [viewing](../scripts/domain/viewing.rs) 的 sampling、video_options、hybrid_resolution、overview_grid、grid_page | [Window::request 与 Request::video_args](../templates/project/live/src/watch.rs) 生成纯画面概览、原片联合精看或电台原声请求。纯画面页拒绝音频、审听和跨模式游标。逐页补齐概览网格，结窗复核全序列。电台页须有原声且无帧。新增精看帧率校验、宿主时间戳和实际观察另核 |
| viewing::text_ready、contextual、merge、paging_light、checkpoint、persisted | 两类节目均核对全文完成状态、行数、摘要及通读说明。精审窗平移到有效轨道，逐段验证包含上下文或到达节目边界。续页需同身份和登记版本、非末页且在有效期内。首次、身份异常、中断恢复和结束核验完整摘要，正式制作由 eligible 重新核验来源。相同文件身份不能证明内容相同。期间检测依赖文件系统如实更新设备、inode、大小、纳秒修改和状态变化时间。恢复前应调用 status，不能凭同一时限推断进程未中断 |
| viewing::silent_grid、silent_packet、role、pcm_span | [媒体准备](../templates/project/live/src/watchmedia.rs)核对无声副本单一视频轨、时间、大小和逐包网格，尾包止于原片终点向上取整的微秒。副本不能进入精审或制作。[声音分析](../templates/project/live/src/watchaudio.rs)按解码样本序号投影纳秒并与登记音轨求交。证明覆盖整数关系和用途条件。FFmpeg 方向、色彩、选帧、重采样、补静音、探测与流复制依赖实际输出。时间网格不保证保留网格间的动作 |
| viewing::page_equivalence、resume_sequence、delta、batch_prefix | 证明新增网格与前缀拼接等价、连续代次的索引关系、头和摘要衔接以及同批重试条件。普通页读最近累计值，按新游标唯一约束追加 watch_delta，事务内核对代次并回读。恢复、异常和结窗按代次重建，逐页检查父摘要、累计值和完整请求，再回放对应窗口。常规翻页暂信已回读的前缀和 SQLite 唯一约束，历史记录损坏检测可延至复验。哈希实现、数据库隔离与持久性、宿主循环及真实观察均属外部前提 |
| viewing::library_gate、close、close_short_audio | 混合建库须全文、特征、疑点处置和全部候选原生精审通过，视频另须概览，电台不得计入画面。首次建库重新核对同源全文和声音缓存。声音特征、转录、观看页、精审及成片复审分别留证。门槛证明以实际传入的布尔值和区间为条件，不证明转录语义、声学分类、候选召回、人工标注或成片主观质量 |

断点格式更新后，独立断点头、封存窗口摘要、损坏前缀隔离、声音缓存重建、识别分段和特征块共用、精看采样、疑点累计与转录发布顺序均待专项形式化核证。普通续页暂信已回读的前缀；同会话的短期查询可复用已核身份。会话标识和续页凭据无法证明执行过程从未中断。恢复必须先查状态。数据库持久性、文件同步、原生返回和人的内容判断属于外部前提。
| viewing::review_sampling | [preview::native_review](../templates/project/live/src/preview.rs) 按完整复审或局部精看选择帧率和分辨率。电台原声不传画面参数。实际观看和主观质量由 Agent 判断 |
| [story::art_guide](../scripts/domain/story.rs) | [plan::authoring](../templates/project/live/src/plan.rs) 供 select 和 plan show 读取。题图校验使用相同画区，heading 读取同一字数上限。强度选择对应严格递增的峰值上限。回执独立于方案签名 |
| [art::chapters、check](../scripts/domain/art.rs) | [模板能力解析](../scripts/render/scene.rs)供草稿、预检与渲染共用。按节目类型、方向和章节登记决定是否可用、允许明确不分章或要求逐章配图。验证四项只在 art 内出现，必填数组不能省略，已启用的电台章节区分缺失、null 和非空数组。检查竖屏每章有图形字符串。内容另经 story、vector、cues 和 emphasis 校验 |
| [viewing::camera、picture、matches_recording](../scripts/domain/viewing.rs) | [观看探测](../templates/project/live/src/watchmedia.rs)依登记类型选择轨道。电台忽略视频流，视频必须有有效画面。无帧页只接受空画面记录。整条试剪须与登记类型匹配 |
| [viewing::radio_span、relative、listen_length](../scripts/domain/viewing.rs) | 电台从原声音轨起点减去文件起点，终点只加音轨时长，拒绝负偏移、非正时长或溢出。审听区间平移到轨内后由 gaps 和 covered 检查，project 把缺口投回原片。候选沿用同一边界，预检和渲染共用音轨终点。请求解码时向上对齐到采样边界，measured 按原请求和实际解码长度取短。时间戳、流选择、解码输出和实际听取属于外部观测 |
| [viewing::native_window_ns、window、rejected_span](../scripts/domain/viewing.rs) | 概览整文件交宿主，电台默认仅传精审区间。时间窗口从缺口起点连续前进。旧电台连续模式文件过大被拒时，备选片长严格缩短且有下界，实测文件大小后决定是否再缩短。电台空白画面 MP4 按原声计时。宿主传输和报错、解码、画质与实际审阅另核 |
| [viewing::proxy_bitrate、whole_proxy](../scripts/domain/viewing.rs) | 视频原片超限后由 [whole_video](../templates/project/live/src/watchmedia.rs) 生成单个观看副本。证明返回的视频码率满足上下界且与原声估计码率之和不超过时长预算。验收同时要求实际大小合规、覆盖全长、末尾取整不足一帧、两轨起点相同和原声包核对通过。音频包摘要与时间戳由 ffprobe 获取，编码、探测、摘要比较、视觉质量、工具接收和实际审听另核。副本随临时观看文件登记，剪辑仍以原片为准 |
| [art::format、scene_name、video_fields、preview_allowed](../scripts/domain/art.rs) | [版式](../scripts/render/scene.rs)依据节目类型和旋转后的方向选择。横屏不继承竖屏默认设计，电台拒绝选帧和视频区字段。仅竖屏可试排固定版式或按指纹复现。wire::story 限制试样键，不能将角色试样作为已固定竖屏稿复现 |
| [art::registry、invalid_reaction、compatible、separated](../scripts/domain/art.rs) | [Features::check](../scripts/render/chapters.rs) 逐项核对登记名、通道、效果、事件形状、强度、起点顺序和连续原声区间。失败返回首个无效下标。任意两个同通道事件不重叠，异通道无需等前一项结束 |
| [art::weight、first_visible、compose](../scripts/domain/art.rs) | 空间叠放按登记顺序，每个部件选首个正权重，未命中为零。左闭右开，遮盖部件全强度，其余按进出透明度和整数强度计算。封面或视频返回空向量。角色注册、实际绘制、JSON 投影、场次读取和语义复审另核 |

制作时，[方案保存](../templates/project/live/src/plan.rs)核对待处理区间，[本地导出](../templates/project/live/src/local.rs)核对本次选中条目，[直发](../templates/project/live/src/pipeline.rs)在锁定范围前核对待制项。实际候选预览和[最终渲染](../scripts/render/mod.rs)再次按当时的版式执行同一检查。无候选的设计示意不提供审听证据。以上为生产调用点核对，Verus 覆盖所列领域函数，调用层的输入读取和副作用需单独核实。

| 生产函数 | 调用点和保证 |
| --- | --- |
| [submission_zone、copyright_choice](../scripts/domain/mod.rs) | [posting::config / options](../templates/project/live/src/posting.rs) 对缺省和一致的旧分区得到相同结果，拒绝冲突。仅识别支持的版权选项。Serde 层另拒绝非整数旧分区。旧快照仍由原回执读取 |
| [season::suggested_title](../scripts/domain/season.rs) | [control::route](../templates/project/live/src/control.rs) 将原成员名和固定后缀拼成查找提示。目标绑定仍走 default_target 和实际查集 |

独立名册安装复用 `editing::same_bytes` 核对已有程序。链接、权限、文件写入、编译器与外部进程结果属于环境观测。安装器初始配置、分发器对文档字面量的筛查、Serde 编解码、宿主工具参数传递和实际审听不计入上述证明。人工审查仍须核对固定值是否从其他文字、模板或外部文件进入调用。

### 分镜与成片创作复审

[director::in_shot](../scripts/domain/director.rs) 对已投影的方案事件核对区间相交和时点归属。恰好在边界开始的事件归后镜，跨镜的发言、表情会关联所有相交镜头。复审材料从制作方案提取引用，不要求另填一份动效时间。引用说明计划，实际显示仍需核对成片。

- [director::check、coverage、reviewed_coverage](../scripts/domain/director.rs) 对实际剪段逐组校验。意图、观察、作用与处理文字含非空白字符。每段首镜对准段首，段内原片纳秒严格递增，以后继起点或段末为排他终点。证明每段内任一时刻唯一归属一镜。复审通过推出原分镜有效，且每镜同位置、同原片时间有实际观察字段。允许整段一镜，无重音或重点词数量要求。
- [clock::first_visible](../scripts/domain/clock.rs) 在有效帧时钟上返回首个命中镜头区间的帧或无命中，沿用原 visible 契约。[shot_frames](../scripts/render/mod.rs) 用正式渲染的分段取整、frame 和 extend 计算成片位置。[director::sample](../scripts/domain/director.rs) 只在非空且不越界的帧区间取中间帧。报告使用成片帧率和帧数。时间投影、媒体探测、实际取帧和文件读写在证明边界外。
- [signature::edited_storyboard](../scripts/domain/signature.rs) 证明替换分镜会改变送入编码器的字段序列。[director::accept](../scripts/domain/director.rs) 等价于非空绑定匹配、明确通过、整条观察齐全及逐镜检查成功。[复审入口](../templates/project/live/src/preview.rs) 以当前目录或换片任务、剪点、分镜、视频与封面摘要计算绑定。本地登记、正式封存、投稿重核和换片资格复用此检查。旧稿不补写复审。实际 JSON 解析、摘要和文件身份是外部观测。
- [director::pending_review](../scripts/domain/director.rs) 要求当前直发待审版本、阶段、范围均匹配，且未锁定、没有活动提交尝试和稿件。制作回执和待审版本同事务保存，跳过项不登记。新渲染交回 Agent，原版已锁定续跑仍走 delivery::resume_direct。换片通过后同事务登记复审记录和许可依据。核对这些生产调用点不等于证明 SQLite、网络、外部命令或 Agent 已真实听看。内容判断、叙事效果和用户授权仍须独立核实。

### Clippy 检查

各工具有独立的 Cargo 工作区。准备 Rust 1.100.1 和对应的 Clippy，在格式化后检查生产目标。转录工具另需按[媒体环境](project.md)设置 `SHERPA_ONNX_LIB_DIR`。

```sh
cargo +1.100.1 clippy --offline --locked --manifest-path scripts/uploader/Cargo.toml --target-dir .tmp/upload -- -D warnings
```

在 Skill 根目录依次换用 `templates/roster`、`scripts/installer`、`scripts/palette`、`scripts/speech` 和 `scripts/uploader` 中的 `Cargo.toml`，分别指定临时构建目录。主程序用安装后的工作项目 `live/Cargo.toml` 检查，以覆盖项目适配和专属场景。共享规则在主程序里被调用，并不代表各独立工具都会使用其导入项。

## 业务判断与执行位置

契约与可执行代码共用[领域入口](../scripts/domain/mod.rs)和[判断函数](../scripts/domain/policy.rs)。上面的 Verus 命令同时运行[独立回归命题](../scripts/domain/checks.rs)。这些命题直接调用生产函数，覆盖了原来由部分 Rust 单元测试抽样检查的输入。仅运行 Cargo 会跳过这些证明。表中业务模块位于 `templates/project/live/src`，渲染器位于 `scripts/render`。按调用点核对实参，编解码和数据库的观测值需要独立验证。

| 要求 | 契约函数 | 业务调用点和验证条件 |
| --- | --- | --- |
| U01 任务范围 | task | local::run、pipeline::workflow。独立导出不可产生投稿任务，整场直发还须明确请求 |
| U02 直发预检 | remaining_ready | pipeline::workflow。剩余序号连续且完整，每条身份配色、场景、语境均已核实 |
| U03 参与者和颜色 | same_cast、cast_ready | guests::inspect。含主播的两个有序 ID 序列完全相同 |
| U04 身份声明 | cast::participants、declared_speaker | guests::participants。明确空数组才是单人，逐个检查字符串成员、查重、排除主播，输出严格递增且成员集合不变，每位发言人属于本条 |
| U05 精确配色 | unique_match、palette_valid、toggle、rank、dark、tint | profile::named、名册 penlight、色卡和 scene。唯一命中、范围、无重复、顺序和亮度规则 |
| U06 身份迁移 | import_member | profile::colors、import_legacy。唯一正 ID 且没有现存目标行 |
| U07 成员设置 | member_write、update_host | profile::settings、work::run。写入一行并核对未改字段，点色不能切换主播 |
| U08 默认创意 | default_design | designs::select。事务内核对唯一默认项及其成员、节目和名称 |
| U09 语境与时间 | topics::validate、unique_match、review_decision、alias_allowed、aligned、keyword_overlap | keywords::Review、Text、aligned_tokens 和 preview。主题名或键只能对应唯一一行，每行最多引用一次。时间严格递增且落在段内，失配回退整段 |
| U10 判断失效 | topics::ordered、review_fields、topics::action | keywords::Scan。七项证据按转录、原片、规则、候选、视觉、完整标题及参与者的顺序保存。逐项比较，启用规则时证据不全禁止直发 |
| U11 剪点和补帧 | valid、media_window、valid_rate、frame_count、round_frames、preview_index、frame_time、source_time、cut_frames | render::Part、Rate、sample_clock、encoder 和 preview::report。用帧率分子、分母和纳秒直接计算商与余数，平局取偶，至少一帧。预览帧不越界，采样中点截在结束前一纳秒 |
| U12 真人封面与返修 | cover_valid、completed_prefix、work_bounds、retain、candidate_order | plan::work_window、plan::update、render::preflight。普通修改检查未完成部分，单条返修只检查该位置。其他已处理条目仍受签名、状态和位置约束 |
| U13 场景回退 | scene_allowed | scene::design。指定场景和直发使用的默认场景必须有实现 |
| U14 独立续剪 | resume_item、local_next | local::run、summary。待补项可单独恢复，已制作项的输入须相同 |
| U15 复核 | local_review、review_target | local::current、preview::origin、preview::report。预览在套用临时标题或题图前核对成员、场次、序号、候选和原签名。上传器另外核对批次、修订、原投稿版本与文件摘要 |
| U16 共享依赖 | dependency、release_node、release_chain | cleanup::remove、decisions。按版本检查换片记录。核验未完成的节点不可释放，也不能经返修关系跳到已公开的后续节点。未关闭且待处理或未复核的本地任务保护共享素材 |
| U17 跨进程授权 | resume_scope、direct_index、authorization::permit、can_submit | pipeline::workflow、render_plan、DirectRun::clip 和 posting::publish。成员、场次、起点、总数和两张列表长度相符才换算下标。复核记录须匹配本次授权、账号代次、配置、去向、方案、输出和关键词 |
| U18 制作凭据 | output_current、recover_output | ledger::verify_package、posting::Review。锁定和提交必须与同一任务、实际成片、输入和候选匹配 |
| U19 状态推进 | change、transition、outcome、finish_step、continue_run | work::change、cut::finish、rejection::defer、pipeline::workflow。只前进一位或结束，跳过和退稿均不计成功，计数不能超过总数。返修允许已有计数超过返修位置 |
| U20 审核结果 | audit_result、checked、settled、collection_action | audit::check、cleanup::decisions。最新稿件可见且各项核验通过才可按公开稿清理，错误另行撤销资格 |
| U21 回执及防重 | authorize、authorize_attempt、can_submit、can_record、record_receipt、recover_aid、reconcile_attempt | posting::publish、Review::receipt、audit::recover。提交判断同时检查授权与历史尝试。登记回执要求处于提交阶段、候选与版本一致、原账号匹配且未重复。并发排他与写入依赖实际事务 |
| U22 合集 | remind、fill_scope | audit::check、fill。首条符合条件时提醒，限定原账号、成员、批次、目标，重复提醒由数据库唯一键拦截 |
| U23 分页 | replay_page、replay_presence | query::presence 与项目适配器。未证实结束时不得以零场作答。具体游标规则在项目内验证 |
| U24 清单刷新 | replay_consistent、needs_download、processed | query::run、recordings::remember、refresh。刷新后再判定是否需要下载，元数据冲突时保留原记录 |
| U25 清理预览 | preview_matches、cleanup_scope、removable | control::route、cleanup::preview_id、remove。核对成员、执行前后标识、归属、共享依赖和保留设置 |
| U26 审片文件 | preview_owned | preview::finish。限定本次登记的预览路径，已有文件身份须一致 |
| U27 本机输入 | credential_text | configure。只接受非空且逐字节在 33 至 126 的输入 |
| U28 安装 | replace、retire、restore、recovery_safe | scripts/installer 的 upgrade::sync 和 rollback。只撤下已识别的旧模板，冲突时保留现场 |
| U29 恢复动作 | queue_next、local_next、exit_code、readiness | control、local、reply、setup。业务阶段和检查结果映射到可行动作、退出码及分项就绪状态 |
| U30 媒体断点 | playlist::parse、vod、measurements、within_seconds | media::playlist、verify_playlist、inspect。逐行分类后完整配对、累计时长并要求结束。对 ffprobe 数字串按纳秒精确比较，再按毫秒取整。分片缓存、分组及回收由工作项目验证 |
| U31 字幕推进 | aligned、phrase_cursor、forward、phrase_in_row、dialogue_edges | progression::anchors、Painter::frame 和 caption。时间有效才作锚点，选取截至当前的最后一个短语。原片时间前进时游标不回退，整段落在同一行才换色。给定发言人和首末行标志，验证姓名和标点的确切文本。首行显示姓名及正文开括号，末行闭合，无发言人标签时不添加字符。身份读取、首末非空行判定及字形布局另验 |
| U32 无描边 | fill_only | scene::check_ink 在实际绘制前读出独立文字层的 SVG 文本样式。至少有一个文字段，且每段有填色、无描边才通过 |
| U33 人物叠化 | dissolve、extend | graph::connection 只接收人物流。每侧最多占相邻两段各自的三分之一，至少两帧。叠化中心位于原剪点，两侧补帧和重叠时长抵消 |
| U34 标题限制 | at、title_hit、any_title_hit | titles::forbidden 在两组规范化字节上检查所有别名和位置。plan、render、posting、upload、replace 共用，字幕正文不进入标题匹配 |
| U35 竖屏模板 | portrait_target、portrait_allowed | scene::verify_portrait。仅对已登记模板的竖屏视频产生校验结果。默认名称、单条选择、人物区和校准画面必须同时一致。基础校准覆盖封面、正片、题图区、字体与多行字幕。登记动效后附加十帧 Painter 渲染。实际日期、字幕、重音和本条题图不进入校准画面 |
| U36 章节切换 | chapter_index、mixing::panel、story::select | chapters::story 和 chapter。开始时间包含在内，下一章起点归下一章。封面取原片选帧时间，首章之前的封面取第一张图 |
| U37 重音幅度 | accent_peak、magnify、placement | caption。原始比例为 1000，三档上限为 1100、1180、1300。有效空间上限也约束实际比例，普通句和回落后比例均为 1000 |
| U38 重音时序 | motion_at、beat_ms、ease、ramp、bounce、pulse_order、brief_hold、release_order | Painter::frame。未到起点或不在保留发言内时相位为零。短窗口上升后保持，任意两个有序采样相位不下降。长窗口峰值后单调回落，同一时刻不低于原曲线。固定版式指纹保留独立的参考相位，不传入成片 |
| U39 进出场 | motion_at、entrance、ramp_ms、no_second_peak | Painter::frame。先按纳秒判断是否短于 400 毫秒。短句全亮，恰好 400 毫秒时前 80 毫秒不能全亮。独立一句的任意三个有序采样点，中间透明度不会同时低于两端。透明度为 40 至 1000 千分比，位移至多 8 像素 |
| U40 排版边界 | fits、scale_limit、placement | caption。以实测字形到固定中心的外取整半径为输入，核对缩放和位移的合计边界，尺寸乘法使用宽整数 |
| U41 章节与图层 | mix、reveal | story::frame、draw 和 art::compose。交替权重相加为 1000，新图不提前出现。独立图层在区间外为零，完全遮盖的部件在区间内保持不透明 |
| U42 转场范围 | blend_tracks、half_cut_ms | mixing::plan 与 graph::overlay。始终排除底板，只有非连续视频才选择人物轨。按原片跳过时间选择单侧 100、150、200、250 或 300 毫秒 |
| U43 帧数与音量 | overlap_frames、trim_db | mixing::plan 和 dynamics::measure_audio。按有理数帧率计算单侧目标帧数，实际长度再经 U33 约束。音量调整限制在 −6 至 +4 dB，短段、极安静或峰值过高时不增益 |
| U44 重点词跨行 | plain、word_hits、select_hit、locate、stable_mark、mark_in_row | 去 LF 后列出全部重叠命中，按字节位置严格递增。未指定次序时要求唯一，指定时从一开始计数。拒绝起止落在 UTF-8 续字节上的命中。修订后重复词等次数换位也需重标。Visible::probe_row 计算与当前行的交集，字体布局仍需实测 |
| U45 底色时序 | mark_window | marks::parse。起止区间非空，位于原声发言和连续保留片段之内，与上一处不重叠 |
| U46 底色透明度 | mark_opacity、mark_alpha | marks::visible 和 Visible::paint。区间外为零，区间内不超过整句透明度。深色文字下色带的八位透明度上限为 204，浅色文字下为 70。计算不读取短语游标和重音强度 |
| U47 字幕区留白 | caption_slot | 成员场景传入题图下界、章节上界和间距。可用区间足够且位于 1080 像素画布内时返回中心和偶数高度。两侧至少保留指定间距，取整误差至多 1 像素 |
| U48 已审视频复现 | matched_render | preview::run 接收本次渲染返回的 PortraitCheck。缺少校验结果、横屏、音频、非标准人物区、未登记或指纹不符均不能通过。还须无版式覆盖、原试样身份及来源有效、候选已公开且新旧视频摘要相同 |
| U49 换片范围 | can_replace、replacement_cover、payload_allowed | replace::edit_plan 及填入新视频后的正文检查。仅换视频必须保留非空的原题和封面字节，不能选择上传封面。仅视频登记必须使用该模式 |
| U50 换片公开核验 | archive_ok、public_edition、episode_verified | audit::edition。创作中心、公开页和唯一分 P 必须指向不同于旧版的正 CID。已入合集还须命中原单集且 CID 相符。既有单集无身份依据时不能据当前页自行认领。后补授权和旧记录重验另测 SQLite |
| U51 重复换片与清理 | replacement_input、same_bytes、replacement_ready、edit_current | replace::main 首次仅换视频比对初投封存摘要，此后比对最近换片摘要及 CID。证明包含比较基准选择和摘要字节相等判断。上传和清理都要求最新换片已核实，摘要来源及计算须另外验证 |
| U52 合集单集身份 | episode_identity、edit_destination | replace::main 和 audit::edition。只接受正的单集编号。原目标不得漂移。独立稿后补合集需登记目标、核实当前 CID 并绑定公开单集编号。旧回执缺号时须另行对照 |
| U53 方案归属 | plan_member、plan_scope、saved_plan、no_transfer | plan::plan_keys 只取 JSON 字符串。契约直接检查成员字节、非空场次字节和修订号。拒绝缺失、前导零、符号、空白、溢出和其他成员。保存后的同一组字段不可复用于其他成员、场次或修订号。平台 UID 仍按文本核对 |
| U54 字幕时间插值 | gap_slots、gap_time、interpolate、emphasis_anchor、same_times | alignment::align。结果与锚点序列等长，保留已知时间，空位取相邻原锚点间的整数插值。对递增的非负区间保证前锚点 ≤ 结果 < 后锚点。重音选择不改变插值结果 |
| U55 精确秒数 | parse_ns、cut、interval、listen、meter | plan::range、preview、dynamics。由数字串验证语法、精度和范围。剪段至少 50 毫秒，原生预览按有效轨道校验起止，转录筛选按纳秒比较半开区间。旧 listen 的时长约束不参与原生预览。实际文本输出和 FFmpeg 读入另验 |
| U56 换片回执链 | edit_response、journal::tip、edit_path、journal::ready、journal::unchanged | replacement::latest、preview、replace。提议顺序与逆序索引须互逆，每条记录恰好使用一次。正 CID 相邻衔接且无环，疑似受理只允许在核查模式的链尾。上传后须重查相同摘要及核验状态。原始文件枚举、拒绝响应过滤和候选排序另验 |
| U57 转录分段 | pcm::decode、energy、segment、consumption、speech_cut、pcm_advance | 从单声道 s16le 原始字节算 151 个等长窗口的精确整数平方和。取首次最小值，短尾段全保留，拒绝奇数字节，推进不丢样本。浮点舍入曾造成的近似同分可能改变切点。实际解码、缓冲搬移、识别及断点文件另验 |
| U58 语音字符对齐 | score_row、scores、measured、align、source、matrix_limit | progression::Line::new 调用[对齐函数](../scripts/domain/alignment.rs)。验证后缀最长公共子序列递推、ASCII 大小写、同分先跳过字幕字、相同时间不重复设点。字符数乘积大于 65536 或任一序列为空时只保留端点。重音必须在输入词表中有相同字符和时间。识别、筛选语音窗口和分词另验 |
| U59 剪点与帧时钟 | cut_from_digits、cue_clock、frame_total | 对非负、可精确表示的三位小数秒数，从数字序列验证纳秒换算、至少 50 毫秒及微秒窗口。对 30/1、30000/1001 帧率，验证 399 至 401 毫秒的任意整数纳秒及任意三个有序帧采样。JSON 字段和编码结果另验 |
| U60 叠化合成 | camera_join、camera_tiers | mixing::plan 组合实际切片、时间差、帧率与前序帧数。仅非连续视频可能叠化，每边补帧受前后片段各三分之一限制，前后补帧之和等于重叠帧数。20 帧每秒、两侧各 40 帧时，所有非零间隔按五档得到 4、6、8、10、12 帧。滤镜见 U78，实际解码另验 |
| U61 重点词定位和透明度 | split_mark、append_mark、visible、mark_timing | 合法追加维持有序和不重叠。二分查找对有序区间返回正确的字节范围和精确透明度，重叠切分处两行的字节数相加等于原标记长度。JSON 提取、真实换行、字形和像素另验 |
| U62 按日编号与筛选 | listing::options、select、presence | query::check_live、numbered、presence。命令令牌的值标记由入口提供，验证参数位置和重复项。按日期与时刻检查相邻顺序，筛选不能改变当日编号，未取得清单时保留未知状态 |
| U63 字幕与重音 | dialogue::beats、windows、clock::visible、any_visible | dynamics、render::parts_for。逐句检查是否有可见帧。重音按原声半开区间归属，保留区间内每句至多一次。连续剪点共享最大连续区间 |
| U64 上传分块 | chunks::advance、short_reads | VideoStream::read。任意次短读的有效长度等于已读总量。非空尾块在文件结束时仍须交付。文件读入、复制和实际发送另验 |
| U65 版本与许可 | [protocol](../scripts/domain/protocol.rs) 的 read、issue、spend、record、retire、handoff、history | [投稿](../templates/project/live/src/posting.rs)和[上传器](../scripts/uploader/upload.rs)通过 [ticket](../scripts/domain/ticket.rs)在同一写事务内读回结果。单次尝试内，拒绝和回滚不推进，发证与消费各至多一次，登记、撤回互斥。历史缺许可记录只能处理未决结果。同版后继尝试另见 U106 |
| U66 网页凭据 | [cookies](../scripts/domain/cookies.rs) 的 web、identity、web_pair | [账号](../scripts/login.rs)和[上传客户端](../scripts/uploader/biliup/uploader/credential.rs)共用字段验证。拒绝重名、非法键、控制字节及空的必需值。账号入口额外要求 1 至 20 位无前导零的文本 UID。JSON 投影、调试输出脱敏与客户端写入另验 |
| U67 数字和语音数组 | [json](../scripts/domain/json.rs) 的 range、onsets、anchors、tokens | [剪点](../templates/project/live/src/plan.rs)、[字幕](../scripts/render/progression.rs)和[关键词](../templates/project/live/src/keywords.rs)。按解码后数字逐项换算纳秒，拒绝漏项、错类型、乱序及越界。词元拼接与规范化全文逐字节相等时才返回相应区间。规范化空词保留时钟位置。分词及实际语音真值另验 |
| U68 别名与范围 | [names](../scripts/domain/names.rs) 的 contextual、included | 在 UTF-8 文本上，别名向左右各取至多 24 个字符作语境，按源时间半开区间检查选段。跨句拼接与字段映射见 U102、U103 |
| U69 颜色与文本入口 | [wire](../scripts/domain/wire.rs) 的 split、named、relative、story、trial 和 [codec](../scripts/domain/codec.rs) 的 ink | 只支持色卡的无引号六列格式。按允许的列和别名精确唯一匹配。验证合法色值保留或提亮、路径中父目录和绝对路径拒绝、替换与试排字段隔离。色卡文件、目录链接和模板登记另验 |
| U70 日期与错误 | [calendar](../scripts/domain/calendar.rs) 的 parse、epoch_day 和 listing::failure | 校验四位年份 0001 至 9999 的规范日期、闰年、UTC+8 日界和负时间戳。对错误类别给出退出码和下一步。时钟读取、日期对象和外层 JSON 另验 |
| U71 媒体核验 | [playlist](../scripts/domain/playlist.rs) 的 verify、missing_line、truncated | 从清单头、已分行字段和标签表验证到回执的字节数、分片数和两个毫秒数。任意位置的缺片事件均阻断成功。标签见 U81，实际字节数、媒体时长和传输另验 |
| U72 响度与音频 | [audio](../scripts/domain/audio.rs) 的 summary、field、meter、measure、Level::filter 和 pcm::encode、decode | 在原始诊断字节中选最后一个 Summary，取首个对应行的读数，转为十分之一分贝。验证增益、限峰、整条音量与限幅参数和任意有符号 16 位样本往返。真实音量测量、声道和编码另验 |
| U73 叠化与题图 | [mixing](../scripts/domain/mixing.rs) 的 plan、offset、panel、blend、reaction | 任意剪点列表的每个连接点、补帧、重叠长度及取整纳秒。按源时钟选择章节、分别过渡图与文字，表情取首个可见项，封面禁用。滤镜生成见 U78，预设图层和解码像素另验 |
| U74 固定模板 | [fields::portrait](../scripts/domain/fields.rs) | [场景](../scripts/render/scene.rs)用实际校准摘要、人物矩形及三组具名字段验证模板选择。不同指纹、错误矩形或临时选择均不能替代固定模板。摘要计算、字体、背景、校准内容及成员分支另验 |

### 从适配层到模块

| 编号 | 生产入口 | 已证性质和条件 |
| --- | --- | --- |
| U75 授权事务 | [transaction](../scripts/domain/transaction.rs)、[ticket](../scripts/domain/ticket.rs) | 读写语句文本、作用域及参数位置、准备行数、单行更新和重读状态。同一次尝试内任意长度的写者交错，若旧快照不能提交冲突写入，发放、消耗和终结各至多一次。实际绑定、事务提交、回滚和表约束另验 |
| U76 复核记录 | [raw](../scripts/domain/raw.rs) | 任意字节串数组的编码解码逐项往返、解码与文法状态机等价、恰好七项且对应内容相同才通过、上传摘要输入的嵌套字段及转义。生产输入来自 Rust UTF-8 字符串。只接收本工具生成的紧凑数组格式，手工改写空白或等价转义会要求重做复核。通用 JSON 文档解析仍由库完成 |
| U77 字段映射 | [cookies](../scripts/domain/cookies.rs)、[cast](../scripts/domain/cast.rs) | 从具名字段选择登录凭据和校验，从各行的嘉宾及说话人列独立判断片段。JSON 对象展开、文本分列和客户端接收另验 |
| U78 编码命令 | [graph](../scripts/domain/graph.rs) | 输入时间窗、画布适配、视频和声音分支、按剪点连接、叠加顺序、输出标签及参数数组按序列规格生成。帧长按有理时钟计算。外部进程启动、流的实际存在性、编码器和滤镜输出另验 |
| U79 校准与绘制 | [painting](../scripts/domain/painting.rs) | 校准注册及采样参数、逐短语绘制指令、键的所有字段相等才复用，重绘前撤销旧键，失败后下次必重绘。限于同一不可变画布配置，实际栅格和摘要另验 |
| U80 文件身份 | [files](../scripts/domain/files.rs) | 元数据合法性、稳定及完整身份编码、暂存恢复分支、原路径重现或重读不一致时禁止移除。文件系统观察、真实移动和最终操作之间的竞争仍需单独处理 |
| U81 参数与列表 | [listing](../scripts/domain/listing.rs)、[playlist](../scripts/domain/playlist.rs) | 查询参数位置和错误分类，列表标签的确切字节、缺段及主列表拒绝条件。实际日历、查询和流封装另验 |
| U82 响度测量链 | [graph::meter](../scripts/domain/graph.rs)、Meter::accept | 对剩余片段取从首段起连续相接的最长一组，验证帧数累加、测量时间窗和命令。只在进程成功、读数有效且容量足够时追加恰好整组的相同增益及限峰值。失败时保留已有结果，适配层中止。实际进程、管道和调用循环另验 |
| U83 会话与账号 | [session](../scripts/domain/session.rs) 的 verify、issue、claim、refresh、upload | 签发要求核验结果与事务内绑定及封存一致。上传器只接受许可内的账号。复查消耗原会话，成功仍持有原客户端及原 UID。返回不符、缺失、未登录、HTTP 或业务失败均不能得到下一阶段凭证 |
| U84 身份响应及凭据 | [nav](../scripts/domain/nav.rs)、[cookies](../scripts/domain/cookies.rs) 的 principal、duplicate_login、header、session::origin | 两个 Cargo 入口按对象读取响应，拒绝重复的关键字段及错型。证明覆盖投影后的 Cookie 行、重名拒绝、准确的请求头字节和 HTTPS 主机范围。字段反序列化和 HTTP 实现另验 |
| U85 事务参数 | [sql](../scripts/domain/sql.rs)、transaction::interleavings | 单次尝试内的任意有限次事务开始、结束交错。开始时取快照，提交受影响行数、回读及快照一致才推进。验证查询、授权、登记和撤回的语句与参数顺序。SQL 执行和连接绑定需要驱动契约 |
| U86 嵌套数组 | [tree](../scripts/domain/tree.rs)、[cues](../scripts/domain/cues.rs) | 保留位置及缺项、空值、类型差异。逐条映射对白、剪点、重音，按原数字串验证时间与强度，接入 dialogue::beats。对象遍历由 plan::node 提供 |
| U87 文件句柄 | files::opened、pinned、[file_io](../scripts/domain/handle.rs) | 读取登录文件时检查独立普通文件，打开末级不跟随链接，比对路径及句柄前后四次元数据与读取字节数。不能由此推断所有父目录或后续路径操作一直不变 |
| U88 波形像素 | painting::elapsed、wave_row | 时间比例交叉乘法不溢出。按 1920 × 1080 RGBA 画布检查位置，写入行内指定的 RGB 和不透明通道，保留区域外每字节，非法区间不改动缓冲区。布局、字形、编码与播放另验 |
| U89 精确时间 | [codec](../scripts/domain/codec.rs) 的 representation、lexical_edges 和 json::timestamp、numbers、range | 从投影树读取数值和数组，错型保留原下标。对支持的十进制词法用数学整数归纳证明 i64 上界，要求精确到纳秒、片段至少 50 毫秒且终点不越界。lexical_edges 单独验算最大值、越界一纳秒、尾零及指数 |
| U90 字符时钟 | json::token_chars、anchors 和 [checks](../scripts/domain/checks.rs) 的 two_words、transcript_row | 按字段读取 tokens、times、start、end。检查类型、等长、严格递增及半开区间。两非空词元与字幕逐字一致且对齐规模符合限制时，验证每个字符的起点与向下取整插值，包括重复字符。固定行另验两种空值。实际语音、分词、非基本字符分类另验 |
| U91 探测与布局 | [probe](../scripts/domain/probe.rs) 的 video、read、camera_after_cover 和 clock::layout | 读取 streams，跳过附图，选首个视频。校验旋转、宽高、主备帧率、矩形四个坐标及画布边界。电台固定为 20 帧每秒。附图后的横竖画面、备用帧率与任意矩形有额外组合命题。FFprobe 实际输出另验 |
| U92 换片请求 | [amend](../scripts/uploader/amend.rs) 的 checked、roots、header、prepare、payload、reachable 和 names::Screened | Clap 交付具名参数后，校验互斥与依赖。核对原稿资格、复核范围和两处标题，只有普通成对复核可以上传封面。仅换视频保留原标题与封面。逐字段验证正文、字幕来源、回复选项回退与原稿优先级。可达性命题覆盖任意分 P 数、权限和模式 |
| U93 公开版本 | [edition](../scripts/domain/edition.rs) 的 status、target、scan、search、reconcile、check 和 [fields](../scripts/domain/fields.rs) 的 tagged、published | 从投影树及具名观测核对 BV、AV、账号、标题、封面文件名、公开状态、版权和新旧 CID。用英文逗号分隔标签，允许首尾 Unicode 空白。公开页、唯一分 P、创作中心和目标单集必须同版。小节内单边匹配或重复匹配均拒绝 |
| U94 单集回执 | edition::membership_edges 和 [report](../scripts/domain/report.rs) 的 output | 旧回执无编号时可读出当前编号，但不能据此标记已核实。首次按授权补入可核实，空编号仍未绑定。已有计划要求正编号完全一致。对具体目录验证多种回执、错号和身份冲突均可到达相应分支。输出证明截至具名结构 |
| U95 日期与清单 | [calendar](../scripts/domain/calendar.rs) 的 previous、spelling、epoch_day，[listing](../scripts/domain/listing.rs) 的 resolve、select、numbered_rows 和 [availability](../scripts/domain/availability.rs) 的 project | 检查前一日、闰年、日期拼写和东八区跨日。投影同长清单的每个返回下标、原始记录和每日编号，过滤不重排编号。按直播和电台计数，区分未完成、空清单和有回放。主程序依赖 serde 及 serde_derive 1.0.230、serde_json 1.0.157 按具名字段保留值、空值及数组顺序，另核对原始时间和对应记录 |
| U96 章节与表情 | [story](../scripts/domain/story.rs) 的 read、timeline、frame、reaction 和 chapter | 从借用字段读取章节、可选底图、分层及各起止时间。首章对齐最早剪点，章节和图层起点必须保留，图层不得跨过下章。标签与画面独立切换，旧图停留在切换前一纳秒，封面不叠加表情和位移。对任意合规时刻另验提前一纳秒、半透明与切换结束 |
| U97 自包含矢量题图 | [vector](../scripts/domain/vector.rs) 的 allowed、attribute、bounds、visible、opacity、append、stage、translate、crop | 从解析器的标签、属性、二进制描边边界及 600 × 300 RGBA 字节判定合法性和非透明像素。构造裁切框、透明度十进制和完整图层顺序。角度和纵向位移作为外部给定文本 |
| U98 候选签名 | [signature](../scripts/domain/signature.rs) 的 fields、sign、changed、edited_drawing | 输入为原对象依次借出的键值对。只跳过顶层 clip_id，保留 art 及其内部数组和字符串。任意章节的 svg 不同会改变保留的键值序列。原样传播编码错误，成功后把同一字节切片交给摘要函数。编码和摘要各自的外部语义另列 |
| U99 章节标题 | [names](../scripts/domain/names.rs) 的 ascii_word、Screened::forbidden 和 story::permitted、latin_label | 对 1 至 12 个字节的 ASCII 单词验证折叠大小写、词边界与已加载别名命中时拒绝。章节名必须等于被筛查的文本。其他字符的 ICU 规范化与当前别名表仍有独立实测 |
| U100 重点词时间窗 | [emphasis](../scripts/domain/emphasis.rs) 的 parse、read、checked、group | 从原字幕、剪段及重点词投影到有序分行结果。去 LF 后按 UTF-8 字节定位，重复词必须声明合法次序。默认结束取句尾和连续剪段结束的较早值。显式终点不得越界，禁止倒序和重叠。无标记时保留各句空行 |
| U101 重点词修订 | [emphasis](../scripts/domain/emphasis.rs) 的 revision、edges、apply、paired | 只处理被改句的半开时间窗，删除不能定位、出现次数改变或重复且正文改变的重点词。长度不符时拒绝且不修改数组。对任意值类型验证保留对象与顺序，含未知字段 |
| U102 转录拼接 | [signals](../scripts/domain/signals.rs) 的 strip、aligned、accept、append、complete | 删除指定标点和空白。从投影字段验证原声时间、顺序和行数，词元与正文完全匹配且时间严格递增时沿用词元时钟，其他情况以非空整句为单位保留。追加时逐项加前文的字节长度，错误不改变原状态 |
| U103 命中记录 | [signals](../scripts/domain/signals.rs) 的 index_at、find、locate、emit、collect | 每条规则先取主词，再按顺序取别名。借助 U68 核对语境、首尾字节所在原句及选段交集。逐次产生具名信号，保留原词、实际匹配词、作用范围、来源、主题和可选人员编号，非时间字段不附起止时间 |
| U104 关键词输出 | [signals](../scripts/domain/signals.rs) 的 record、write、append_distinct、refinement、clock_projection | 把一条规则产生的信号按顺序逐项交给编码函数，和已有输出的最后一项逐次比较。只去掉相邻相等项，首次失败时返回原错误并保留已成功的前缀。证明对任意满足回调契约的值映射成立，并用可失败的时间投影验证契约可达 |
| U105 主题和别名 | [topics](../scripts/domain/topics.rs) 的 same_person、merge_alias、key、scoped、selector、removal、validate、mutation | 人员按范围和正整数 ID 匹配。已有别名保持原序，新别名与主词及已有规范名都不同才追加原文。删除只在指定范围唯一命中时生成键。person: 要求完整人员键，term: 只选文字主题。复核须唯一解析且不得重复。查询、写入和删除分别固定列名、语句、参数顺序和受影响行数判定 |
| U106 提交与恢复 | [delivery](../scripts/domain/delivery.rs) 的 read、checkpoint、write、readback、confirmed、recovery、restorable、restore、reopen、receipt、automatic_history | 绑定原尝试、封存和当前进度，每次只走一步。进入提交阶段前须处于媒体上传完成状态且许可已用、绑定仍有效。无人工撤销的任意长度自动路径中，旧尝试迟到或提交失败不增加有效提交次数，进入可能提交阶段至多一次。已存稿号不能用不同回执覆盖 |
| U107 合集与副本 | [season](../scripts/domain/season.rs) 的 isolate、filename、separate、reuse、payload、verified、membership、add、resolve、retries | 三个角色的文件名互异，副本任意改写不改变原字节。缓存限定成员、账号、代次和两级编号。核实唯一小节及单集稿号，拒绝重复或冲突。已发出或结果不明的添加只能回读，任意长度重查不会再次发起添加 |
| U108 输出和推进 | [delivery](../scripts/domain/delivery.rs) 的 reason、advice、progress、outcome、resume_direct、migrate | 子进程错误白名单、恢复分流、直发原版本与原范围、升级前列数和记录一致性判定。稿件核验通过且有独立合集任务时才允许缺合集继续制作。清理仍用包含合集的核验条件 |
| U109 原版重试 | [delivery](../scripts/domain/delivery.rs) 的 inspection、command、next、prior_owner、retryable、reissue、renewed、handoff、resumable | 分开只读检查、普通投稿和同版重试。旧尝试、阶段和许可使用情况必须匹配。已存回执、未知阶段或旧许可未终结均不得重签。核对当前账号、成员、场次、封存、直发范围与全新尝试的写入计数和回读结果 |
| U110 审核与构建 | [delivery](../scripts/domain/delivery.rs) 的 renderer、scope_renderer、witness、unchanged | 新审核不采用运行程序的构建标识，本地缓存保留构建标识。旧格式要求重算签名、制作凭据与原审核签名相等。已封存的格式不可被后续直发覆盖。完整快照的值判等和非空编码逐字节相同须同时成立 |
| U111 观看边界 | [viewing](../scripts/domain/viewing.rs) 的 original、window、smaller、track、measured、project、advances、frontier | [切分](../templates/project/live/src/watchmedia.rs)使用原片相对纳秒、实际字节与片长。正上限下窗口越过缺口起点，失败时细分上限严格下降或停止。对任意连续推进序列归纳证明前缀覆盖，不能从命令参数推出真实解码时间 |
| U112 逐页证据 | 同模块的 page、close、projection、sampled、gaps、covered、reusable、invalidate、short_audio_end、close_short_audio | [观看](../templates/project/live/src/watch.rs)逐页校验引用、参数、游标和范围。混合概览只计画面，候选精看、旧联合窗和电台依原声覆盖检查。仅视频可按探测到的短音轨终点核实音频，尾差同时受绝对和相对上限约束。只将无音轨尾部计入画面，严禁越过终点申报原声。已排序区间的补集逐点等价于未覆盖部分。标准对应的覆盖未完成或有阻塞不能建库。来源变化禁止旧引用。轨道探测、实际传输、解码与观察属于外部条件 |
| U113 候选与恢复 | 同模块的 catalog、independence、merge、estimate、selected、stable、advance、checkpoint、persisted、retry_once | 对同一来源、时长和有序判断，两个任意发布环境产生逐项相等的编号、内容、顺序及预计时长。允许空库。候选的分段只在同一判断内合并。制作比对来源、证据、版本、事件和区间。断点核对 SQL 形状和代次，重复上一次输入不再推进 |
| U114 标题 | [headline](../scripts/domain/headline.rs) 的 prefix、plain、compose、published、different_copy、metadata、argument、claim、request、format_allowed | 完整标题含合法日期、空格、成员名、全角冒号及仅去 LF 的正文。同一前缀下正文不同不能得出相同标题。核对 [封存](../templates/project/live/src/posting.rs)、[许可](../scripts/uploader/upload.rs) 和[网页请求](../scripts/uploader/biliup/uploader/bilibili.rs) 所用值。请求只允许一条分 P，稿件与分 P 的标题字节均须匹配 |
| U115 未来入集 | [season](../scripts/domain/season.rs) 的 default_route、deadline、schedule、timed、current、wake_allowed、permit、ready、timer_safety、waiver_atomic | [回查](../templates/project/live/src/audit.rs)用原回执时刻加 600 秒，检查待办、原绑定、标题与目标。定时分支须已公开、无放弃或换稿、无未决添加。写意图事务内再次核对新观测。对任意放弃序列检查每步写入数与回读条件 |
| U116 规则与键 | [rulebook](../scripts/domain/rulebook.rs) 的 plain、normalized、key、keys、inspect、checked、identities | 校验单行原词、限定词与别名、正人员编号和存储键。普通词键排除冒号与空字符。对已验证的行，范围和人员编号的十进制表示可区分，普通词键不会等于人员键 |
| U117 同名引用 | 同模块的 previous、person、merge、destination、groups、rules、identifiers、review、ambiguous、single_reference | 按范围与人员编号取旧规则。保留旧别名顺序，按输入顺序追加符合条件的新原文。删除须命中唯一索引并核对存储键。复核按原词或范围键解析，两行命中或重复引用即拒绝 |
| U118 逐行回读 | 同模块的 read、statement、write、same、readback、survivor、alias_mismatch | 同一行按列名取范围、键和正文。编码、写入、计数和回读出现错误时无法返回成功快照。写入与回读传同一借用对象。按范围与键分出目标，校验其变更及计数，其他可见行的完整字段、顺序与基数均须保持 |
| U119 单字符展开 | [rulebook](../scripts/domain/rulebook.rs) 的 maps、spelling、expanded_spelling、key、keys、inspect、read、destination、alias_next、merge、identifiers | 对遵循同一映射的逐字符观测，证明非直接字符按原文位置完整拼接。普通词、别名、语境、删除的词键及读回引用使用同一映射。人员选择器仍匹配完整原文 |
| U120 命令与复核 | [ruleflow](../scripts/domain/ruleflow.rs) 的 command、identify、prepare、validate、review_projection、row_reference、row_collision | 命令类型、逐词的默认字段、人员原名和旧别名传递至领域判断。已校验行的引用对应实际的范围与存储键。理由有效且限定引用唯一时可通过，两个不同位置命中同一引用时拒绝 |
| U121 变更和提交 | 同模块的 batch、save、progress、length_change、other_rows、written_identity | 从输入快照开始按序核对每次选键、去重、写入和回读。成功删除的条数与减少的行数相等。非目标行保留原字段及数组。只有最后快照可构造输出，提交成功后才向调用者交付 |
| U122 账本建表 | [schema](../scripts/domain/schema.rs) 的 plan、batches、install、owned、current、first_migration、before_commit | 固定查询和取列位置。非旧库按账本、观看、进度顺序使用同一连接。对每一步给出的结果，证明首错传播，未到达的步骤无须提供结果。自行开启事务时，由开启成功、非旧库查询和三批建表的返回条件推出各次调用及事务对应关系。最终返回该事务的实际提交结果 |
| U123 规则表主键 | [rulebook](../scripts/domain/rulebook.rs) 的 insert_key、write、conflict_target | 对已选定的新增和更新，绑定的范围非负，存储键非空且首字符不是空字符。比较两次写入的联合主键，范围相同且同一人员编号，或范围相同且均为同一规范普通词时冲突。序列化正文不参与主键比较 |
| U124 查询游标 | [rulequery](../scripts/domain/rulequery.rs) 的 select、scan、consumed、complete | 固定列、范围参数及排序。按驱动给出的任意有限行序列逐步传递游标。正常结束才交付完整有序结果，中途出错则只返回该错误。驱动能否按查询交付全部行需另核 |
| U125 可见行 | 同模块的 view、position、inserted | 对按查询顺序排列的行，只有全局和当前范围可见，查询全局不会重复选中同一行。无冲突写入时，若插入行的范围和键取自实参且正文完整往返，则无论它排在何处，回读校验均通过，可见行数增一 |
| U126 首次关联人员 | [ruleflow](../scripts/domain/ruleflow.rs) 的 associate、new_person、first_readback、initial_snapshot、first_commit | 使用同一事务读取旧行并交付一条人员修改。对合法输入和空的初始快照，回读通过当且仅当影响一行且唯一回读行的范围、键、姓名、编号、含义、别名和语境均符合输入。保存成功要求该快照传给输出回调且同一事务提交成功 |
| U127 基本汉字输入 | [rulebook](../scripts/domain/rulebook.rs) 的 han_prefix、han_label 与 [ruleflow](../scripts/domain/ruleflow.rs) 的 all_aliases、han_input | 非空、全部位于 U+4E00 至 U+9FFF 的名字和别名满足文字条件。范围非负、编号为正、别名两两不同且均与原名不同时，首次关联保留全部别名原文、次序和数量。其他输入沿用 U119 和 U120 |
| U128 写入与取列 | [rulebook](../scripts/domain/rulebook.rs) 的 read、fetched 和 [ruleflow](../scripts/domain/ruleflow.rs) 的 from_insert、inserted_view | 先取 owner，再取 term 和 rule，解码后重新检查业务键。按写入参数和序列化正文逐列对应，结合规则编解码条件，推出合法新增行读回后的完整字段及其在可见结果中的位置。取列或解码失败保留最先返回的错误 |
| U129 单条修改 | [rulequery](../scripts/domain/rulequery.rs) 的 on_cursor、empty 与 [ruleflow](../scripts/domain/ruleflow.rs) 的 single、first_association、initial_write、first_result | 从准备成功的查询和游标正常结束推出空快照。批处理与保存保留单条可解析修改的实参和返回结果。首次写入在影响一行、按实参取列、正文往返、该行后正常结束时，交付原事务的单行快照。此处仍需实际驱动和编解码条件 |
| U130 关键词回显 | [ruleoutput](../scripts/domain/ruleoutput.rs) 的 lists、render、projection、first_lists 和 [topics](../scripts/domain/topics.rs) 的 member_id | 从已校验快照依序构造全局与成员规则列表，保留各组顺序。全局编号为 None，正编号使用十进制字符串。分开处理列表编码、具名对象编码与同一对象的缩进文本生成。任一步返回错误均无法交付成功回显。外部库的成功、文本内容和标准输出另核 |
| U131 回显与提交 | [ruleoutput](../scripts/domain/ruleoutput.rs) 的 required、prepare、encoded、committed | 保存只使用同一范围的回读快照。无效范围和编码失败分别返回错误。对该快照观察到两组列表与具名对象编码、缩进文本生成和同一事务提交成功时，推出返回对象与文本的对应关系 |
| U132 提交后输出 | 同模块的 deliver、delivered、committed_text | 保存失败先返回错误。成功时先读取回复状态，普通文本路径向打印函数传入保存返回的文本，再交给回复函数同一对象。结论限正常返回的回调，未证明标准库状态、打印必然返回或接收方收到内容 |
| U133 跨事务回读 | [ruleflow](../scripts/domain/ruleflow.rs) 的 reread、saved_source、decoded、ordered_read 和 [rulequery](../scripts/domain/rulequery.rs) 的 same_rows、same_partition | 每个位置分别核对原写入参数、三列来源及该正文的编解码。驱动按查询顺序交付这些列并正常结束时，重建的所有行逐字段一致。全局行可在成员查询中出现 |
| U134 人员和普通词入口 | [ruleflow](../scripts/domain/ruleflow.rs) 的 following_person、another_association、configure、term_command、term_rule、settings_snapshot、one_statement | 新编号只合并自己的别名。单词编辑使用参数原文和默认字段。先借用同一事务和范围读取，再将该事务、快照和修改交给保存。单条可解析修改在所需编码成功时到达实际写入调用 |
| U135 顺序和基数 | [rulequery](../scripts/domain/rulequery.rs) 的 tracks、at_key、track_read、track_insert、insert_record、member_read、hidden | 每个联合键在整个有序表中只有一个位置。无冲突插入使全表及写入者可见行数各加一，原有记录保持相对顺序和完整字段。额外的键索引不能取代逐项回读 |
| U136 连续提交 | [ruleflow](../scripts/domain/ruleflow.rs) 的 separate_keys、inserted_result、confirmed_change、successive_inserts | 从合法输入计算各次主键。对两个不同人员、全局词和成员词的顺次插入，推出全局编辑看不到先前两条成员记录，成员再查仍获得四条完整规则。每步的 SQL 执行、提交和查询可见性须满足对应驱动条件 |
| U137 复核与裸词删除 | 同模块的 qualified_review、homonym_review、bare_collision、rejected_target、rejected_homonym | 在同名的基本汉字输入上，裸姓名复核失败，逐条限定引用可分别通过。相同范围中两个规范名命中时，裸词删除在选键处失败，保存返回目标错误。任意原文与限定编号碰撞仍用 U120 分析 |
| U138 按键删除 | [rulebook](../scripts/domain/rulebook.rs) 的 person_selector、term_selector、[ruleflow](../scripts/domain/ruleflow.rs) 的 qualified_removal、deleted_result 和 [rulequery](../scripts/domain/rulequery.rs) 的 track_delete、delete_record | 正人员编号按完整选择器匹配，基本汉字普通词按前缀后的规范键匹配。通过已校验快照与唯一主键核对两个删除实参。一行删除后其他记录依序保留。通用选择器行为见 U119 |
| U139 删除后再查 | [ruleflow](../scripts/domain/ruleflow.rs) 的 retained_person、complete_aliases、remaining_keys、successive_deletes | 分别删除指定人员与成员普通词后，独立成员查询依次得到三条、两条，另一人员与全局词均保留。对 U127 输入域，第二人的别名长度和每一项均与该人的原始输入相同。一般合并规则见 U117 |
| U140 批量编辑的执行顺序 | [ruleflow](../scripts/domain/ruleflow.rs) 的 batch、history、extend_history、attempted、traced | 任意长度的成功前缀都使用同一事务。逐步记录实际规则、选键、写入及回读，下一步使用上一步通过比对的快照。区分选键失败、重复、驱动错误和回读不符 |
| U141 范围和冲突 | 同模块的 scope_inserts、scoped_removal、last_local、no_local_after、case_pair、colliding_terms | 全局和成员在相同键下也可各存一条。删除最后一条成员规则后，另一条全局规则不能作为成员删除目标。任意两条合法普通词映射到同一规范键时发生重复，涵盖全部 ASCII 大小写字母对 |
| U142 拒绝整批 | 同模块的 short_prefix、rejected_batch、prepare_commit、save | 上述冲突发生在第二步，任意后缀均不能继续。若第一步已报错，保留该错误。批量或回显失败时不交出事务，成功才将原事务交给提交回调。未提交事务的析构及实际回滚依赖驱动 |
| U143 规则分组与独立读取 | [ruleoutput](../scripts/domain/ruleoutput.rs) 的 listing、independent_list、ordered_lists、list_arguments、scope_columns | 按实际查询和完整规则内容归纳两组的顺序。全局组与请求者无关，成员组只含该成员。直接编码具名列表时，保留两组实际实参及返回值，按声明投影数组和范围内的原词。独立读取不生成编辑回显。编解码与外部值操作另核 |
| U144 场次库的打开顺序 | [boundary](../scripts/domain/boundary.rs) 的 connect_recordings、initialize_recordings、open_recordings，由 [recordings::open](../templates/project/live/src/recordings.rs) 调用 | 同一根路径先建 data 再打开 data/recordings.sqlite3。读取 user_version 第 0 列，版本仅允许 0 至 2，建表成功才迁移。成功交回同一连接，首个错误返回。文件系统、SQLite 执行结果和迁移内部另核 |
| U145 制作迁移的事务 | [migration](../scripts/domain/migration.rs) 的 migrate、update、column、install 与 [schema](../scripts/domain/schema.rs) 的 route | [work::migrate](../templates/project/live/src/work.rs) 取得事务后复查版本。仅在缺少状态列时补列，仅在存在旧哈希列时迁移旧身份。建立手工来源表后调用账本安装。在已有事务时直接安装，版本不同才写入版本 2。所有步骤成功才将原事务交给提交，提交结果原样返回 |
| U146 新场次库 | [boundary](../scripts/domain/boundary.rs) 的 fresh_file、[migration](../scripts/domain/migration.rs) 的 first_update、first_finish、first_transaction 和 [schema](../scripts/domain/schema.rs) 的 borrowed_first | 对初始版本 0、两列均不存在、无旧索引的观测，连接、建表、补列和手工来源表成功才进入账本安装。核对三批脚本、写版本和外层提交。基础场次表在事务之前创建，不能把外层回滚结论扩到这一步。数据库执行与回滚行为另核 |
| U147 首次成员普通词 | [ruleflow](../scripts/domain/ruleflow.rs) 的 first_word、empty_result 与 [ruleoutput](../scripts/domain/ruleoutput.rs) 的 first_word_columns | 任意正成员及一个合法普通词从空表新增。三项实参对应成员、规范键和完整规则正文。由取列、解码、单行及正常结束的观测推出原词和全部字段，成员组唯一、全局组为空。回显和提交使用 U130 至 U132 |
| U148 首次登记来源 | [graph](../scripts/domain/graph.rs) 的 integer、[source](../scripts/domain/source.rs) 的 register、first_columns 和 first_result，接入 [register_source](../templates/project/live/src/recordings.rs) | 任意成员和场次按同一键查询和写入。首次登记的五个参数按列保留，版本为 1，其他键保持原值。读到不同摘要时先经替换检查。任一步错误沿原连接返回。实际驱动、文件观测、事务提交及已有键的更新结果另核 |
| U149 摘要文本 | [codec](../scripts/domain/codec.rs) 的 hex32，接入 [finish](../scripts/integrity.rs) | 任意 32 字节均编码为 64 个小写十六进制字符。每一对可按原序解回对应字节，保留前导零。提供方是否返回、计算结果是否正确和不同输入能否区分另核 |
| U150 转录登记 | [source](../scripts/domain/source.rs) 的 prior、store、binding 和 outcome，接入 [analyze](../templates/project/live/src/pipeline.rs) | 按成员、场次、缓存键选行。首次写入的路径、摘要、段数、完成位和缓存键与查询列相符，其他键不变。写入、辅助分析和提交使用同一事务，任一步错误返回。保留单独制作激活。核对真实读写、编解码、外部观测和回滚时不得把语音识别当作观看 |
| U151 整句定位 | [signals](../scripts/domain/signals.rs) 的 no_times、fallback、sentence、first_encoded 和 member_line | 词级时间缺失、为空或无法精确还原时，合法非空行按原句边界追加。初始空轨上一行内成员主词出现在任意位置时，首个匹配保留完整起止时间和成员范围。该次信号都编码成功时，从空输出相邻去重不会删除第一条。未引入旧格式要求 |
| U152 辅助回显 | [source](../scripts/domain/source.rs) 的 report、report_result 和 preserved，接入 [analyzed](../templates/project/live/src/keywords.rs) | 有规则时按原文本、段数和转录标签收集信号，写数组和布尔复核标记，再查同成员列表。有无命中只控制提示。其余输出键不改这两项。采集或查表失败向上传播。核对编解码、对象写入和实际调用 |
| U153 辅助转录选择 | [source](../scripts/domain/source.rs) 的 watch、observe 和 repeated，对应 [watch_transcripts](../templates/project/live/src/watch.sql) | 依次绑定成员、场次、来源摘要、缓存键。前三列定位，冲突仅更新缓存键。相同写入重复执行后映射不变，其他来源、制作选择和转录表不变。依赖声明的表结构、驱动和 SQL 语义。单独的制作激活另核 |
| U154 名册行与成员 | [boundary](../scripts/domain/boundary.rs) 的 profile_row、member_query、initial_profile，接入[名册写入](../templates/roster/src/snapshot.rs)和[成员读取](../templates/project/live/src/profile.rs) | 行号从一开始，成员编号来自文档。对正编号和满足列约束的姓名、团体、可选队伍及在团布尔值，按编号只匹配同一编号。文件名独立于场次库。核对声明、实参、真实生成列和取列。姓名查重与快照刷新另核 |
| U155 场次与来源 | [source](../scripts/domain/source.rs) 的 recording、visual 和 new_show，接入[场次登记](../templates/project/live/src/recordings.rs)和[画面依据](../templates/project/live/src/pipeline.rs) | 新场次保留八列对应关系。来源通过成员和场次连接，读取姓名、登记时间、类型和来源摘要。其他成员不能借用同场次。日期转换、旧场次和实际媒体另核 |
| U156 制作转录的选择 | [source](../scripts/domain/source.rs) 的 timing、speech、same_selection 和 load_selected，接入[关键词扫描](../templates/project/live/src/keywords.rs) | 同一来源下两个查询按制作选择和缓存键取得同一完成记录，时间查询只取前两列。没有制作选择就没有匹配，不能借用观看记录。查询失败与无匹配分开，实际读文件仅在有行时发生 |
| U157 尚未激活的直发判断 | [source](../scripts/domain/source.rs) 的 before_activation 联合 [action](../scripts/domain/topics.rs) 和 U153、U156 | 同一来源重复辅助写入不会填充缺失的制作选择。已启用关键词的直发检查在查询正确返回无行且其余步骤成功时要求先分析，任意复核意见均不能改成待复核。正式 plan_review 先在同一事务申请激活，申请是否实际选中转录另核 |
| U158 正式激活 | [source](../scripts/domain/source.rs) 的 start_review、activation、one_selection 和 after_activation 接入 [plan_review](../templates/project/live/src/keywords.rs) | 观看和制作范围核验通过后，借用同一事务依次申请激活、加载和读模式，失败即返回。成员、场次、当前来源和已完成的缓存均须匹配。同一任务处于非 ready 阶段时保留原选择。无候选或重复申请不写，其他行不变。执行成功不等于新增一行 |
| U159 转录读回和动作 | [source](../scripts/domain/source.rs) 的 checked_text、load_selected 和 decision 联合 [action](../scripts/domain/topics.rs) | 传入原文和登记段数，摘要不等时拒绝。读错返回错误，缺轨和成功解析分别判断。已启用关键词且直发时，有完整转录但没有有效意见才要求复核。串行、直发及不同意见分别判断。动作结论以实际可见观测为限 |
| U160 扫描设置 | [source](../scripts/domain/source.rs) 的 setting、member_mode、preferences 和 designs 接入 [profile](../templates/project/live/src/profile.rs) 和 [designs](../templates/project/live/src/designs.rs) | 按指定成员读偏好和模式，缺行默认空对象和串行。默认创意同时限定成员和节目类型，仅直播查竖屏模板。无效模式拒绝。文件打开、驱动、对象投影和实际取列分开核对 |
| U161 转录字节和段数 | [source](../scripts/domain/source.rs) 的 recorded_bytes、fetch 和 compared 联合 [hex32](../scripts/domain/codec.rs) | 对同根稳定文件映射，从写入列、辅助选择和允许激活的来源推到选中路径、读回字节、登记摘要和段数。任意两个 32 字节结果编码后相等当且仅当这两个结果相等。相等交给原解析器，不等返回错误。文件观测和同输入重复性另核，未从输入不同推出摘要不同 |
| U162 配色与复核证据 | [cast](../scripts/domain/cast.rs) 的 needs_migration、palette、solo、missing、evidence 接入 [profile](../templates/project/live/src/profile.rs)、[guests](../templates/project/live/src/guests.rs) 和 [keywords](../templates/project/live/src/keywords.rs) | 明确声明单人、没有发言人且缺主播颜色时，不能从其他成员借色。复核记录已报告的缺口，无报告的错误原样返回。制作仍要求参与者核验成功 |
| U163 复核依据 | [topics](../scripts/domain/topics.rs) 的 collect 和 ordered 联合 [raw](../scripts/domain/raw.rs) 的 stamp、same_encoding 和 evidence_pair | 按转录、来源、规则输入、候选、画面、完整标题、参与者的顺序交付。依次求候选、画面、标题和参与者字段，遇错退出。编码的完整字节传给摘要函数。任意七项有一项字节改变，原始证据比对即失败 |
| U164 复核写入与读回 | [topics](../scripts/domain/topics.rs) 的 persist、recover、paired_columns、written_pair 接入 [plan_review 和 Scan::review](../templates/project/live/src/keywords.rs) | 成员、场次和依据三列联合定位。先写证据，再编码主题并写意见。同键重复写保持内容，其他键不变。只有证据不能生成意见。读取遇错返回，缺行或内容不同无可复用意见，格式损坏拒绝，匹配才解码并校验。依赖驱动、事务和声明式编解码 |
| U165 候选身份与完整标题 | [signature](../scripts/domain/signature.rs) 的 inserted_id 和 [headline](../scripts/domain/headline.rs) 的 paired_titles | 任意位置加入顶层 clip_id 且其他项顺序和值未变，签名选取的序列逐项相同。前缀相同、两次标题构造成功时，完整标题相等当且仅当去视觉换行后的正文相等。新格式仍使用封面主标题 |
| U166 旧意见复用 | [ruleflow](../scripts/domain/ruleflow.rs) 的 unrelated 和 [topics](../scripts/domain/topics.rs) 的 previous 结合 U10、U163、U164 | 合法规则下，无关意见要求空主题和非空白理由。即使查到同一键也要逐项匹配七项原文。直发缺轨始终先分析，完整转录且无有效意见要求复核，串行缺证据提醒。单条旧意见失效不排除另有有效新意见，输入变化到摘要变化需另证 |
| U167 节目偏好与读回 | [source](../scripts/domain/source.rs) 的 merge_preferences、save_preferences、style_readback、style 接入 [profile](../templates/project/live/src/profile.rs) | 补丁绑定指定成员。写入经校验的合并文本，同一成员回读全文，原模式保持，缺行默认串行，其他成员不变。电台和直播分别选用各自偏好。合并函数、声明编解码及驱动行为另核 |
| U168 画面资源的文件输入 | [files](../scripts/domain/files.rs) 的 asset、piece、advance 接入 [assets](../templates/project/live/src/pipeline.rs) 和 [digest](../scripts/integrity.rs) | 先检查相对路径，再检查同一文件并读取，保留原键。按实际长度交付有效前缀，读中断重试，其他错误返回。每步保持已交付字节是文件前缀，在稳定文件按约读到末尾时交付全文。未证明任意读操作最终成功 |
| U169 资源变化与复核依据 | [source](../scripts/domain/source.rs) 的 rendered_pair、asset_entry、visual_hex、visual_bytes 联合 U161、U163 | 同键更新保留其他条目。文件摘要结果变化时，对应的十六进制串和资源表变化。画面摘要结果变化时，证据第五项和完整编码变化。最终依据字符串是否不同取决于最后一次摘要比较。不同输入的结果能否区分须另核 |
| U170 资源变更的三次比较 | [source](../scripts/domain/source.rs) 的 cover_change、distinct_prints 联合 U168、U169 | 仅对本次观测的文件字节、画面编码和证据编码分别给出输入不同时结果可区分的条件。按同一资源键读回画面字段，推导同名文件字节变化传到画面、第五项和最终依据。未证明摘要算法或任意输入无碰撞 |
| U171 制作转录读回 | [source](../scripts/domain/source.rs) 的 read_track、rejected_text、rejected_read 接入 [Scan::load](../templates/project/live/src/keywords.rs) | 选中行提供路径、登记摘要和段数。读错返回原错，文件缺失返回无轨。摘要不等不解析，相等才按登记段数解析，拒绝的文本始终不能作为有效轨。未选中时不读取文件 |
| U172 来源替换 | [source](../scripts/domain/source.rs) 的 replacement、guarded、update_columns 联合 U148，接入 [register_source](../templates/project/live/src/recordings.rs) | 来源摘要变化须允许替换且该成员该场次无未结任务，才在原连接删除按场次定位的媒体核验记录。操作失败不继续写来源。既有行成功更新时按原摘要决定是否递增版本，保留其他键。限整数版本可表示，外层负责所有者和事务 |
| U173 旧转录失效 | [source](../scripts/domain/source.rs) 的 revised 联合 U156、U158、U159 | 没有制作选择或选择仍指向另一摘要时，新来源的时间和正文查询都不命中。没有新来源的辅助记录就不能借原记录激活。查询报错返回原错。成功且关键词仍启用时直发先分析，串行提醒，不受旧意见影响 |
| U174 规则和转录变更 | [ruleflow](../scripts/domain/ruleflow.rs) 的 scan_input、changed_rules 和 [source](../scripts/domain/source.rs) 的 fresh_opinion，联合 U163、U166 | 将成员、场次、当前来源和有序规则列表一并编码，失败即返回。按声明可回读时，范围、正文、顺序或基数的可见变化会改变输入。重新加载后，第一或第三项摘要结果变化即拒绝复用旧意见，即使依据键相同。限规则启用且转录完整。摘要比较条件独立列出 |
| U175 补剪资格与逐条检查 | [signature](../scripts/domain/signature.rs) 的 available、posted、duplicate、supplement 接入 [check_supplement](../templates/project/live/src/local.rs) | 先以成员和场次查已完成，排除同成员的任何进度、同成员同场次的等待候选。资格通过才逐条签名，按成员、场次和原签名查已投稿。两条 SQL 都读第零列。任意长度列表遇签名或查询错误即返回，命中即拒绝，全部通过才放行 |
| U176 补剪的行范围 | 同模块的 bound、in_view、isolation、columns、single_outcome、posted_outcome、from_columns | 在同一视图中，任意一条相同签名的同场已投稿候选都阻止通过。计算成员进度不限制场次。对单行投影，分别证明状态更新、进度增删和签名更新后保留的列。用任意状态、签名和进度构造读数交给生产函数。完成、空闲但仍有等待候选只作防御性输入 |
| U177 补剪的签名复用 | 同模块的 repeated 联合 U98 和 [hex32](../scripts/domain/codec.rs) | 从同一有序字段流出发，在同一格式重复编码成功且字节一致时，传给摘要函数的字节相同。同一构建对相同输入返回相同的 32 字节时，签名重复且长度为 64。对其他输入仅按实际签名是否相等判断 |
| U178 名册解析 | [directory](../scripts/domain/directory.rs) 的 timestamp、groups、project、membership、profile、profiles、one_identifier 接入 [snapshot::parse](../templates/roster/src/snapshot.rs) | 项目快照时间必须为正。逐条保留来源顺序，姓名和团体只去首尾空白。编号可以为空，非空时必须为正且唯一。拒绝错误的在团状态、队伍或期数类型、空姓名、空团体和无有效编号的整份输入。正常行保留可选队伍、可选期数、在团布尔值和同名的每一行 |
| U179 刷新授权 | 同模块的 action、empty_setup、missing、approved、refresh、retained，联合 roster_action、roster_update | 空库显式刷新仍由外层拒绝。存储层空表无移除请求时，初装和空表准备得到同一决定。既有名册要求旧时间为正、版本不回退、记录数与实际相等且非空。缺失编号与授权列表的每个编号及重复次数须一致。无授权时旧编号必须全部保留 |
| U180 名册写入 | 同模块的 statements、insert、publish、complete、finish 接入 [snapshot::store](../templates/roster/src/snapshot.rs) | 取得立即事务后核对版本、条数及编号。仅在刷新时先清表，再按从一开始的来源行号写入完整文档，随后以同一版本和总行数写快照头，最后提交。任一写入失败只允许此前的完整前缀。库响应、读列和事务行为另核 |
| U181 名册回读 | 同模块的 projection、observed、positions、replace、namesakes、by_id、revised_team 联合 U154 | 在合法字段和已核对的 SQL 效果下，重复导入同一快照不累加行。总行数、非空编号数、非空队伍数分别计算。更新唯一编号所在行的队伍，按该编号可读回新值，其余行不变。事务失败时保留旧视图的结论依赖同库回滚 |
| U182 拒绝名册快照 | [directory](../scripts/domain/directory.rs) 的 profiles、empty_input、missing_owner、version、refresh_path 接入 [snapshot](../templates/roster/src/snapshot.rs) | 空列表没有有效编号。对原来可用的列表，只删除一行姓名会在该行报错，即使那一行没有编号。解析错误在存储前返回。已有成员的刷新先在同一立即事务读取快照头，读取错误和时间较早分别返回，均未开始查总数。相同时间仍要核对总数与编号 |
| U183 连续拒绝后的名册 | 同模块的 progress、refused、previous_rows 联合 U180 至 U182 | 从已提交的非空快照开始，任意次解析无效或时间更早的刷新，在没有其他写入时，都不会到达计数之后的逻辑。归纳保留每一行的顺序和字段、总数及原快照时间。锁内读数、重复建表、回滚和最后的两次查询依赖已核对的同库条件 |
| U184 离线初装 | [directory](../scripts/domain/directory.rs) 的 offline、within_limit 接入 [成员入口](../templates/project/live/src/members.rs) 和 [名册导入](../templates/roster/src/lib.rs) | 初装未指定来源时，内置字节优先，否则取项目名册路径。两个入口共用选择规则。解码前要求非空且不超过 16 MiB。未指定网络或外部应用时，离线入口不会调用这两个来源 |
| U185 初装名册的行 | 同模块的 only_profile、snapshot、installed_row、initial_rows、counts 联合 U178 至 U181 | 对名称和团体已规范、非空、无 NUL、编号合法且非空编号互异、至少有一条编号的完整合法输入，保留原始行序和全部五个基础字段，非空编号数在一至总行数之间。仅当来源给出文本期数时再保存 generation 键，缺省或空值仍为五键。原始输入的键集合另核 |
| U186 查名或查编号 | 同模块的 parse_id、nondigit、by_name 联合 [member_query](../scripts/domain/boundary.rs) 接入 [resolve_in](../templates/project/live/src/profile.rs) | 可选正负号之后的非空 ASCII 十进制数在有符号 64 位范围内才作为编号。数字部分出现非数字时按原名查，第一参数为空，第二参数为完整原文。查名没有过滤空编号，返回多行时仍须拒绝。按有编号的行分组不足以保证全表唯一 |
| U187 只按姓名查询 | [directory](../scripts/domain/directory.rs) 的 unique_id、group_counts、eligible、filtered_name 接入 [resolve_in](../templates/project/live/src/profile.rs) | 对任意恰有一条非空编号的姓名组，只有全组一条且编号为正才允许用裸姓名绑定。即使先读到有编号记录，只要存在第二行仍拒绝。零行和取列错误由适配器提前返回 |
| U188 重名成员核对 | 同模块的 agrees、qualify、from_table、qualified_lookup 接入 [namesakes 和 find](../templates/roster/src/lib.rs) | 全部同名行各返回一次，顺序任意。队伍和期数在同一行精确相符、该行有正编号，且每条其他同名记录都至少有一项已知不符，才返回该行编号。未知字段不能排除候选。资料的真实含义及外部来源的完整性仍需核实 |
| U189 名册更新 | 同模块的 lost_identifier、owner_edit、first_id、rename_fields、rename_refresh 联合 U178 至 U180 | 未确认移除时少一个旧编号也拒绝。完整快照中只更换有编号行的姓名，保持所有编号、行序和其他字段。新名未被他人使用时，全表中仅此人匹配。首个编号存在性和改名位置分别核对 |
| U190 改名后的回读 | 同模块的 after_rename 联合 U181 至 U183、U187 | 完整更新提交后，任意串较早的正时间快照都在计数前停止。没有其他写入时，快照头及全部新行保留，按唯一非数字新名查得原编号。事务及生成列依赖已核对的数据库行为 |

[本地导出](../templates/project/live/src/local.rs)用全列表执行守卫，之后才选择单条。两次查询之间不保证状态不变。[确认追加](../templates/project/live/src/control.rs)的串行入口把同一事务交给 [plan::supplement](../templates/project/live/src/plan.rs)，先核对范围和单条无编号条件。守卫通过后仍须检查观看引用、既有候选、剪点及原进度。U175 至 U177 只涉及该只读守卫，未把后续写入、成功提交或投稿计为其结论。

U113 的 `save_book` 将前一版本递增，`bind` 固定制作记录的来源、版本、事件、剪点与候选摘要，已存在的绑定仅允许在等待制作时更新。U114 的 `locked` 从新格式标记、原前缀及去掉视觉换行的正文重建封存标题。U115 的 `enqueue` 同时检查封存目标的字节和 SQL 目标的字符，生成待办、计时两条写入语句和参数。`registered` 要求各影响一行，读回时间等于原回执时间加 600 秒。`write_order` 在观察到提交成功的分支核对两条语句使用相同稿号与目标。`failure` 区分超时、失败退出和其他未确认结果。

上述结论的输入是已经交给领域函数的值。独立性不要求模型重复推理得到相同内容。页面中的人物、动作、时间戳与审阅语义、人工授权、压缩编码、像素、标题与封面视觉层级、别名表完整性和平台行为均不能从区间与字节证明推出。SQL 文本和参数已约束的部分仍依赖实际驱动、表结构、锁和事务。JSON 适配、FFmpeg 调用、游标提取、计时进程存活及所有外层调用顺序尚未全程机械验证。缺失或矛盾的外部观测必须保留断点。

对观看页、断点、候选、引用和新复核字段，主程序 serde、serde_derive 1.0.230 与 serde_json 1.0.157 的条件仅为按声明编解码并保留类型、值与顺序。逐项核对实际来源、业务校验、写入及读回。原生音画、时间、分页、媒体身份和 Agent 判断都可能错误或缺失。只能从可见记录判断一致性和覆盖缺口。

U115 的十分钟按本机 Unix 整秒读数差至少 600 判断。拒绝无效读数及溢出。取整或系统校时会改变实际等待时长。同机同一未被替换的锁文件在最后一个持锁句柄关闭后释放。须核对所有入口取得同一把锁并在锁内复查，失败不写。排除外部改库和跨机竞争。先持久化待办再启动进程，启动失败、中断、休眠及延迟与恢复安全分别记录。不得假定最终执行。平台与 biliup 响应可能缺失、延迟或矛盾，只有原账号、原目标和肯定回读都相符才记入集。结果不明只对账，列表完整性和远端防重无保证。

U106 至 U110 的数据库观测来自同一工作库。[上传器](../scripts/uploader/upload.rs)按阶段消费 Rust 对象，提交前先提交数据库事务，成功后持久化回执。[投稿入口](../templates/project/live/src/posting.rs)在写事务里重读当前尝试、原审核和新许可，重签时数据库阶段保持 submitting。自动安全性以实际执行可信的协议版本、旧进程遵守相同锁、提交前的媒体接口不创建稿件为条件。原账号人工确认无稿是独立外部判断。

[画面依据](../templates/project/live/src/pipeline.rs)与[关键词复核](../templates/project/live/src/keywords.rs)共同使用封存时的画面数据格式。旧构建标识只是一项待验证的输入。文件系统实际内容、Serde 字段装配与编码、摘要计算、命令分派、锁及 SQLite 的执行与回滚尚有证明缺口。旧离线流程源码只供静态了解登录副本、查集、中断、回滚、参数变化、直发续跑和未决回执的历史边界。线上登录、真实受理及单集列表完整性仍依赖平台观测。

U105 和 U116 至 U121 共用 [person、settings、apply、load 和 Review::validate](../templates/project/live/src/keywords.rs) 调用的领域函数。主程序使用相同的五字段 Rule 声明。核对锁定编解码版本、联合主键、按位置绑定的参数及单事务内实际结果。每次编辑都重新读取该范围可见的规则，若原有可见记录无效或回读不符则停止。对已验证的提交控制流，仍需核对实际连接与事务来源、驱动实现、回滚、建库迁移及跨提交再查。规则列表以外的 JSON、输出设备及人工复核语义另验。

U122 的日常入口由 [work::migrate](../templates/project/live/src/work.rs) 持有事务。[cut::migrate](../templates/project/live/src/cut.rs) 仅在连接处于自动提交时自行开事务并再次检查事务状态。索引查询返回旧库标志时，仍沿用原有的投稿历史迁移与核对。全新库不套用旧库数据搬迁的结论。应分别核对 [账本](../templates/project/live/src/ledger.sql)、[观看表](../templates/project/live/src/watch.sql) 和进度表。U123 只覆盖项目交付给驱动的键。语法、字段来源和回调返回关系无法保证 SQLite 必然执行成功，也不能据此认定已经读回业务行。

U116 对直接字符给出完整规范键。U119 为条件证明。仅在主程序使用 Rust 1.97.1 时，对过滤后仍需展开的非 ASCII 且不在 U+4E00 至 U+9FFF 的单个字符，按该版本的 Unicode 小写映射解释 `c.to_lowercase().collect::<String>()`。允许多码位输出。其他版本、其他字符 API、整串规范化和业务语义均不在此条件内。无映射约束时普通词的安全限制仍成立，`one_scalar` 与 `inconsistent_expansion` 说明此时同一原文不足以确定同一键。

U102 至 U104 在 [keywords](../templates/project/live/src/keywords.rs) 使用相同代码。crossing、fallback、disjoint 对跨句命中、错时钟或词文失配后整句回退、重复词时间窗分离给出一般结论。去指定标点和空白后，ASCII 与基本汉字直接完成大小写处理，其余字符仍用 Rust 逐字符小写映射。逐行 JSON 解码、规则来源、UTF-8 投影与实际语义另验。

信号携带纳秒，输出转换为浮点秒。验证依赖 serde、serde_derive 1.0.230 和 serde_json 1.0.157 按既定名称、类型及省略规则编码信号，保留字符串和有限浮点数的数值类型，按实际 JSON 值判等。该条件仅用于此结构。维护时核对两个时间字段均调用 serialize_time、缺少可选字段时不写 null，以及编码出错的传播路径。

U100、U101 的[渲染适配](../scripts/render/marks.rs)从同一片段读取 lines、parts 和 art.marks。核对 serde_json 1.0.157 和 Rust 提供的字段、数值词法、UTF-8 字节、字符顺序及字母数字属性。修订时 get_mut、as_array_mut 须借到同一个数组，借用不改值或重排，操作只反映到该字段。该条件不涉及方案持久化和成片中的色带像素。

U98 的 [plan::signature](../templates/project/live/src/plan.rs) 依赖主程序 serde 及 serde_derive 1.0.230 和 serde_json 1.0.157 在现有 Canonical 格式下如实编码键值、层级、数组次序和不同字符串。另依赖所用摘要库正确处理这些字节，核对范围内无影响判断的碰撞。升级时对照换图、仅改顶层编号、嵌套同名键、转义字符及精确数字在原格式下的字节。

[题图入口](../scripts/render/chapters.rs) 依赖 roxmltree 0.21.3、usvg 和 resvg 0.49.0、tiny-skia 0.12.0 对受支持的自包含 SVG 子集正确解析节点和属性、提供描边边界并按指定画布与变换交付 Alpha。另核对 XML 遍历、标题别名、画布、变换和最终像素。Verus 的时钟从整数纳秒开始，输出标签和表情透明度以千分比计。公开动画接口中的浮点秒数和比例转换需要单独验证。

U92 的 [replace](../scripts/uploader/replace.rs) 二进制与验证入口使用同一个模块。依赖 clap 4.6.1、clap_derive 4.6.1、clap_builder 4.6.0 按声明解析，serde 1.0.228 和 serde_json 1.0.150 按具名字段读取和编码，缺少可选值时按声明省略。验证从输入观测到带类型的请求体。复验时另查实际命令入口、JSON 投影、标题规范化与真实别名、发出前的封面或视频写入及平台回执。

U93 和 U94 的[主程序](../templates/project/live/src/audit.rs)用 plan::project 和 observe::fields 提供同一份解码数据的两个视图。declaration 核对配置、公开分区和声明文本。report::receipt 串联实际判定与具名输出，验证单集编号、绑定与核验标记的关系。证明要求实际接线如实提供观测。主程序的换片回执依赖 serde 及 serde_derive 1.0.230、serde_json 1.0.157 按声明编码，保留具名字段、整数、布尔及空值。真实页面内容、数据库写入及回滚另验。

U89 至 U91 从 [plan::project](../templates/project/live/src/plan.rs) 交付的树开始。须独立核对适配保持字段名、值类型、数组长度与顺序，传递正确的原始值和模式。主程序启用 serde_json 的 `arbitrary_precision`，按 `Number::as_str` 的结果计算，指数的 E 可转为 e，未标符号的指数可补上 +。长度限制为转换后 128 字节，指数绝对值至多 128。使用 Rust 的 UTF-8 字符迭代，基本汉字和 ASCII 字母数字以外的词元仍经 `char::is_alphanumeric` 过滤。Serde 实现、投影适配和标准库分类不在证明范围内。

### 审查修复的契约

| 证明位置 | 生产路径和边界 |
| --- | --- |
| [season](../scripts/domain/season.rs) 的 unattached、conflicting_membership、placement、all_sections | [audit](../templates/project/live/src/audit.rs) 保留创作详情，结合公开页及响应内全部小节。添加和放弃均要求有未归集依据、目标小节确认缺稿且其他小节均未命中。响应完整性及服务端后续变动不在证明内。 |
| 同模块的 bound_snapshot、absence、waiver_evidence | 放弃入集逐稿核对原版本和绑定，保留查缺时间、UID 和原目标。只有版本、稿号、目标与 UID 的写入文本逐项匹配原稿才生成语句。证明约束投影字段、语句与分支，远端返回真实性及数据库事务执行另核。 |
| [viewing](../scripts/domain/viewing.rs) 的 legacy_source、source_ready、expose、current_rules、old_output | [观看](../templates/project/live/src/watch.rs)、[本地导出](../templates/project/live/src/local.rs) 和[恢复](../templates/project/live/src/cut.rs) 分开核对来源、可读路径、规则、历史复核及当前资格。旧下载缺修订时，只接收已知类型，场次标记、轨道、时长和文件稳定性须通过核验。实际探测结果属于外部观测。 |
| 同模块的 disjoint、same_coverage、renamed_cut | 对有效有序区间证明相同覆盖等价于两个方向均不与对方缺口相交。路径、事件号和区间分割不改变同内容、同时间范围的排重结果。 |
| 同模块的 retire_piece、hold_inputs、recovery_protects_inputs、release_input 和 [files](../scripts/domain/files.rs) 的 recover、unlink | 断点提交、活动引用、共享依赖、换片状态、隔离前后身份和摘要分别核对。只要同场下载日志仍有待办或观看未结，批次清理和独立清理都保留原片及转录。无下载日志的旧库沿用观看保护条件。日志读取、真实目录、独占改名和持久化仍属于外部条件。 |

### 投稿身份的条件和故障排查

只信任身份接口在查询时准确反映所发会话。主程序经 curl 查询，上传器经 reqwest 查询。必须收到 HTTP 200、整数业务码 0、布尔登录状态真，以及与预期相同的规范正 UID。接口缺项、重复字段、无法解析、请求失败或账号不符时停止。接口不证明现实中的自然人归属、人工投稿授权、未来会话持续有效或投稿已经受理。

1. 主程序在发证前核对登录文件、接口、封存和事务内绑定。检查账号、版本、代次和本次授权，排查时不要输出登录文件、请求头或完整响应。
2. 使用当前源码构建的上传器必须响应 `--permit-version` 为 `upload-v3+nav+stages`。原许可摘要仍按 `upload-v2` 计算。旧入口无法通过预检时按项目构建说明离线重建。探测字符串不能证明二进制来源。
3. 上传器和换片工具首次查询成功才取得可上传客户端，最终提交、换片或同步单集标题之前重新查询。客户端忽略响应写回的 Cookie，不跟随重定向，不为最终提交重建会话。只有新的核验结果能生成一次性提交对象。核验和写入之间仍有时间间隔。
4. 如果发证后中断，保留原有未决状态并按[中断恢复](publishing.md#中断恢复)核查。素材可能已经传输，失败不产生新的授权。不要根据本地失败直接推断平台结果或自动重试。

依赖按相应 Cargo.lock 核对。主程序使用 serde 1.0.230 和 serde_json 1.0.157，上传器使用 serde 1.0.228 和 serde_json 1.0.150、reqwest 0.13.4。依赖反序列化器按名称及类型交付值、HTTP 栈发送指定会话并返回本次响应、Rust 的移动和错误传播语义、操作系统提供真实句柄元数据。Verus 不执行 Serde、异步传输、外部进程和 SQLite。变更依赖或适配代码时重新核对适用条件与拒绝分支，历史离线流程仅供静态查阅。

### 编解码和生产调用

- [数字与转义](../scripts/domain/codec.rs)由方案、预览、查询、音量表和 SVG 绘制调用。正 i64 编码后再解析得原值。成员和场次 ID 不接受符号、空白和前导零。非负秒数按 JSON 数字语法读取，最多 128 字节，指数绝对值不超过 128，必须能精确换算成 i64 纳秒。命令行也用此子集，半秒写成 `0.5`。尾数多出的小数位只有在换算后均为零时可舍去。Serde 提供数字词法及字段类型。音量表额外处理符号和负无穷。
- `emit` 每次追加一个 XML 字符的实体或 UTF-8 字节。合法字符的单元逆映射成立，非法 XML 字符替换为 U+FFFD。逆映射是规范函数，完整的 XML 文档解析、字符迭代、Unicode 规范化、字形与图像另验。
- [Serde 适配](../scripts/domain/observe.rs)只在 Cargo 中编译。将已解码对象交给[字段查找](../scripts/domain/fields.rs)后，方案、授权、回执、换片权限、标题封面和公开页的部分字段名及类型由契约约束。对象枚举、重复键进入 Serde 时的处理、数组投影、账号与封面名规范化仍须实测。合集在目标小节内按 BV 或 AV 定位，恰有一项命中且两者均一致才可采用。
- [授权判断](../scripts/domain/authorization.rs)在写事务内使用具名观测，检查封存记录与当前版本、绑定、候选范围和关键词依据。停用扫描时，只接受授权列表中的空值对应封存记录中省略的关键词字段。具体可通过实例还独立改变授权、已消耗、已有回执、账号代次和复核值。[主题校验](../scripts/domain/topics.rs)验证判定文字、理由存在标志、命中唯一性及输出状态。SQLite 读写、配置与文件比较、摘要来源、人工判定和用户授权来源另验。
- [帧时钟](../scripts/domain/clock.rs)以拆开的帧率分子和分母字节、尺寸、旋转和矩形为输入，验证首选与回退、画布范围和偶数限制。由末帧可表示和帧中心单调性证明二分查找的结果。对任意帧率下唯一命中且算术可表示的独立短切段，预览和正式绘制选用相同时间，无重音时保持静止。另用两种帧率核对具体取样实例。
- `sample_clock` 在唯一命中、时钟有效、各段非空且前缀及中间结果可表示的条件下必定成功。任何成功结果均满足全局帧号、局部索引和源时间边界。预览取帧与成片共用人物轨滤镜。`seek` 将剪点帧索引转换为报告取样时间。正增益按连续保留原声满一秒判断。实际编码后真峰值和帧时钟另验。
- [清单](../scripts/domain/playlist.rs)的 `event` 按 `tags` 给出的标签表验证前缀、首个逗号前的时长字段、完整结束标志及缺片事件。状态机验证地址与正时长配对、累计溢出、结束状态、容差和完整断点标签计数。分行、去空白、URL、下载与文件身份另验。只有完整媒体清单能作核验依据。
- `rgb` 仅接受六位十六进制字节。`palette_roundtrip` 对任意三个 u8 通道证明 `hex` 输出去掉井号后可还原原值，且 `foreground` 输出通过亮度判断。`foreground_examples` 只锁定黄、蓝两例。色卡内容、字符串适配和实际像素另验。
- [字幕与叠化](../scripts/domain/editing.rs)、[时序与缓存](../scripts/domain/motion.rs)和[匹配](../scripts/domain/names.rs)验证连续剪点归并、章节及图层选择、重音和重点词区间、帧缓存各字段等价、跨句命中位置。严格起点命题以时序严格递增为前提，通用游标在相同时刻选择最后一个已开始的短语。分词、听感、模板校准图、词表和语境另验。禁止把形式化验证结果解释为能够识别所有 K-pop 人名。

## 证明以外的验收

媒体验收基线为 FFmpeg 和 FFprobe 8.1，libavcodec 62.28.100、libavformat 62.12.100、libavfilter 11.14.100 的编译与运行版本相同。对实际支持的滤镜和编码器，依赖其在成功运行时按参数解释时间基、声道、像素格式、淡化和响度读数。进程失败、工具路径、构建选项、输入损坏和输出完整性仍须检查。版本或构建变化后重新核对条件。

外部契约须写明版本、输入子集、可依赖的输出和失败条件。只在锁文件对应的依赖及约定配置下沿用结论。例如 JSON 库按类型交付字段，仍须检查缺失、空值和错型。事务证明要求同一数据库、同一版本、串行提交、冲突写入失败及回滚生效。版本、表结构或配置变更时应重做兼容性验证。操作系统的路径身份、写入持久性、平台是否受理及对账人员判断不由这些契约保证。

Verus 验证纯函数的前后条件、循环不变量和整数边界。验证器统计包含循环等验证单元，不能换算为整套程序的证明比例。色卡切换的前提是传入有效且无重复的选择，GUI 从空表逐次调用。数据库约束、事务隔离、路径身份、摘要计算与读取、外部接口返回和授权来源均须另行核查。

核对契约时先找能区分新旧行为的输入，再追到实际调用点。U51 原先只在有前次回执时检查同版，首次同版仍满足旧契约。U48 原先接受单个“已固定”标志，配置存在与本帧完成校准可能不一致。U39 原先只看到两个已取整的毫秒数，原本 400 毫秒的首帧可能传成 16 加 383。三个问题分别需要补全条件、传回实际渲染结果、前移时间判定。即使规则已证明，仍要以故意错配的输入验证调用者。

对换片分别检查平台受理、最新稿件公开、数据库登记和清理资格。预览来源、回执文件配对、数据库回滚及清理预览失效按观测分支建模。只有公开页和创作中心核实后才登记回执摘要，保留原始证据。只读回查不写核验结果。

- 文件替换、配置变化、重新绑定和回执丢失须在恢复证明中分别建模。未覆盖的并发次序单独列出。
- [换片记录](../scripts/replacement.rs)以旧 CID 和新 CID 连接已受理的换片，重算本地确认方案摘要。分别核对响应缺失、标题变动、断开的记录、公开页和合集仍指向旧版。平台返回、文件读取、摘要算法及观众设备实际播放不在 U50 和 U51 的证明范围内。
- 自定义画面的本地依赖写入 `cover_asset`、`assets` 或工作项目的 `scene_assets`。未声明的动态依赖和系统字体变化需要人工检查。
- [题图检查](../scripts/render/chapters.rs)拒绝空白、外部引用、越界和无效时序。形式化证明覆盖传入的判断与时间边界。真实业务中的表情、发言人、动效、字幕、色彩与听感需要逐条人工审片。字体、栅格、任意场景分支、哈希和图意单列。
- 只有用户授权相应业务时才查询真实服务、登录或投稿。形式化结论不确认真实账号有效、远端审核状态或平台当前行为。
