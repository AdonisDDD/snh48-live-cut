# IdolCut 工作目录

**简体中文** · [English](README.en.md) · [免责声明](#免责声明)

由 snh48-live-cut 在用户项目生成。日常直接告诉 Codex 成员与日期。下列操作由 Codex 按需执行。运行环境需要 POSIX shell、Rust 1.100.1、Cargo、tar 和 C 编译器。联网准备还需 curl。所有命令从本目录执行。

> [!IMPORTANT]
> Skill 不直接提供直播或电台回放文件、播放链接、直播平台的清单查询、鉴权或下载实现。新模板的 `list` 和 `download` 只提示尚未接入。Codex 会优先复用本项目已有工具，缺少时按授权在这里补齐实现和形式化证明。只剪本地原片可跳过在线回放配置。只做本地导出也可跳过 B 站登录。

## 特别感谢

感谢 **[biliup](https://github.com/biliup/biliup)** 的作者、维护者和贡献者。IdolCut 使用其登录与合集管理工具，定制上传器沿用了其封面上传、视频分片和网页投稿实现。来源说明和原 MIT 许可证保存在工作目录的 `uploader/` 下。

也感谢 [yaya_msg](https://github.com/yk1z/yaya_msg) 带来的启发。

## 安装后的首次配置

用 `./idolcut setup` 做本地检查。按需在本机运行 `./Setup.command`，`--token-only` 和 `--bili-only` 分别补回放凭据与 B 站登录。输入 y 扫码登录一个账号，m 可连续添加。`./BilibiliLogin.command` 可新增或指定 UID 重新登录，失败或扫错不覆盖原账号。禁止把凭据发到聊天或提交到仓库。仅配置时不查实际场次、不下载原片、不投稿。

- `./idolcut db init` 补齐数据库。空模板没有内置名册。按技能的名册指南使用 `./idolcut members init --from 完整名册.json`，或在授权和核实来源后用 `--online`。已有非空库直接复用。仅缺人时用 `./idolcut members find 姓名 --online` 补查一次，更新本地快照用 `./idolcut members refresh --from 完整名册.json`。
- `./idolcut members find 姓名` 显示身份、ID 和主色。重名时用 `./idolcut members find 姓名 --team 队伍 --generation 期数` 同时核对两项，确认唯一后用 ID。名册中的 `generation` 为可选文本，资料不足时停止，不凭排序或在团状态选人。
- 用户明确指定色名时，`./idolcut color 成员ID --name 主色名 辅色名` 按顺序精确匹配内置色卡，单色省略辅色。未指定则用 `./idolcut member 姓名或ID` 复用或点选。取消保留旧记录。`./idolcut use 成员ID` 切换，`./idolcut color` 重新点选，`./idolcut profile` 回读颜色顺序、账号和偏好。
- `./idolcut account list` 核对 UID，旧单账号可用 `./idolcut account import-legacy` 保留原文件并导入。用 `./idolcut account bind 成员ID UID` 指定或改绑，每人一个账号，允许多人共用。`account unbind 成员ID` 只解除当前项目中该成员的绑定，保留共享登录。未绑定可剪辑，不能投稿。实际验证登录使用 `./idolcut account check UID`。
- 共享登录由本机当前用户的所有 IdolCut 项目共用。删除会影响这些项目。先核对其他项目是否仍需要该账号。仅在本机打开 `BilibiliLogin.command`，选择 `d`，输入并确认目标 UID。工具仅检查当前项目的绑定和未结稿件。删除后保留成员记录和稿件，使用该账号前需重新登录。
- 保持技能安装目录可用。项目通过 `.tools/snh48-live-cut` 引用通用源码。Rust 和 resvg 负责绘图，编码需要 FFmpeg、ffprobe、中文字体及 H.264 和 AAC 支持。可用 `IDOLCUT_FONT` 指定字体文件，无需浏览器。点色用 GPUI 和 GPUI Kit，转录用原生 sherpa-onnx 和 SenseVoice。长期工具、环境和模型在 `.tools/`，任务和构建缓存放在 `.tmp/`。

## 更新项目

更新技能后，Codex 在本目录运行 `sh "$SKILL_DIR/scripts/install" --build`，其中 `SKILL_DIR` 指向新版技能。安装器更新未改动的通用文件。遇到冲突由 Codex 对照新版合并本地修改，再编译并核对 `./idolcut queue`。账号、素材、数据库、成员设计和回放实现保留。仅展开文件可用 `--files-only`。

## 成员设置与两种模式

`./idolcut settings 姓名或ID --json` 不切换当前成员，汇总模式、配色、账号、默认创意和偏好。模式按成员 ID 保存，直播和电台共用。切换成员、换绑账号或重启都不改变设置。

| 模式 | 设置命令 | 执行方式 |
| --- | --- | --- |
| 逐条复核（默认） | `./idolcut settings 成员ID serial` | `./idolcut workflow 方案.json 去向 --json` 只剪当前一条。Agent 复审并锁定后交付，用户明确通过后执行 `./idolcut cut 直播ID publish 版本号 --advance --json`，核验完成才制作下一条 |
| 整场直发 | `./idolcut settings 成员ID direct` | 用户授权本次范围内直接投稿后，执行 `./idolcut workflow 方案.json 去向 --publish-all --json`。遇到 `review_creative` 由 Agent 实看复审，通过后用 `./idolcut workflow 直播ID 原去向 --publish-all --resume-version 版本号 --review 复审.json --json` 继续。逐条锁定、投稿和回查，不等逐条批准或平台审核结束 |

`./idolcut settings global keywords` 与 `./idolcut settings 成员ID keywords` 分别查看全局和该成员的有效规则。用 `add`、`remove` 或 `update` 维护数据库。Codex 从理解原片起检查相关语境，用 `./idolcut plan keywords 方案.json --json` 核对每条候选，加 `--review` 写入判断。串行明确提醒，直发跳过相关或存疑项，见 `keyword_skips`。缺少转录或判断时先补齐。

已保存的方案可用直播 ID 代替路径。去向为 `standalone`、`awaiting-season` 或已核实的 `合集ID/小节ID`。直发前核对选段、字幕、画面设计、账号、声明和去向。多场按授权范围逐场执行。用 `receipts` 汇总稿件，`completed` 表示本场处理结束，公开状态以每条回查为准。明确退稿单列，继续下一条。未知结果先按原账号对账，不重投。旧待审版本和返修单独复核。改模式、`render --next` 及独立导出均不会触发投稿。

`data/recordings.sqlite3` 的 `member_settings` 保存模式和偏好。用 `./idolcut settings 成员ID update` 从标准输入合并 JSON，支持 `live`、`radio` 和 `season`，未指定字段保持原值，传 null 清除相应字段。可在节目偏好的 `scenes` 中把创意名映射到本地场景。首次迁移由 `db init` 读取旧版 `Config/member.json`，不覆盖已入库记录。后续只维护数据库。账号绑定、配色和创意沿用各自的数据库命令，项目共用的投稿默认值仍在 `biliup.json`。凭据和美术文件留在本机。

## 单命令与自动化

接入回放后，`check-live [成员]` 和 `list [成员]` 默认联网查询发起时往前 24 小时开播的直播和电台，包含起止时刻。未填成员时使用当前成员。指定北京时间自然日用 `check-live 成员 --date YYYY-MM-DD` 或 `list YYYY-MM-DD 成员`。禁网时只查本地状态。下载仍按实际开播日或已登记场次限定。

只检查本地剪辑用 `./idolcut setup --for local --json`，其他单项为 replay、transcribe、publish、season。添加成员或点色后，用 `./idolcut use 成员ID` 明确切换主播。未加 `--publish-all` 的 workflow 始终逐条复核。若返回 `direct_scope_changed`，先核对账号、绑定代次、配置、去向、有序方案及制作与语境依据。仅在用户明确授权变更后才加 `--publish-all --reauthorize`。

同名主题请使用 `plan keywords` 返回的 `topic_id` 消歧。设计用到的额外文件在 live 或 radio 偏好的 `assets` 数组中列出项目相对路径。直发时无法解析默认创意会暂停。复核前重新检查成片及制作依据。确认结束旧的本地任务才执行 `./idolcut export close 目录 --confirmed`，保留导出文件并解除该任务的共享依赖。

项目根目录运行 `./idolcut --version` 查看技能版本和本地构建摘要。查询绑定用 `./idolcut account list --json`。查回放用 `./idolcut check-live [成员] [--date YYYY-MM-DD]`，未接入或分页不完整返回未知。视频登记需要音轨和有效视频流，电台需要音轨。下表工作流命令末尾加 `--json` 获取一份结构化结果。使用 `status`、`next` 和退出码决定后续操作，按字符串传递成员、直播和稿件 ID。`setup --json` 汇总本地缺项，不验证远端登录。`queue --json` 返回任务、独立场次、原账号和未决回执，待制作状态没有可复用的版本号。

| 操作 | 命令 |
| --- | --- |
| 单场已剪判定 | `./idolcut status 成员 --live-id 直播ID --json`。`edited=true` 即已剪，缺文件仍有效。跳过看 `skipped`，未登记时为 null |
| 成员与配色 | `./idolcut member 成员 --json` 复用有效设置。重名改用 ID。`./idolcut color 成员 --json` 只改该成员，按顺序点选主色和辅色 |
| 原片与转录 | `./idolcut register 直播ID 文件名` 从已有记录取类型和时间。首次登记需补这两项。内容变化核实后用完整参数加 `--replace`。`./idolcut analyze 直播ID --json` 自动复用已核验结果或断点 |
| 方案与字幕 | `./idolcut render --next 直播ID --json` 续做。`./idolcut plan show 直播ID --json` 查看字幕标识。`./idolcut cut 直播ID revise 版本号 --line-id 字幕标识 --text "新字幕" --json` 只改本条，重渲染后重新复核 |
| 串行通过与核验 | 明确通过当前锁定版本后，`cut 直播ID publish 版本号` 可加 `--advance --json`，核验通过后推进当前条，下一条仍须单独批准。结果不明时按原账号对账 |
| 批次与保留 | `cleanup 批次号 --json` 预览，核对后把 `preview_id` 传给执行命令。独立导出和手工原件不属于批次。明确要求重做且无开放任务时才用 `job 直播ID reset --confirmed "原因"` |

## 逐条制作

直播与电台在制作时写 `storyboard.intent` 和 `storyboard.parts`。每个剪段对应一组镜头，每镜按原片秒写 `at`，从段首依次标明实际内容 `source`、剧情作用 `purpose`、声画处理 `treatment`。以内容决定节奏，不设动效配额。

本地运行 `./idolcut preview report 目录 --cuts --json`，正式目录在 `--cuts` 后加本版方案路径。Agent 听看成片和封面，对照 `creative_reviews` 的每镜帧区间核查实际效果。在项目内写复审 JSON，带回 `binding`，在 `parts` 各组逐镜写原片 `at` 与成片观察 `observation`，另填 `story`、`rhythm`、`presentation`。发现问题先修订再复审，通过后才填 `verdict` 为 `pass`。本地登记用 `./idolcut export review 目录 序号 复审.json`，换片正式预览用 `./idolcut preview review 任务名 复审.json`。两项均不投稿。

Codex 用 `./idolcut watch 成员ID 直播ID overview --json` 恢复摘要、话题和推荐，完整记录用 `status`。只传送已获授权的媒体。默认 `hybrid-v2` 用 `prepare` 准备本地转录及视频概览，通读全文并核对全场声音提示。视频用原生 Video Understanding 只看整场彩色无声副本。电台跳过画面。全部推荐、备选和疑点连同语境回原片精看或原声精听，成片仍完整复审。明确要求完整原生理解时，建库前按场选 `full`。旧库按原标准沿用，切换请求从空游标开始。只观看、只出方案到候选库结束。

开始制作时，Codex 用 `./idolcut watch 成员ID 直播ID select --json` 和来源键、候选库版本、稳定编号列表生成草稿。保留每条的 `watch` 和 `parts`，再填目录短名 `title`、唯一封面主标题 `art.headline`、`guests`、`lines` 以及视频的 `cover_at`。补剪沿用同一候选库。仅改标题、模板、发布参数或重试无需重看。修改剪点先修订候选版本。正式制作和恢复再查 `./idolcut queue --json`。

每条 `guests` 列出本条连麦者的成员 ID 字符串，不含主播。确认无人连麦用 `[]`。字幕第五项为发言人 ID，省略表示主播。正文只写原话，多人字幕由 Rust 逐句加上发言人及分隔标点，换行不重复姓名。直发前须核实全部剩余切片，缺少声明、身份不明或缺色时暂停。用 `./idolcut color 成员ID` 在本机点选并回读，补齐后再续做。配色仅从本机数据库读取。

成员和直播 ID 均为十进制字符串。剪点、字幕和视频直播的封面选帧使用原片秒数。`parts` 保留所选候选的非空区间序列。Rust 核对区间及实际时长。用 `tool_args` 原样调用视频工具，电台原片只请求声音，画面记录留空。制作时从选择或方案查询回执读取 `authoring`，仅将内容选择写入方案。

按 `authoring.clips` 逐条填写 `art`。每条明确给出 `beats`、`marks`，听校后可分别填空数组。支持章节的电台填写非空 `chapters` 或明确写 `null`，竖屏题图模板必须逐章配图。不支持的项目省略。旧稿重新制作也按同一要求核对。

按每条的 `format` 区分。竖屏直播 `portrait` 检查人物区、模板和题图。横屏直播 `landscape` 保持原构图，检查字幕带，省略 `art.chapters`，不套竖屏模板。两类视频都只记录看清的真人表情，省略 `art.reactions`。电台 `radio` 的 `source` 只写听到的事实，后期角色表演写入 `treatment`。封面沿用成员设计，省略 `cover_at` 和 `art.video_rect`。

仅当电台的 `reactions.required` 为真时填写 `art.reactions`。每项为 `[原片起秒,原片止秒,部件名,整数强度百分比]`。读 `reactions.components` 的 `name`、`effect`、`channel`、`strength_percent` 和 `opaque`。按起点排序，不跨跳切。同通道互斥，不同通道自由组合，保持原样写 `[]`。在项目 `scene_expressions` 按底图和创意登记部件，在正片调用 `render::reactions` 逐层绘制。请核对动作与原声的配合。

Rust 处理帧率、视频区叠化、响度与真峰值，编码和波形使用相同的音频处理。仅视频按需用 `art.video_rect` 指定画布内的偶数坐标和尺寸 `[x,y,宽,高]`，自定义画面和字幕须同步避让。视频跳切时检查背景不变暗，电台无画面淡变。用 `preview native 媒体路径 [起点 终点]` 准备原生审片。已存候选用 `preview clip 成员 live 场次 序号` 或 `preview clip 成员 radio 场次 序号` 整条审片。按 `native_review` 在原生工具中核对所有成片音画。电台的 `preview design` 仅看示意。

所有成员的短标题、封面、画面主题和发布标题禁止出现 K-pop 人名。用 `./idolcut plan titles 方案.json --json` 检查 `title`、`art.headline` 和 `art.topic`，命中时按序号和字段改写。另核对词表外的姓名、艺名、译名、昵称和图片文字。原声字幕仍按实际发言校对。

仅视频直播对比相邻帧，选清晰、表情自然的画面，填写原片秒数 `cover_at`。只剪不投时跳过正式建批和投稿步骤，直接用 `./idolcut export --local-only 方案.json [--clip 序号]`。缺色条目单列，补齐后用相同命令续剪。查看 `清单.md` 和 `./idolcut export status 目录 --json`，用 `./idolcut preview report 目录 --cuts` 检查剪点。

1. 原片放入 `Source`，用 `./idolcut register 直播ID 文件名 视频或电台 带时区时间` 登记。完成观看后再按制作范围选条。只剪不投优先走独立导出。正式制作批次用 `./idolcut batch list` 恢复。
2. 用 `./idolcut plan save` 从标准输入保存已选择的方案，或用 `./idolcut render --next 方案.json` 生成一条。`./idolcut plan show 直播ID` 提供续剪副本路径、每条的 `clip_id`、顺序和状态。保留原副本，修改新文件。
3. `./idolcut cut 直播ID show` 核对阶段与版本。每条目录只含 `视频.mp4` 与 `封面.jpg`。新稿由 Rust 从登记日期、姓名和封面主标题生成完整标题，正文只去掉视觉换行。只换视频保留原稿标题与封面。
4. 待审时用 `cut 直播ID revise 版本号` 退回同一条，再用 `render --next` 只改当前候选。用户明确要求增删、合并或重排时，保留已处理前缀，沿用保留项的 ID，新增项省略 ID，运行 `./idolcut plan amend 新方案.json --confirmed`。总数和顺序随修订统一更新。明确放弃整场或剩余未制作的候选时用 `./idolcut job 直播ID skip`。先处理已开始制作的当前版本。未投稿的场次记为已跳过，已有投稿的场次记为已完成。保留已处理条目和回执，文件仍按批次清理。明确放弃当前版本才执行 `cut 直播ID skip 版本号`。

## 成员创意

由 Agent 根据成员、当场内容和应援色创作。随包画面可替换。用户偏好存在成员设置表对应成员 ID 的 `live` 或 `radio` 对象里。全部可选，只写 `style` 一句创意方向也可以。文字只供创作参考，需把构思真正画进正片和封面。

项目的 `data/designs.sqlite3` 记录可复用的创意。先用 `./idolcut profile` 核对成员及两类默认创意，`./idolcut design list` 查看当前成员的全部创意。建库时若该成员此类型还没有创意，自动将成员设置中已有的 `style` 作为第一项。之后改动配置不会覆盖库中的创意，用户明确指定的偏好优先。

- 经复核可复用后，用 `./idolcut design save live '创意名' '构思说明'` 保存。电台改用 `radio`。同类型首项自动成为默认，同名保存更新说明，其他创意另取名。
- `./idolcut design use radio '创意名'` 将已保存的电台创意设为默认。仅在用户希望后续沿用时切换。单条用 `clip.art.creative_name` 指定已在源码注册的设计，不改变数据库默认项。
- 编码时 `meta["creative"]` 含对应成员和类型的默认创意名称、说明和可选竖屏锁定信息，缺项时为 `null`。资源路径取自成员偏好，不从数据库执行代码。默认创意无法解析时，只有未固定且未指定的本地和逐条复核任务可以预览基础画面。固定模板禁止回退。
- 竖屏直播由 Codex 按内容绘制每条题图，随情节切换，不增加图意审核。在 `live.chapter_templates` 登记题图区，新版动效模板同时登记到 `live.motion_templates` 做多帧校准。用 `render::story(c, frame, at)` 取章节名、文字透明度和矢量题图。按 `authoring.drawing` 给出的画区和字数限制编写 `art.chapters` 的原片秒数 `at`、短标题 `label`、独立图形 `svg`。可用 `layers` 按时加入图案，每层写 `at`、可选的 `end` 与 `svg`。电台在 `radio.chapter_templates` 登记，可只用章节名。电台正片的角色表情独立于章节切换，封面不叠加该动效。
- 用 `./idolcut preview clip 成员 live 场次 序号 --art .tmp/题图.json --task 试样名 --json` 本地试排。文件包含 `chapters`，试新模板时另填 `creative_name`。试样不进入换稿登记。经用户确认采用后，核对当前成员，保存创意并用 `./idolcut design inspect live 名称` 核实预览指纹，执行 `./idolcut design pin live 名称 预览指纹`。后续按默认模板制作。名称、标准人物区、校准画面不一致时排查场景与字体，禁止自动换版。

在项目 `Designs/scenes.rs` 的 `design` 函数中，按 `c.meta["member_id"]`、`c.video.is_none()`（电台）与创意名选择画面。返回 `Some(Scene)` 或用 `None` 交给基础画面。可从 `Scene::basic(c)` 开始修改。不要覆盖其他成员的创意。

- `c.cover` 区分封面和正片，`c.meta["design"]` 是成员偏好，`c.accent` 是主色，`c.clip["art"]` 为本条配置。新稿必填 `art.headline`，只用它绘制主标题，章节和主题单独排版。直播按 `cover_at` 取帧，保留 `c.video` 指定的人物区。
- `Scene.background` 是适配渲染画布的 SVG 片段，图片相对项目 `Designs/` 引用。动态文本用 `escape` 转义。`Scene.caption` 设置文字区域。每句填写 `[起点,终点,正文]`。Rust 按原片逐词时间对齐、分词、多行排版并推进短语高亮，缺失时间按相邻锚点插值，整句缺少逐词时间时按句长估算。正文、高亮和发言人只填色，禁用描边。第四项仅兼容旧方案，发言人仍在第五项。不要逐帧手写效果或另绘字幕。电台 `Scene.wave` 使用所选音频的真实波形。
- `Scene.animate` 可按画布、成片帧号、选段序号和原片秒数返回动态 SVG。帧号和选段序号从 0 开始。可用 `c.total`、`c.fps` 和 `c.peaks` 控制进度与动效。仅在项目源码里注册，不从方案或数据库加载脚本。
- 直播和电台都由 Codex 回听后在 `art.beats` 按时间写入原片起音 `at` 和强度 `level`，从 `authoring.beat_levels` 按听感取值。每句至多一个，普通句不标。Rust 让重音缓慢回落，剩余时间很短时保持峰值至换句或剪点。`preview clip` 的 `--art` 试排按当前版式提供支持的字段。
- 重点词底色写在 `art.marks` 数组，独立于短语变色和整句重音。每项有原片秒数 `at`、原文 `word` 和可选的 `end`。重复词注明从 1 开始的 `occurrence`。不跨句、不跨跳切、不重叠。程序按发言人的本地配色 `mark` 只在目标词下方铺色。可在 `--art` 文件加入 `marks` 试排。
- 新版式先在源码登记，另取名称。试样文件提供 `creative_name`、`chapters`，用布尔字段 `study_layout` 指明是否试排，在内存中检查版式与底色。用户采用后，将新名称追加到 `live.chapter_templates`、`live.motion_templates` 和 `live.mark_templates`，再核验指纹并固定。固定后每条可独立选择重点词。

## 投稿与合集

已有 BV 回执但缺 AV 时，用 `./idolcut audit BV号 --aid AV数字` 依原账号、稿号和完整标题核实。待建集的首条合格稿件会在 `season_reminders` 中提醒一次。用已保存的完整方案检查单条正式输出时，执行 `./idolcut preview report 版本目录 --cuts 方案路径 --json`。

仅支持公开投稿。旧配置中的 `only_self` 仅在原本公开时可沿用。若配置或原复核记录为「仅自己可见」，会停止投稿并保留设置。仅剪辑和本地导出不受影响。用户明确要求改为公开后，须重新交付复核。

- 核实 `biliup.json` 的版权、转载来源与创作声明。版权按实际填“自制”或“转载”，声明按实际填“含AI生成内容”或“无需标注”。Rust 处理平台编号、分区与标签。旧配置冲突时保留设置并停止。`./idolcut submit --check-config` 只查配置。`./idolcut submit 成片包目录 --recording 原片路径 --kind 类型` 可离线预览。缺少上传器时执行 `sh uploader/build.sh --offline`，仅在获准获取缺失依赖时去掉离线参数。
- 配置合集时用 `account bind 成员ID UID 合集ID/小节ID` 或已绑定后的 `season configure 合集ID/小节ID`。首次联网确认并保存名称和编号。日常读 `season cached --json`，缺失、失效、换绑或异常才重新查集。仅在需要定位目标时用 `season list` 和 `season sections 合集ID`。确认无合集可按规则单投，待建集用 `awaiting-season`，建好后按批次用 `season fill 批次号 合集ID/小节ID`。
- 串行模式交付前执行 `./idolcut cut 直播ID seal 版本号 [去向] --review 复审.json`，默认按成员偏好或原绑定唯一确认的小节入集。可指定 `合集ID/小节ID`。明确单投才指定 `standalone`。展示锁定的成片、封面、账号、完整标题、版权、声明和去向。仅通过当前版本后用 `./idolcut cut 直播ID publish 版本号`。修改主标题后重做制品并重新复核。每个版本单独授权。
- 新稿锁定合集时，登记回执并核验稿件。按程序计算的到期时间检查公开状态及原目标，确认缺失才添加并回读。仍在审核就由程序重新安排。整秒取整和系统校时会影响实际等待时长，原账号冷却、休眠和工作流锁可延后检查。待办保护文件，稿件核验后可用 `cut 直播ID verified BV号` 续剪。计时中断由 Codex 核实后用 `season resume --json` 恢复。旧稿不自动补集。用 `posts` 查本地记录，`audit pending` 合并回查，`audit BV号` 按原账号核查一条。添加结果不明只对账，禁止重复添加或投稿。
- 确认退稿后按 `./idolcut queue` 继续其他切片。用户要求返修用 `./idolcut rejected revise BV号`，已有任务时先登记，完成后再执行。按新方案只返修该条，重新锁定并交用户复核，通过后才能另投新稿。明确放弃用 `./idolcut rejected abandon BV号`。两种操作都保留原稿记录。
- 渲染中断且进程已退出可 `cut 直播ID recover 版本号`。投稿中断先看 `queue --json`。在 `submitting` 且为 `not_started`、`upload_interrupted` 或 `media_uploaded` 时，用 `cut 直播ID retry 版本号 --check --json` 只读核对当前条的本地依据。原版未变且发送获准后，串行去掉 `--check` 直接重试，整场直发用 `workflow 直播ID 原去向 --publish-all --resume-version 版本号 --json`。无需重做或重新审核。两种入口均核验登录并原子换发一次性许可。`restore` 仅用于终结旧尝试并返回原版待投稿状态，不发送。结果未知须先按原账号对账。
- `receipt_saved` 还在提交阶段时用 `cut 直播ID recover-receipt 版本号` 补登记。已投只做核验和合集处理。`submission_unknown` 禁止重投，先用 `account recent UID` 按原账号对账。确认已投用 `cut 直播ID receipt BV号`，已知 AV 号加 `--aid AV数字`。原账号、BV、AV 和完整标题匹配才写入，再用 `audit BV号` 回查。仅在进程已退出并独立确认无稿时使用 `cut 直播ID unsubmitted 版本号 --confirmed-no-post`。
- 用 `./idolcut status 成员ID` 查本地处理记录。`missing done` 表示原片已不在本地、该场已剪。默认保留记录和回执，清理符合条件的批次下载、成片及导出物，不因缺文件重新下载已完成或跳过的场次。
- `./idolcut cleanup 批次号` 预览，整批完成后加 `--apply --preview-id 预览标识` 按需回查并清理，`--offline` 仅使用已有结果。`./idolcut batch keep 批次号` 保留，明确解除后用 `batch release 批次号`。仅处理本批新建且身份未变的文件。未登记文件（包括 `.DS_Store`）、非空目录及用户自建目录保留。已公开且核验通过的成片按条清理，原片与共享文件等本场全部满足条件再清。待审、待处理退稿、身份不明和其他批次依赖继续保留。用户原件、数据库、成员资源和工具始终保留。

## 许可证

本工作目录中来自 snh48-live-cut 的原创代码和模板采用 MIT 许可证，见 `LICENSE.snh48-live-cut`。biliup 的原始版权和许可声明保存在 `uploader/LICENSE`。这些许可仅适用于对应的代码和模板，不涉及你的其他文件或媒体素材。

## 免责声明

IdolCut 是独立项目。提及平台、团体或成员仅为说明工具的用途，不代表官方合作、授权或背书。

- **素材与隐私**　项目不授予任何录播、音乐或图片的使用权。请分别确认你有权获取、剪辑和发布所用素材，遵守平台规则，尊重出镜者及第三方的隐私。请勿绕过访问限制。
- **内容与投稿**　自动转录可能出错，片段也可能脱离原意。请在批准投稿前对照原片核实上下文、字幕、标题、封面、素材来源和 AI 声明。你决定是否发布，并对所发布的内容负责。
- **账号与文件**　请妥善保管 Token、Cookie 和登录二维码，勿将其发到聊天或提交到仓库。整批核验后，完整流程会清理本批下载的原片和生成的文件。请提前备份重要素材，或明确要求保留成片。
- **服务与结果**　工具按现状提供。第三方服务、接口和审核规则可能变化，无法保证回放始终可用、投稿成功或审核通过。提交结果不明时，请先核对创作中心，避免重复投稿。
