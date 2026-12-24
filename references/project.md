# 只有技能时的项目准备

这些操作由 Codex 执行。技能名和目录均保留 `snh48-live-cut`。无需另找配套项目。先按用户任务选择阶段，禁止联网时不能下载依赖、访问 GitHub 或调用在线服务。只问流程或只要检查时不要落盘。

## 安装后配置

完整安装结束后立即执行，目标是让用户只打开一次本机窗口、回复一次普通设置。手动拉取用户发起首次配置时从这里开始。只安装文件、单独查清单、只剪本地文件等明确要求优先，按下文单项准备。安装和配置不授权查询真实场次、下载原片、建合集或投稿。

### 先由 Codex 准备

1. 进入独立工作目录，复用现有项目。未指定时选当前可写的工作目录，若正处于技能仓库则使用独立目录如 `~/IdolCut` 并告知位置。`SKILL_DIR` 指本技能的实际安装目录。检查工具链、已有项目、现有名册和已提供的非敏感设置，不输出账号文件内容。已有项目先运行 `sh "$SKILL_DIR/scripts/install" --protect-git`，只补本地资料的忽略规则。新项目在展开模板前自动执行同一检查。
2. 空项目和含 `.idolcut-project` 的既有项目执行下方命令。默认使用本机缓存，获准下载依赖时加 `--online`，可用 `--bili-archive 本机官方包路径` 指定缓存包。脚本会按需[升级已有项目](#升级已有项目)、构建 Rust 工具、初始化数据库、准备 B 站登录工具。升级出现冲突时先合并再继续。独立维护的项目按现有入口检查和补缺。

```sh
sh "$SKILL_DIR/scripts/install" --onboard
```

3. 按[名册指南](roster.md)准备成员库。完整配置包含联网取材能力，获准后按[回放接入指南](replay.md)在用户项目补齐清单、下载和对应证明。按第 2、3 节准备媒体环境和上传器。缺网络或工具时明确记录待补项，不要求用户查接口、建库、写 JSON 或逐个确认技术选项。
4. 运行 `./idolcut setup`。它会离线检查当前成员、应援色、凭据文件、工具及投稿配置。非零退出时区分正常待填项、工具缺失和运行错误。结合用户已经给出的信息及本地配置整理**一条**提示，先把能自动修复的缺项解决。已有成员未选中时先按任务核对，不能因此重复索取全部资料。

### 一次告诉用户需要做什么

下面是全新项目示例。删除已完成、已说明或与当前范围无关的内容。若没有缺项，直接给出结果。

> 请在本机打开工作目录里的「Setup.command」，隐藏输入自己的直播 Token，再按提示扫码登录 B 站（`y` 单个，`m` 多个）。已有非空凭据会跳过，暂不配置可回车。请勿发送 Token、Cookie 或二维码。
>
> 请一次说明成员姓名，可多位。想整场直发可指明成员。指定每位成员使用哪个 B 站账号，确认版权（自制或转载）、实际转载来源和创作声明（含 AI 生成内容或无需标注）。在本机色卡里点选应援色。暂不确定的项目可以稍后补。投稿前会核对分区和合集。
>
> 示例回复为“本机已完成，示例甲用第一个账号，示例乙用第二个账号。自制，含 AI 生成内容。” 多账号时先展示本机账号列表，按明确指认绑定，禁止根据扫码顺序猜测。

- 提供用户本机的可点击文件链接和终端运行方式 `./Setup.command`。只缺一项可用 `--token-only` 或 `--bili-only`。不要在 Codex 的工具终端代填或代扫码。登录工具未就绪时先解决，若受限则先保存可完成项。登录脚本不替换已有非空文件。仅在明确失效或用户主动更换时，提示在本机更新对应配置，B 站可用 `BilibiliLogin.command` 重新扫码。
- 只有本地无名册且公开名册被 Cloudflare 拦截时，把[缓存导入引导](roster.md)合并到同一条消息，用户可在同一回复中附“已加载”。不要求提前建合集、指定模板、提供日期或查账号编号。无需让用户再发一句“继续”。

### 一次保存并回读

1. 用 `./idolcut members find 姓名` 核实身份和主色，缺人时按[更新名册](roster.md#更新名册)补查一次。按[成员与点色](roster.md#成员与点色)精确匹配用户指定的色名或打开色卡点选。用 `./idolcut use 成员ID` 切换。用 `./idolcut account list` 列出 UID，按明确对应关系执行 `./idolcut account bind 成员ID UID`，用 [成员设置](roster.md#成员设置) 按 ID 回读每位成员的模式、完整色序和账号，最后核对任务成员。未绑定可以先剪，不能投稿。

2. 将用户确认的选项写入项目 `biliup.json`，保留无关设置。`copyright` 按实际填写“自制”或“转载”，自制时 `source` 留空，转载须填写真实来源。`statement` 按实际填写“含AI生成内容”或“无需标注”。未确认的版权或声明保留待填。分区、类别、可见性和必带标签由 [Rust 投稿模块](../templates/project/live/src/posting.rs) 处理，不向模板或工作配置添加固定参数。旧配置存在冲突或启用「仅自己可见」时，按[投稿说明](publishing.md)保留原设置并停止投稿。账号及合集在实际投稿任务时回读。
3. 执行 `./idolcut submit --check-config` 和 `./idolcut setup` 核对保存结果，不输出凭据。汇总已就绪、待补项和未在线验证项。文件存在只能确认已保存，凭据有效性在用户实际授权的任务里验证。没有任务时到此结束，有剪辑任务则按原范围继续。以后仅补确实缺失、失效或变动的事项，不重复整套配置。默认逐条复核。用户指定模式时执行 `./idolcut settings 姓名或ID serial` 或 `direct`，回读模式与成员身份。

## 1. 检查和初始化

在用户选定的工作目录执行，`SKILL_DIR` 是包含本技能 `SKILL.md` 的真实绝对路径。支持项目安装和个人安装，不在技能目录建项目。检查入口、源码与数据。已有 IdolCut 优先复用，缺个别文件时按需集成对应模板。只需名册时可单独用[成员指南](roster.md)。空项目按以下方式准备。

```sh
sh "$SKILL_DIR/scripts/install" --build
./idolcut --help
```

默认离线。缺少 Cargo 缓存且获准下载依赖时对第一条命令增加 `--online`。在空项目不带参数运行只展开文件。已有项目按下文判断是否需要升级。仅安装文件用 `--files-only`，检测到需要替换旧文件时保持原版本。使用 Rust 1.100.1、Cargo、POSIX shell、C 编译器和 tar，在线准备另需 curl。CLI 独立构建。点色工具使用 GPUI 0.3.0 和 [GPUI Kit](https://github.com/longbridge/gpui-kit) 1.0.0，缺失时用 `--palette` 构建。首次安装遇到现有实现先核实，保留原文件。

安装器保留已有 `.gitignore` 内容，补上 Config、Designs、data、Source、Export、.tmp、.tools、biliup.json 和 live/resources 的本地规则。Git 工作区内用 `git check-ignore` 与 `git ls-files` 核实待创建路径及已有文件。发现已跟踪的本地资料时，说明风险，暂停相关写入。不得擅自取消跟踪或改历史。只有处理完成且复查通过才继续配置。凭据若曾公开，应由持有人更换。

- 保留技能安装目录。项目用 `.tools/snh48-live-cut` 链接引用技能里的 Rust 剪辑、状态和渲染模块，工作流和转录均由 Rust 实现。项目入口按源码变更重编 Rust。安装目录移动后从新位置执行下方升级命令。
- 随包准备项目入口、名册工具、成员选择和配色、素材登记、状态库、转录程序、直播与电台通用渲染器、逐条复核、整场直发和恢复、B 站脚本与配置示例。命令和方案见[生成项目的使用说明](../templates/project/README.md)。用户的专属设计、名册、模型、账号、凭据和实际配置只留在本机。
- 按[名册指南](roster.md)建库并核实成员。完整配置或任务需要查清单或下载时，先检查相应入口是否已实现。发现 `IDOLCUT_REPLAY_NOT_CONFIGURED` 或缺少实现时，按[回放接入指南](replay.md)查牙牙 GitHub 中的 URL 和请求实现，在本项目编写两个 Rust 命令并提供形式化证明。不要让用户提供接口、源码、原项目、直播 ID 或另装下载器。仅本地制作无需建立联网获取能力。
- `./idolcut setup` 做全量诊断。只做一项时用 `./idolcut setup --for local --json` 检查本地剪辑，或将 local 换为 replay、transcribe、publish、season。按 `readiness` 和 `missing` 补当前任务所需条件。只查清单无需投稿登录及转录模型，没有可处理的回放时在清单结论处结束。
- 添加成员和点色后，用 `./idolcut use 成员ID` 选中本次主播。[独立观看](viewing.md)可直接指定成员，不要求切换。开发者可查阅[形式化证明与边界](verification.md)。

### 本地数据库

默认由 Codex 建库，用户无需运行 SQL。仅解压或仅展开文件不会建库。构建完成后初始化脚本调用 `./idolcut db init`，离线准备项目的 `data/`。已有项目直接运行此命令即可。重复运行保留原有数据和默认创意，报错时检查具体库，不删除重建。

| 文件 | 建立时机和用途 |
| --- | --- |
| `support_colors.sqlite3` | 构建后创建。按成员 ID 保存应援色 |
| `designs.sqlite3` | 构建后创建。按成员、类型和名称保存创意及默认选择，按成员保存竖屏模板名称和校准指纹。升级与清理须保留 |
| `recordings.sqlite3` | 构建后创建。保留成员模式、制作偏好、合集参考、账号绑定、素材状态、去重和复核进度 |
| `members.sqlite3` | 有有效名册时创建。没有名册则显示待导入，按[名册指南](roster.md)获取，不能据此报告成员不存在 |

优先用项目的 `./idolcut members init` 加对应来源参数。成功后自动再检查各库。若独立使用 `roster` 取得名册，回到完整项目后执行 `./idolcut db init`。已有版本缺少 `db init` 或 `design` 时，由 Codex 对照随包项目整合 `designs.rs`、成员资料、初始化、CLI 和渲染入口，保留本地回放实现、已注册画面和用户数据。数据库准备不依赖直播凭据或 B 站登录。

## 共享代码和项目适配

命令入口、成员设置、状态机与媒体校验在技能的 [Rust 模块](../templates/project/live/src/common.rs) 中维护。独立名册工具和主程序共用[名册实现](../templates/roster/src/lib.rs)及色卡，判断规则与 Verus 契约见[领域函数](../scripts/domain/mod.rs)。通用变更直接改技能源文件，工作目录按引用重编。不要在项目里再复制一份通用模块、建表语句或使用手册。

安装器在 `live/src/` 只展开[接入入口](../templates/project/live/src/main.rs)和[未接入的回放模板](../templates/project/live/src/replay.rs)。保留入口对 `reply.rs` 和 `common.rs` 的引用。项目按需接入[回放与下载](replay.md)、专用命令 `extension`、场景和离线名册。`BUNDLED` 可引用项目自己的精简快照，保持 `None` 则从项目已有数据库或指定来源建库。真实资料只留在工作目录。

升级旧项目时先检查本地修改。将旧入口中的回放、专用模块和路径设置合入新入口。旧 `members.rs`、`media.rs`、`setup.rs` 的未修改副本由安装器按摘要撤下，有改动时先核实并迁移定制，不能直接覆盖。不要把已失效的旧模块声明带回新入口。

## 升级已有项目

有已锁定的旧版成片时，升级前保留制作时的 `./idolcut --version` 输出中的 `build`，供[原版复核](publishing.md#中断恢复)重算旧格式摘要。升级不改变单次许可的状态。禁止将重建程序当作撤销旧尝试的依据。

`./idolcut --version` 报告技能版本与构建摘要。升级命令可加 `--json` 读取变更清单和待合并项。发生中断时再次执行升级。若提示 `inspect_rollback`，保留 `.tmp/rollback` 及手动修改，对比前后摘要，先妥善合并再恢复。日常启动和升级均以源码内容识别变化，构建摘要仅用于判断是否重编。`./idolcut setup --json` 返回本地依赖检查和待补项，不验证远程登录状态。

从 Git 或 ZIP 更新技能后，Codex 在当前工作项目根目录执行 `sh "$SKILL_DIR/scripts/install" --build`。`--upgrade` 是同一命令。`--onboard` 也包含升级。已有 `.idolcut-project` 的项目再次直接运行脚本时会自动处理模板变化。仅检查、只准备媒体或登录工具、只补 Git 忽略规则时不升级。解压本身不会运行任何命令。无项目标记的独立实现沿用自己的入口，逐项比对缺少的功能，不补造标记。

1. 先记录当前成员、账号绑定和待办进度，能运行时查 `./idolcut queue`。不要向聊天或日志输出凭据。安装器按 `.tools/templates.json` 中的原版文件摘要比对。没有记录的旧版按[历史模板摘要](history.json)识别。只自动替换未改过的通用文件，撤下内容与旧模板完全一致的独立副本。已有配置、回放实现、成员设计、素材和账号保留。改过的说明文档保留，必要时把新用法合并进去。
2. 遇到双方都改过的代码或来源不明的实现，脚本先停下，在 `.tmp/merge…/` 放入对应的新版文件。由 Codex 保留原件并比对差异，在项目中合并。保留本地回放模块、导入、依赖及专属功能，接入新版共享模块和命令。若旧副本有定制，先把功能迁入现有入口，再把原件移到不会执行的备份位置。旧渲染脚本中的成员画面由 Codex 移植到 `Designs/scenes.rs`，用同一素材核对画面、声音和封面。脚本不会自动转换设计。
3. 只对已完成合并的在用文件逐项传 `--merged`，例如 `sh "$SKILL_DIR/scripts/install" --build --merged live/src/main.rs`。有多项时重复该选项。旧副本移出后无需标记。安装器重新构建主程序和名册工具，升级涉及通用文件且已安装上传器时一并重建和预览。已有点色和语音工具在对应源代码更新后分别用 `--palette` 与 `--media` 重新编译。它会检查逐条渲染、账号及本地导出入口，运行 `./idolcut db init` 补齐数据库。成功后记录新版原始摘要，保留合并后的本地差异。升级编译或检查失败会还原本轮自动替换的程序文件、工具和技能链接。手工合并、技能安装目录和已执行的数据库迁移不在还原范围内。
4. 升级会停用已识别的旧投稿工具和对应构建目录中的旧入口，在 .tools/retired 保留不可执行的原件。无法识别或含链接时停止，先核对来源并保留本地修改。只展开文件不能替代升级。升级完成后用 `./idolcut setup`、`./idolcut submit --check-config` 和 `./idolcut queue` 核对原有设置和待办。旧版单账号按[账号规则](publishing.md)处理，缺项单独说明，保留未完成的复核及回执。核对本地回放接入与成员设计依赖。升级不自动登录、投稿或清理历史素材。

## 2. 准备转录与制作环境

本机渲染用 Rust 和 resvg，需 ffmpeg、ffprobe、中文字体及 H.264、AAC 编码支持。可用 `IDOLCUT_FONT` 指定中文字体文件。只做本地渲染可跳过转录环境和模型。需要转录时先复用已验证的环境和模型。新环境在允许获取依赖时执行下面的命令。无联网权限则去掉 `--online`，只检查本机资源。

```sh
sh "$SKILL_DIR/scripts/install" --media --online
```

长期资源放在 `.tools/`。`--media` 检查 FFmpeg、ffprobe、本机模型和已校验的原生库，构建独立的 Rust 识别工具。按 [SenseVoice 官方说明](https://k2-fsa.github.io/sherpa/onnx/sense-voice/pretrained.html)取得配套量化模型和词表，按[校验实现](../scripts/model.rs)核验压缩包及提取的模型与词表。复用和转录前也核验文件，异常时停止，不自动覆盖。检查通过后用第一场转录验证模型。基础布局和编码由技能内的 Rust 渲染器与 FFmpeg 完成。按素材创作[独立的成员画面和封面](../templates/project/README.md#成员创意)，不预设成员风格。

升级[混合理解](viewing.md#直播与电台混合理解)时，已有本地模型与库可离线运行 `sh "$SKILL_DIR/scripts/install" --media`。新版识别程序把同一批 PCM 同时用于转录和声音测量。已有同源完整转录从 `watch` 复用，缺声音记录时单独扫描。理解模式按观看任务保存，成员制作和发布设置不参与选择。副本、采样和声音参数分别由 [watchmedia](../templates/project/live/src/watchmedia.rs)、[watch](../templates/project/live/src/watch.rs)、[acoustic](../scripts/speech/src/acoustic.rs) 与 [watchaudio](../templates/project/live/src/watchaudio.rs) 管理。

## 3. 准备投稿和合集工具

先检查本地登录和合集工具。完整安装后已通过 `--onboard` 准备的工具无需重复安装。已取得本机官方包可用 `--bili-archive 文件路径` 代替 `--bili --online`。

```sh
sh "$SKILL_DIR/scripts/install" --bili --online
.tools/biliup --version
.tools/biliup season --help
```

该步骤使用 [biliup v1.3.8 发布包](https://github.com/biliup/biliup/releases/tag/v1.3.8)，核对官方摘要后提取工具与声明。支持 Apple Silicon macOS 和对应的常规 Linux 发行包，其他系统按上游实际支持情况核查。仅管理合集无需构建上传器。完整配置或需要投稿且缺少上传器时，直接用[内置的网页投稿源码](../scripts/uploader/ORIGIN.md)执行 `sh uploader/build.sh --offline`，缺通用 Rust 依赖且获准联网时才去掉 `--offline`。不要重新获取 biliup 源码。上传器只读取本机网页 Cookie，实际任务先用账号工具检查当前账号，登录失效时由用户在本机重新登录。登录、回读合集、预览、两种模式的投稿入口和核验见[项目说明](../templates/project/README.md)及[账号与合集规则](publishing.md)。安装、编译和登录都不表示允许投稿。
