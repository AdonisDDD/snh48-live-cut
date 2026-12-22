# 成员名册的初始化与更新

本页由 Codex 在用户指定的项目目录执行。技能目录只存放方法和模板，个人资料、名册和数据库都留在项目中。若用户只要求说明流程，直接解释即可。

## 成员与点色

- 重名时由 Codex 用 `./idolcut members find 姓名 --team 队伍 --generation 期数` 同时核对两项。只查本地，两个参数必须成对给出，不与更新来源混用。仅姓名查询会列出同名记录并返回歧义错误。不得选第一行、只看在团成员、忽略无 ID 行，或因只有一个 ID 就自动认定身份。
- 名册使用 `team` 与可选文本 `generation`。两项取自同一行，按原文比对，不换算期数写法。查询参数去首尾空白。名册中缺项、空值、空白或首尾带空白的字段不能用来确认或排除。只有一行同时匹配两项、ID 为正，且其他同名行至少有一项已知不符，才采用其 ID。否则保留待核实状态。已有独立核实的 ID 可直接使用。
- 旧快照可缺省期数。导入时仅在期数为文本时把它写入原有 profile 文档，缺省或 null 时省略，其他类型拒绝。只用已核实的资料，不从团体、在团状态、入库顺序或姓名推算。快照更新后以新记录为准。
- `./idolcut members find 姓名` 核实身份和主色，重名先消歧。有效配色直接复用。用户明确给出主辅色时用 `./idolcut color 成员ID --name 主色名 辅色名 --json`，单色省略辅色。只接受内置 24 色的唯一精确名称或别名，按顺序整体保存，拒绝近似匹配、编号、色值、重复和歧义。核对返回的 palette.ordered。不得猜色、直接改库或切换主播。
- 未指定时新增用 `./idolcut member 姓名或ID`，更改用 `./idolcut color 成员ID` 打开色卡。匹配失败或旧色无效时请用户明确色名或点选，取消保留旧值。切换用 `./idolcut use 成员ID`。
- `./idolcut profile` 核对当前成员，`./idolcut design list` 查看其他构思。成员素材按 ID 隔离，只沿用适用的明确偏好。无配置时根据素材设计，按成员模式制作。
- 仅点色时缺少图形工具，可在项目根目录运行 `sh "$SKILL_DIR/scripts/install" --palette`。色卡独立使用 GPUI 和 GPUI Kit，命令行查人及渲染无需打开窗口。

## 成员设置

从 `profile.creatives.live.portrait_template` 读取竖屏模板。对接题图区时用 `settings 成员ID update` 合并 `live.chapter_templates`，传入支持按内容换图的创意名称数组，保留原有名称。单条题图只在本条方案里。按[固定模板和按内容配图](editing.md#固定模板和按内容配图)核对场景与指纹。制作阶段不得自行更换模板或改动题图区登记。

- 用 `./idolcut settings 姓名或ID --json` 查看指定成员的 `profile`，无需切换成员。核对 `member_id`、`mode`、`account_uid`、`palette`、`preferences` 和 `creatives`。同名用 ID，直播和电台共用该成员的模式。
- 明确要求改模式时执行 `./idolcut settings 成员ID serial` 或 `./idolcut settings 成员ID direct`。未配置默认串行。只改模式就到此结束，不处理队列。指定任务要先看样片或只剪不投时遵守本次范围，不改长期设置。
- 模式和偏好保存在 `data/recordings.sqlite3` 的 `member_settings`。更新偏好用 `./idolcut settings 成员ID update --json`，由 Codex 从标准输入提供 JSON 合并补丁。仅填写有变更的 `live`、`radio`、`season` 字段，明确清除时才传 null。核对回读结果及未改动字段。封面记录资源路径，场景映射放在对应类型的 `scenes`。已绑定时更新合集会按该账号核实名称和编号，未绑定时在绑定时核实。确认记录保存在 `season_routes`，换绑前的记录不得用于新的投稿。见[合集规则](publishing.md#投稿前确认合集)。
- 旧版 `Config/member.json` 仅供首次迁移。后续不重建或双写该文件。用户要求不留备份时，先逐成员逐字段核对迁移结果，确认没有遗漏或冲突再移除旧配置并重新回读。账号绑定、配色和创意继续走各自命令。凭据只在本机配置。

## 关注主题

用 `./idolcut settings 成员ID keywords person 对方姓名或ID 昵称 别称 同音误识别 --json` 关联已核实的叫法，参数按需提供。按规则范围和对方成员 ID 合并，保留原有别名、语境和含义。重名用 ID 核实，删除指定人员用 `keywords remove person:对方ID`。文本命中仍需 Codex 结合声画判断是否指本人。

`./idolcut settings global keywords --json` 查全局规则，`./idolcut settings 成员ID keywords --json` 查该成员生效的全局和个人规则。两组叠加，成员规则只对该 ID 有效。仅在本机 `data/recordings.sqlite3` 的 `keyword_rules` 维护，勿复制到模板、场景或发布文案。

- 在 `keywords` 后加 `add 词一 词二` 新增，已有规则不覆盖。`remove 词一 词二` 仅删除指定范围的词。文字主题与人员同名时用 `remove term:主题` 指明文字主题。批量修改失败会整体回滚。
- 有特定语境时用 `./idolcut settings 成员ID keywords update --json`，全局用 `global` 替代 ID。标准输入传 JSON 数组，按主题完整替换对应规则，其余保留。先回读旧值，保留用户未要求更改的部分。检查结果和范围。

```json
[{"term":"活动延期","meaning":"关注已公布活动推迟的讨论，区分个人迟到。","aliases":["改期","往后挪"],"context":["活动","见面会"]}]
```

`meaning` 写清主体、关系、范围和容易混淆的情况。`term` 为主题名。`aliases` 供定位其他说法，`context` 非空时仅提示前后各 24 个归一化字符内含限定词的别名。主题名始终可提示。定位不到也要[结合语境判断](editing.md#逐条判断关注主题)。改词不会改模式或授权投稿。

## 1. 先区分本地资料和新项目

- 先检查目标项目的说明、命令、成员库和名册，不能假定有 IdolCut。已有可用名册就直接查人。已有开发项目包含离线名册时用 `./idolcut members init` 建库。随包项目没有内置名册，须先取得可信来源。已有库损坏、格式不同或身份不明时，先定位原因，保留原文件。
- 没有成员库但有项目快照，优先离线导入。仅在缺少数据且需要取得名册时才走在线路径。禁止联网时，连 GitHub 和 Cargo 依赖下载也要跳过，沿用可用的本地资料。
- 空目录里只有技能包时，Codex 自行完成下面的检查、构建、查人和核验。只有确认公开名册被 Cloudflare 拦截且本地没有可用名册时，才按第 4 节提示用户安装牙牙消息。无需用户复制应用缓存、提供直播平台登录信息、手填 ID 或自己编写工具。

## 2. 没有名册时优先查牙牙的 GitHub 源码

允许联网时，先在 [yk1z/yaya_msg](https://github.com/yk1z/yaya_msg) 默认分支搜索 `members.json`、`createSharedMemberDirectory` 和 `createDataSync`。核实当前数据源、请求方式、分组结构与校验规则。下列固定版本用于比对，文件改名则按符号搜索。此步只查阅源码，不运行仓库程序。

- [成员数据服务](https://github.com/yk1z/yaya_msg/blob/f1b067e8149cda9d00b189f4bad3bfdb2cddae90/src/main/services/member-data-service.js#L6-L38) 指向公开成员 JSON，并将成功结果保存在本机。
- [版本与数据同步](https://github.com/yk1z/yaya_msg/blob/f1b067e8149cda9d00b189f4bad3bfdb2cddae90/src/renderer/data-sync.js#L42-L73) 先读版本清单，随后取名册。有对应摘要时按原始字节核对版本。
- [前端名册处理](https://github.com/yk1z/yaya_msg/blob/f1b067e8149cda9d00b189f4bad3bfdb2cddae90/src/renderer/bootstrap-shared.js#L137-L205) 支持数组或按 `roomId`、`members`、`retired` 分组的对象。应用缓存的外层时间戳与原始响应有区别。

当前模板仅向 [公开版本清单](https://data.gnz.hk/data-version.json) 和 [公开名册](https://data.gnz.hk/members.json) 发出无凭据 HTTPS GET。不会携带用户姓名、直播 Token、B 站 Cookie 或本地缓存。GitHub 只供核对方法。若上游发生变化，在目标项目内检查和调整模板后再验证，勿将未核实的地址作为可信来源。

## 3. 在目标项目建库和查人

通过[项目初始化](project.md)完成构建的目录可直接执行下表中的命令，也可用 `./idolcut members` 替代 `.tools/bin/roster`。下方构建步骤仅供独立建库时使用。优先复用已有的同等命令。项目缺少建库能力时，使用技能内的 [Rust 模板](../templates/roster/Cargo.toml)。准备 Rust、Cargo 和本机 C 编译工具。在线取数还需要 curl。把 `SKILL_DIR` 设为本技能的绝对路径，在目标项目根目录执行。目标目录存在时先检查，不能覆盖现有代码。

```sh
(
    set -eu
    umask 077
    skill=$(cd "$SKILL_DIR" && pwd -P)
    for dir in .tmp .tmp/roster .tools .tools/bin; do
        [ ! -L "$dir" ] || exit 1
        mkdir -p "$dir"
    done
    link=.tools/snh48-live-cut
    if [ ! -e "$link" ] && [ ! -L "$link" ]; then
        ln -s "$skill" "$link"
    fi
    [ "$link" -ef "$skill" ] || exit 1
    export TMPDIR="$PWD/.tmp"
    cargo build --locked --offline --manifest-path "$skill/templates/roster/Cargo.toml" --target-dir .tmp/roster
    dst=.tools/bin/roster
    if [ -e "$dst" ] || [ -L "$dst" ]; then
        [ -f "$dst" ] && [ ! -L "$dst" ] && [ -x "$dst" ] && cmp -s .tmp/roster/debug/roster "$dst"
    else
        install -m 755 .tmp/roster/debug/roster "$dst"
    fi
)
```

保持技能目录可用，单独复制名册目录会缺少共享模块。已有链接指向其他技能或工具内容不同时先核实来源，不能覆盖。缺少构建依赖且允许联网时可去掉 `--offline` 取得锁定依赖。按下表选择初始化命令。在线路径用于本地无资料且已核实上游时。只展示与用户请求相关的结果。

| 已确认的来源 | 命令 |
| --- | --- |
| 项目已有 `live/resources/members.json` | `.tools/bin/roster init` |
| 可信的完整名册文件 | `.tools/bin/roster init --from 名册路径` |
| 没有本地资料，允许在线获取 | `.tools/bin/roster init --online` |
| 用户按第 4 节确认已加载，或主动选择本机缓存 | `.tools/bin/roster init --yaya-cache` |

- 程序仅为项目创建 `data/members.sqlite3`，不会把原始响应写入技能。`init` 遇到已有非空库直接复用，不覆盖、不联网。主动更新用下方的 `refresh`。支持原始名册或带 `updatedAt` 和 `data` 的项目快照。原始名册以导入时间记录，不能据此声称上游的更新时间。
- 检查记录总数和有 ID 的条数，用 `.tools/bin/roster find 姓名` 查目标成员。名册保留 ID、姓名、团体、队伍、在团状态和来源提供的期数。同名时加 `--team 队伍 --generation 期数`，按[成员与点色](#成员与点色)核实。独立名册工具不写颜色。
- 这是名册初始化和查询工具。仅要求初始化时到此结束。若用独立工具建库，完整项目就绪后再执行 `./idolcut db init` 补齐其余数据库。完整切片任务按[项目准备指南](project.md)使用随包工具。若需要清单和下载且项目缺少实现，由 Codex 按[接入指南](replay.md)直接查牙牙源码并补齐。

## 更新名册

随包项目由 Codex 在工作目录执行以下命令。已有可用库按姓名查人后点选应援色，不重复建库。仅查无此人时自动补查一次。先看有没有更新的可信快照，允许联网时按第 2 节核实名册来源。重名、缺少稳定 ID、数据库损坏分别处理，禁止靠刷新猜身份。

| 情况 | 项目命令 |
| --- | --- |
| 查本地，缺人时从新快照补查 | `./idolcut members find 姓名 --from 完整名册.json` |
| 已允许联网，缺人时更新一次再查 | `./idolcut members find 姓名 --online` |
| 用户主动要求更新项目名册 | `./idolcut members refresh --from 完整名册.json` 或获准后用 `./idolcut members refresh --online` |
| 用户主动指定使用已加载的牙牙缓存 | `./idolcut members refresh --yaya-cache` |

- 不带来源的 `find` 只查本地。命中后不访问任何外部来源。`refresh` 不带来源时只读项目的离线快照。已有库更新受阻则保留原库，不因缺一个成员要求用户安装牙牙消息。更新后仍无结果就说明无法确认，不扩大任务范围。
- 提交前校验格式、ID、时间和已有 ID 覆盖情况。旧快照、重复 ID、缺少旧 ID 或写入异常均停止，事务回滚。原始名册没有上游时间时记录导入时间。刷新只更新成员库，配色、创意、已处理场次和复核进度保持不变。按成员 ID 核实 `./idolcut profile`，新成员用 `./idolcut member 姓名` 打开 24 色色卡点选。
- `./idolcut members import 完整快照.json` 可离线建库或更新。只有逐个确认确实应移除的 ID 后才附加 `--allow-removed ID,ID`，实际缺失集合必须完全相同。`./idolcut members sync` 仅在用户明确选择时读取本机缓存，缓存不存在时沿用本地名册或内置快照。查回放时若尚未建库，有内置快照的项目只在内存中解析。
- 旧版模板项目若没有上述命令，按[升级已有项目](project.md#升级已有项目)更新名册工具并重新构建，保留本机回放实现。

## 4. 只有 Skill 且 Cloudflare 拦截公开名册

当目标项目没有可用成员库或离线快照，且成员 JSON 请求出现明确的 Cloudflare 拦截页、验证页或用户已确认被其拦截时，主动给出安装指引和下载链接。

> Cloudflare 拦截了公开成员名册。请从[牙牙消息发布页](https://github.com/yk1z/yaya_msg/releases/latest)选择适合你系统的安装包，安装并打开。已安装的话直接打开即可。等成员列表显示后回复“已加载”，我会从本机缓存里只提取成员名册，在当前项目建库。无需发来任何文件或登录信息。

首次配置时把上述提示并入同一条配置消息，用户可以在普通设置回复中一并说明“已加载”。等待期间继续不依赖名册的准备。

1. 给出这次引导后保留原任务的成员、日期和进度，等待用户确认列表可见。不要代替用户安装。若用户已明确选择导入且列表已加载，直接继续。仅安装完成不代表名册可用。
2. 在能访问该客户端缓存的本机项目根目录运行 `.tools/bin/roster init --yaya-cache`。Windows 使用对应的 `.exe`。按[牙牙的存储路径规则](https://github.com/yk1z/yaya_msg/blob/main/src/common/storage-paths.js#L51-L63)自动定位本机运行缓存，跳过名册以外的条目。不得打印、复制、上传整份缓存或将其放入技能包。此命令不联网。
3. 回读条数并执行 `.tools/bin/roster find 姓名`。核实身份后恢复原任务，后续直接使用项目数据库，不再要求打开客户端。“已加载”仅表示继续初始化，不授权投稿。
4. 客户端也可能无法取得名册。若缓存尚未写入，先核实列表是否显示，加载完成后再读一次。若客户端仍被拦截、当前环境无法读取本机缓存或用户不愿安装，改用可信完整名册 JSON 或稍后重试。不要反复催促安装。

## 5. 其他异常

出现 HTTP 403、验证页面、无效 JSON、摘要不一致或异常数据时，不将它写入数据库，不绕过访问限制，不把失败当成没有该成员或没有直播。若仅版本清单不可用而公开名册正常，模板会明确提示缺少摘要核验，仍校验名册结构。摘要仅用于上游名册完整性，直播查重仍使用成员 ID 与直播 ID。

单独的 HTTP 403、超时、某位成员查不到、数据校验失败或仅版本清单不可用，都不足以判断成员名册被 Cloudflare 拦截。此时按实际原因排查，优先复用可信完整快照，继续不依赖成员身份的准备工作。
