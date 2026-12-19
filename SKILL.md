---
name: snh48-live-cut
description: 偶像直播与电台切片。安装后配置、成员和应援色、账号、清单下载、素材登记、转录选段、剪辑修改、封面、复核投稿、合集、清理和复盘均可单独触发。仅开发工具或维护规则时不自动触发。
---

# 操作入口

中文沟通，推荐 Astra 6.3。在目标工作区运行 `./idolcut`。下表省略此前缀。下表工作流命令及 `account list` 可在末尾加 `--json` 读取 `status` 和 `next`。仅按需打开链接。时间、判断、状态和下一步以命令结果为准。

| 意图 | 入口与边界 |
| --- | --- |
| 初始化或更新 | `setup --json` 汇总缺项。[初装](references/project.md#安装后配置)或[升级](references/project.md#升级已有项目)。凭据仅本机输入或扫码。只配置不查场、不下载、不投稿 |
| 添加、改色、切换 | `member 成员`、`color 成员`、`use 成员`。同名指定 ID。只用内置 24 色窗口，依次选主辅色。[名册](references/roster.md#成员与点色) |
| 是否有回放 | `check-live [成员] [--date 日期]` 默认北京时间昨天。`has_replay` 合计，`has_live` 视频，`has_radio` 电台。未知不能算零。[未接入](references/replay.md) |
| 已剪、列出、下载 | `status 成员 --live-id ID`、`list 日期 成员`、`download 日期 成员 --live-id ID`。[范围](references/editing.md#查清单判断范围和去重) |
| 原件、转录 | `register ID 文件名 [类型 时间]`、`analyze ID`。原件在 Source，失败保留断点。[选段](references/editing.md#理解整场与自主选段) |
| 制作或修改 | `render --next 方案.json`，续做传直播 ID。`cut ID revise 版本 --line 3 --text "新字幕"`。[方案](references/editing.md#方案与修改)与[质检](references/editing.md#制作当前一条并质检) |
| 锁定、通过 | `cut ID seal 版本 去向`。按[授权](references/publishing.md#复核和授权)交付，明确通过后 `cut ID publish 版本 --advance`。只推进核验通过的本条 |
| 恢复、检查 | `queue --json`、`audit pending` 或 `audit BV号`。[对账](references/publishing.md#中断恢复)、[合集](references/publishing.md#投稿前确认合集)、[退稿](references/publishing.md#退稿处理) |
| 收尾 | `cleanup 批次 --json` 预览，使用同次 `--apply --preview-id 标识`。[清理条件](references/publishing.md#清理) |

## 任务边界

单项只做所请求范围。独立导出用 `export --local-only 方案.json`。暂停或要求保留时保留进度和文件。放弃、重做、变更投稿设置须明确决定。

## 全流程

核对 `profile`、原范围和队列。成员 ID 与直播 ID 定位，`edit_status=done` 即已剪，缺文件也不重下，`skipped` 单列。下载前 `batch begin ID…`。已有批次直接续做。理解整场、选段、创作并制作第一条，不要求先批整套方案。未绑定仍可剪。

逐条看画面和封面、回听字幕，无法核实的部分须明示。仅公开、娱乐区 tid=137 和 human_type2=1002，保留 AI剪辑 标签并独立核实声明。修改或换绑后重新复核。提交不明只按原账号对账。审核中且核验通过可继续制作下一条，绝不代批。批次结束保留处理记录和回执，只清理本批满足条件的生成物。
