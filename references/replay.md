# 在目标项目复刻 IdolCut 的回放获取能力

由 Codex 执行。完整首次配置时提前补齐查清单和下载能力。未做完整配置的项目在需要时补齐。已有可用代码直接复用。仅剪本地文件不触发这一步。只有某个环节缺失时只补该环节。初始化时可在项目内同时编写两项能力，实际查询、下载仍分别遵守用户范围。

## 先直接从牙牙源码确定 URL

1. 在 [yk1z/yaya_msg](https://github.com/yk1z/yaya_msg) 当前默认分支记下实查提交。从下方两个回放功能的调用处开始，跟踪它们导入的函数、进程间调用和公共请求封装，找到清单与单场详情各自的服务地址。分别核实地址拼接、请求头生成、凭据输入、参数类型、成功判据和错误处理，不假设两者共用同一套请求头。若文件改名或迁移，根据导入和调用关系查找现行实现。行号仅供对照[参考版本](https://github.com/yk1z/yaya_msg/tree/f1b067e8149cda9d00b189f4bad3bfdb2cddae90)。
2. 对照[回放目录](https://github.com/yk1z/yaya_msg/blob/main/src/renderer/media-catalog-feature.mjs#L693-L728)核实选择成员、指定回放、第一页与翻页的实际调用。对照[单场回放](https://github.com/yk1z/yaya_msg/blob/main/src/renderer/replay-download-feature.js#L52-L98)确认如何从该场详情取得媒体 URL。只跟目标直播平台的分支，排除其他业务。可参考[只读重试](https://github.com/yk1z/yaya_msg/blob/main/src/main/services/live-read-request.js)。
3. 源码能确定请求地址和媒体地址的读取方法。每场实际的播放 URL 要在下载该场时动态取得。清单里只有元数据时完全正常，不从封面地址推算播放地址，不用固定的媒体 URL。阅读 GitHub 不需要安装或运行客户端，不向 GitHub 传凭据。不能联网时仅复用经核实的本地源码，不猜地址、不把无法查询说成没有回放。
4. 用 Rust 在目标项目实现。包内模板的入口为 `live/src/replay.rs` 的 `run(root, args)`。保留 `pub(crate) use crate::media::Live;`，沿用共享的文件命名、`media::inspect`、`media::verify_playlist`、`profile` 和 `recordings`。按需在项目同级新增 `download.rs`，在 `main.rs` 注册模块并配置 `TOKEN` 和 `MEDIA_TAG`。写入媒体注释和校验必须使用同一前缀。保留原有项目工具和资料。只在完成并通过测试后移除 `IDOLCUT_REPLAY_NOT_CONFIGURED` 标记与临时的未使用警告抑制。禁止把找到的请求地址、请求字段、鉴权代码、实际响应或下载实现写回 Skill。

## 保持与现有项目一致

在项目 `live/src/main.rs` 将 `LOOKUP` 设为 `Some(replay::lookup)`。按[查询接口](../templates/project/live/src/query.rs)的 `Lookup` 类型在 `replay.rs` 提供只读清单，错误分类只返回固定代码。共享入口以 `members::readonly` 查成员，处理日期、JSON 和退出码。`run` 中调用 `query::run` 解析范围，项目取得完整有序清单后调用 `query::record` 登记并传入按需保存的回调。回调返回本次是否新下载和可选的校验记录。接受可选成员及 `--date YYYY-MM-DD|today|yesterday`，默认当前成员、北京时间昨天。只输出一个 JSON，ID 用字符串。完整结果退出 0，`has_live` 表示视频，`has_radio` 表示电台，`has_replay` 表示任一种，附 `date`、`member_id`、`counts`、`items`。歧义或参数错误退出 2，请求或分页不完整退出 3，三个判断均为 null。只查列表，禁止获取媒体详情、写入数据库、切换成员或输出凭据。

- `./idolcut list YYYY-MM-DD 姓名或ID [--to YYYY-MM-DD] [--live-id 直播ID]` 只查清单。`./idolcut download` 使用同样的参数和筛选逻辑。用 `profile::resolve` 查询成员，以稳定 ID 匹配，重名先消歧。先验证日期顺序。按北京时间的开播时间包含首尾日，兼容秒与毫秒时间戳，默认同时统计视频和电台。
- 清单按成员逐页取得，核对返回结构、成员身份、类型、时间与翻页终止条件。三个入口共用清单校验。仅在有明确结束证据时停止。即使整页早于下界，仍须跟随有效游标，避免遗漏乱序场次。游标循环、缺字段、鉴权错误、分页失败均返回错误，不能用残缺结果下载。ID 和游标保留精度，用整数或十进制字符串，不经浮点。去重后按开播时间、直播 ID 排序。先按北京时间每天从 01 给视频和电台一起编号，再筛指定场次。输出 `Source/队名_YYYYMMDD_姓名_序号.mp4`，用 `component` 检查队名和姓名。
- 完整清单才交给 `query::record`。它统一调用 `recordings::open → remember → refresh`，分别输出下载状态和剪辑状态。以成员 ID 和直播 ID 核对，已有同一直播 ID 但成员冲突时停止。不要用文件摘要或媒体 URL 去重。成功的空结果报告两类零场，无需新增任务。
- 只有下载命令、已选中且 `needs_download` 为真时才读详情。有效原片、已完成、跳过、待复核或处理中均不请求详情。先核对返回的场次和成员，再使用该次媒体地址。凭据路径取工作项目的 `TOKEN` 常量，默认 `Config/livetoken.config`，用 `configure::credential` 校验，仅发往核实过的服务，不转发给媒体服务器，不打印凭据、签名 URL 或完整响应。禁止把令牌放在命令行或日志中。下载只处理授权范围内的回放。
- 用 FFmpeg 封装到同目录唯一临时 MP4，按 `MEDIA_TAG` 前缀写入注释，默认 `comment=live:直播ID`。不得覆盖已有文件。按场次类型验证媒体流。电台需音轨，视频还需非封面视频流。检查缺片警告、`media::inspect` 的归属、媒体流、时长和全程解码。与清单差异超过 2 秒时，仅允许以已结束、逐片时长完整的直接媒体清单复核。容差为分片总时长的 0.05%，下限 0.5 秒、上限 4 秒。通过复核才在 `verified_media` 存字节数、实际时长、清单时长和分片数。无法核实则失败。无覆盖地原子落盘，重新 `refresh` 确认成功。失败清理本次临时文件并 `mark` 失败，保留原记录、已有文件和剪辑状态。

- 由 `query::record` 统一处理状态、复核记录和 `ledger::produced` 所有权登记。回调只在本次确实下载并落盘后返回新下载标志。复用、手工登记、校验失败或同名冲突均不登记为新文件。失败时保留原件并说明，不补删来源不明的素材。

## 在目标项目验收

抽出可注入的请求函数，用离线 Rust 测试验证跨日、重名、混合类型、翻页去重、重复游标、大整数、只查清单、每日序号、空结果与失败区分。统计调用次数，验证指定单场仅对缺少的那场读详情，身份冲突、已处理、原片有效时都不会重复下载。生成本地音视频或回环 HLS 测试成功与缺片、时长不符、同名文件冲突、失败恢复。跑 `cargo test --locked --offline --manifest-path live/Cargo.toml` 和项目入口。只查清单时不以验收为由下载真实媒体。首次真实任务按原范围继续，区分离线测试和在线验证。
