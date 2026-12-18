# IdolCut 工作目录

**简体中文** · [English](README.en.md) · [免责声明](#免责声明)

由 snh48-live-cut 在用户项目生成。日常直接告诉 Codex 成员与日期。下列操作由 Codex 按需执行。运行环境需要 POSIX shell、支持 Rust 2024 和 let chains 的工具链、Cargo、C 编译器和 Python 3。联网准备还需 curl。所有命令从本目录执行。

> [!IMPORTANT]
> Skill 不直接提供直播或电台回放文件、播放链接、直播平台的清单查询、鉴权或下载实现。新模板的 `list` 和 `download` 只提示尚未接入。Codex 会优先复用本项目已有工具，缺少时按授权在这里补齐并测试。只剪本地原片可跳过在线回放配置。只做本地导出也可跳过 B 站登录。

## 特别感谢

感谢 **[biliup](https://github.com/biliup/biliup)** 的作者、维护者和贡献者。IdolCut 使用其登录与合集管理工具，定制上传器沿用了其封面上传、视频分片和网页投稿实现。来源说明和原 MIT 许可证保存在工作目录的 `uploader/` 下。

也感谢 [yaya_msg](https://github.com/yk1z/yaya_msg) 带来的启发。

## 安装后的首次配置

> **给 Agent 的提醒**　安装时先完成 Git 忽略检查，已有项目用技能脚本 `init_project.py --protect-git`，已跟踪的本地资料需先核查。安装结束后立即运行 `./idolcut setup`，按下方两步把缺项一次告知用户，并提供本目录中 [首次配置.command](首次配置.command) 的可点击链接。用户回复后保存并复查设置。已配置的项目不再询问，用户要求暂缓时保留进度。请勿在聊天中索要凭据或二维码。

Codex 准备好工作目录后，会合并提示所有待填项。请在自己的终端运行 `./首次配置.command`，依次隐藏输入直播 Token 并按提示扫码登录 B 站。已有非空文件自动跳过，直接回车可暂缓。只补一项可加 `--token-only` 或 `--bili-only`。凭据只留在本机，不要发到对话里。

再一次回复成员姓名与应援色（可多位）、版权（自制或转载，转载附来源）、创作声明（含 AI 生成内容或无需标注）。Codex 会核对成员和配色、保存投稿设置并离线检查。通常无需准备合集或指定风格。配置后直接说成员和时间范围即可，每一条投稿前仍需复核。

## Codex 准备与检查

- `./idolcut --help` 查看可用命令。按技能的名册指南运行 `./idolcut members init`，可从本地快照、公开名册或用户选择的本机缓存初始化。已有成员库优先复用。获准联网且核实来源后可用 `./idolcut members find 姓名 --online`，仅查无此人时更新一次再查。已有可信新快照用 `./idolcut members refresh --from 完整名册.json`。按姓名查人，确认后 `./idolcut member 姓名 '#RRGGBB'`，用 `./idolcut profile` 回读。可选的专属偏好按成员 ID 写入项目 `Config/member.json`。
- 若需联网回放，由 Codex 按技能的 `references/replay.md` 在本项目补齐清单与下载。用户在本机将自己的直播获取凭据写入 `Config/livetoken.config`，设为仅本人可读写，不粘贴到对话。仅用本地素材时，把已确定归属的文件放在 `Source/`，用 `./idolcut register 直播ID 文件名 视频或电台 带时区的开播时间` 登记。原有文件保留。
- 完整配置时提前准备媒体工具。默认使用 `.tmp/venv/bin/python3`，也可将 `IDOLCUT_PYTHON` 设为含 NumPy、sherpa-onnx 和 Pillow 的 Python 绝对路径。FFmpeg 需支持 ffprobe、libx264 与 AAC。必要时将 `IDOLCUT_FONT` 设为中文字体路径。模型和词表位于 `.tmp/model.int8.onnx` 与 `.tmp/tokens.txt`。
- `./idolcut db init` 离线补齐配色、创意、录播进度库。有真实名册时同时初始化成员库。重复执行保留原有记录。
- `./idolcut setup` 检查本机文件、当前成员、颜色和默认投稿设置。可用 `python3 -B submit.py --check-config` 单独离线检查投稿配置。只做某一步时按需检查。该命令无法验证登录是否有效。

## 逐条制作

用 `./idolcut queue` 恢复进度，`./idolcut analyze 直播ID` 生成带时间码的转录。结合音画核对，按技能要求自主选段。方案保存在本批临时目录，形如

```json
{"member_id":"7","live_id":"123","clips":[{"title":"短标题","parts":[[12,18],[22,26]],"cover_at":13.5,"lines":[[12,15,"第一句"],[22,24,"第二句"]]},{"title":"另一条","parts":[[32,36]],"lines":[[32,35,"第三句"]]}]}
```

两个 ID 均为十进制字符串。剪点、字幕和直播封面取帧均用原片秒数。直播保留左侧人物画面，电台波形取自所选音频。分析后 `./idolcut job 直播ID review`，用 `./idolcut render --next 方案.json` 仅做一条。用 `./idolcut cut 直播ID show` 核对版本，复核前预览 `python3 -B submit.py 成片包目录 --recording Source/文件名 --kind 直播或电台`。只在用户明确通过当前版本且任务包含发布时执行 `./idolcut cut 直播ID publish 版本号`。

## 成员创意

由 Astra 6.3 根据成员、当场内容和应援色直接创作，不必先选模板。随包画面可替换。用户指定的偏好存在本项目 `Config/member.json` 对应成员 ID 的 `live` 或 `radio` 对象里。全部可选，只写 `style` 一句创意方向也可以。文字只供创作参考，需把构思真正画进正片和封面。

项目的 `data/designs.sqlite3` 记录可复用的创意。先用 `./idolcut profile` 核对成员及两类默认创意，`./idolcut design list` 查看当前成员的全部创意。建库时若该成员此类型还没有创意，自动将 `Config/member.json` 中已有的 `style` 作为第一项。之后改动配置不会覆盖库中的创意，用户明确指定的偏好优先。

- 经复核可复用后，用 `./idolcut design save live '创意名' '构思说明'` 保存。电台改用 `radio`。同类型首项自动成为默认，同名保存更新说明，其他创意另取名。
- `./idolcut design use radio '创意名'` 将已保存的电台创意设为默认。仅在用户希望后续沿用时切换。单条用 `clip.art.creative_name` 指定已在源码注册的设计，不改变数据库默认项。
- 编码时 `meta["creative"]` 只含对应成员和类型的默认创意名称与说明，缺项时为 `null`。不从数据库加载脚本和路径。未指定单条设计时优先使用已注册的默认创意，找不到时会提示并回退到该成员该类型的基础实现。明确指定的创意缺少实现时停止渲染并补齐。

在项目 `render.py` 中按 `(成员ID字符串, "live" 或 "radio", 创意名)` 向 `PAINTERS` 注册本地绘制函数。原有二元键可作为该成员此类型的基础实现。保留其他成员的实现。函数 `paint(meta, clip, *, frame, total, text, peaks, photo)` 返回 1920 × 1080 的 Pillow 图像。可按创意完全重绘。未注册时使用基础画面。

- `meta["design"]` 仅含当前成员和节目类型的偏好，`meta["color"]["main"]` 是应援色。`clip` 中可加仅用于本条的 `art` 数据。配置和方案不加载外部代码。
- `frame=None` 绘制封面，`text` 为短标题。直播的 `photo` 为所选原片帧，`cover_at` 可指定取帧秒数。
- 正片的 `frame` 从 0 开始，`total` 是成片总帧数，`text` 是已对齐剪点的当前字幕。竖屏直播为左侧 608 像素预留人物区，编码时叠加原片。电台的 `peaks` 是实际选段音频的波形数据。字幕、场景和波形的画法由绘制函数决定。

## 投稿与合集

账号和合集工具使用 [biliup v1.3.8](https://github.com/biliup/biliup/releases/tag/v1.3.8)。需要真实投稿时核对 `biliup.json` 中的版权、来源和创作声明，示例中的版权和声明未填不能提交。网页投稿代码随项目保存在 `uploader/`。缺少专用上传器时先用 `sh uploader/build.sh --offline` 构建。只有缺通用依赖且获准联网才去掉 `--offline`，无需获取 biliup 源码。登录失效后 macOS 可在本机运行 `./B站登录.command` 扫码。其他 POSIX 系统在权限为 700 的本机账号目录中运行项目的 `.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" login`，凭据权限为 600，退出后清理此次二维码。以下命令仅在需要投稿或管理合集且授权范围允许时执行。

```sh
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" list --max-pages 1
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season list
.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season sections 合集ID
```

确认目标小节和稿件且尚未加入后，在授权范围内执行 `.tools/biliup --user-cookie "$HOME/.config/IdolCut/cookies.json" season add 小节ID --vid BV号`，再回读验证。未找到合集时按技能首次单独投稿与提醒规则处理。用 `python3 check_zone.py BV号` 回查分区。发生不确定的提交结果时先对账。已核验才记 `./idolcut cut 直播ID verified BV号`。每条独立复核。仅清理本批已核实可清理的文件，保留数据库、用户原件、共享工具与模型。

## 许可证

本工作目录中来自 snh48-live-cut 的原创代码和模板采用 MIT 许可证，见 `LICENSE.snh48-live-cut`。biliup 的原始版权和许可声明保存在 `uploader/biliup-LICENSE`。这些许可仅适用于对应的代码和模板，不涉及你的其他文件或媒体素材。

## 免责声明

IdolCut 是独立项目。提及平台、团体或成员仅为说明工具的用途，不代表官方合作、授权或背书。

- **素材与隐私**　项目不授予任何录播、音乐或图片的使用权。请分别确认你有权获取、剪辑和发布所用素材，遵守平台规则，尊重出镜者及第三方的隐私。请勿绕过访问限制。
- **内容与投稿**　自动转录可能出错，片段也可能脱离原意。请在批准投稿前对照原片核实上下文、字幕、标题、封面、素材来源和 AI 声明。你决定是否发布，并对所发布的内容负责。
- **账号与文件**　请妥善保管 Token、Cookie 和登录二维码，勿将其发到聊天或提交到仓库。整批核验后，完整流程会清理本批下载的原片和生成的文件。请提前备份重要素材，或明确要求保留成片。
- **服务与结果**　工具按现状提供。第三方服务、接口和审核规则可能变化，无法保证回放始终可用、投稿成功或审核通过。提交结果不明时，请先核对创作中心，避免重复投稿。
