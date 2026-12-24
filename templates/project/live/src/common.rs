mod control;
mod cut;
#[path = "../../../../scripts/domain/handle.rs"]
mod file_io;
#[path = "../../../../scripts/integrity.rs"]
mod integrity;
#[path = "../../../../scripts/model.rs"]
mod model;
use roster::PALETTE as SWATCHES;
mod designs;
mod media;
mod setup;
use media::inspect;
use replay::Live;
mod account;
mod audit;
mod cleanup;
mod configure;
// Only the live application needs all rendering and title policies in scope.
mod domain {
    pub use super::roster::domain::{editing::*, motion::*, names::*, *};
}
#[path = "../../../../scripts/speech/src/acoustic.rs"]
mod acoustic;
mod guests;
mod keywords;
mod ledger;
mod local;
mod members;
#[path = "../../../../scripts/domain/observe.rs"]
mod observe;
mod pipeline;
mod plan;
mod posting;
mod preview;
mod profile;
mod query;
mod recordings;
mod rejection;
#[path = "../../../../scripts/render/mod.rs"]
mod render;
#[path = "../../../../scripts/replacement.rs"]
mod replacement;
#[path = "../../../../templates/roster/src/lib.rs"]
mod roster;
#[path = "../../../../scripts/domain/ticket.rs"]
mod ticket;
#[path = "../../../../scripts/titles.rs"]
mod titles;
mod watch;
#[path = "watchmedia.rs"]
mod watch_media;
mod watchaudio;
mod work;

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    env, fs,
    path::Path,
    process::{Command, Stdio},
};
use uuid::Uuid;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

fn component(s: &str) -> Result<&str> {
    ensure!(
        domain::boundary::component(s.as_bytes()),
        "队名或成员名无效"
    );
    Ok(s)
}

fn main() {
    if env::args().nth(1).as_deref() == Some("check-live") {
        let (value, code) = query::check_live(&env::args().skip(2).collect::<Vec<_>>(), LOOKUP);
        std::println!("{value}");
        std::process::exit(code);
    }
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    reply::start(&args);
    if reply::enabled()
        && args.first().is_some_and(|x| x != "queue")
        && !args.starts_with(&["plan".into(), "show".into()])
    {
        args.pop();
    }
    let result = run(args);
    if reply::enabled() {
        std::process::exit(reply::finish(result.is_ok()));
    }
    if let Err(error) = result {
        eprintln!("操作未完成，{error:#}");
        std::process::exit(1);
    }
}
fn run(args: Vec<String>) -> Result<()> {
    ensure!(
        env::current_dir()?.canonicalize()? == Path::new(ROOT).canonicalize()?,
        "工具对应另一工作目录，请在当前项目重新构建"
    );

    if args == ["--build-key"] {
        println!("{}", option_env!("IDOLCUT_SOURCES").unwrap_or("untracked"));
        return Ok(());
    }
    if args == ["--version"] {
        println!(
            "{}",
            json!({"name":"snh48-live-cut","version":domain::VERSION,"build":option_env!("IDOLCUT_SOURCES"),"schema":2})
        );
        return Ok(());
    }
    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        println!(
            "只查回放：check-live [姓名或ID] [--date YYYY-MM-DD|today|yesterday] [--json]（默认联网查询发起时往前 24 小时，未接入返回未知）
首次配置：setup [--for local|replay|transcribe|publish|season] | ./Setup.command（用户本机补凭据和扫码） | member 姓名或ID（点选24色）
投稿预检：submit --check-config | submit 成片目录 --recording 原片 --kind 类型 [--check] | zone BV号 [--aid AV数字] [--uid UID]
本地建库：db init | design list | design save live或radio 名称 说明 | design use live或radio 名称
竖屏模板：design inspect live 名称 | design pin live 名称 预览指纹
本地成员：members init | members find 姓名 | use 姓名或ID | profile | color（重新点选）
重名核对：members find 姓名 --team 队伍 --generation 期数，唯一确认后使用成员 ID
首次建库：members init [--from 完整快照.json | --online | --yaya-cache]（已有库只复用）
更新名册：members refresh [--from 完整快照.json | --online | --yaya-cache]
离线更新：members import 完整快照.json | members sync（显式读取牙牙消息缓存）
缺失补查：members find 姓名 --online（仅查无此人时更新一次，也可用 --from 或 --yaya-cache）
本地素材：register 直播ID 文件名 视频或电台 带时区的时间 | queue [--json] | status 姓名或ID
单场判断：status 姓名或ID --live-id 直播ID --json | 指定配色 color 姓名或ID
成员设置：settings 姓名或ID [serial|direct|update]（update 从标准输入合并偏好）
关键词：settings global或成员 keywords [add 词…|remove 词…|update]（update 从标准输入合并主题和相关词）
语境检查：plan keywords 方案.json或直播ID [--review]（从标准输入记录判断，不投稿）
标题检查：plan titles 方案.json [--json]（离线检查短标题、封面标题与画面主题）
换片回查：audit BV号 --replacement [--json]（只读核对已受理的最新换片、公开页与合集）
历史单集补录：audit BV号 --original-episode 原单集ID（须有换片前的证据）
全流程 workflow 方案.json或直播ID 去向 [--publish-all [--reauthorize]]（默认逐条复核，授权范围变化须重新取得授权）
直发新成片复审后 workflow 直播ID 原去向 --publish-all --resume-version 版本号 --review 复审.json（会投稿，已锁定原版续跑省略 --review 及文件）
观看选段：watch 成员ID 直播ID overview|status|diagnose|recover|prepare|transcript|signals|signal-detail|bins|next|record|catalog|select|history|evidence|resources|release（record、catalog、select 和 release 读标准输入）
开发测量：watch-profile video或radio 项目内素材 [本地转录.jsonl]（不登记任务、不上传）
辅助转录：analyze 直播ID或已登记路径（不计观看覆盖）
逐条制作：render --next 直播ID或方案.json | cut 直播ID show
审片：preview native 原片或成片 [起点 终点] [--file-limit]（仅文件大小被拒时）| preview text 转录.jsonl [起点 终点]。静态封面用 view_image。
本地导出检查：preview report Export/成员ID/导出目录 [--cuts [方案.json]]
设计预览：preview design 成员 radio 或 preview design 成员 live 场次 秒数
整条审片：preview clip 成员 live或radio 场次 序号 [--headline 文案] [--art 试样路径] [--task 任务名]（竖屏、横屏均用 live，电台用 radio）
审片临时文件：预览加 --task 任务名，复核后 preview finish 任务名 --reviewed
色卡精确指定：color 成员 --name 色名… | 关联别名：settings 成员 keywords person 姓名或ID 别名…
改字幕：cut 直播ID revise 版本号 --line 行号 --text 新字幕
逐条复核：cut 直播ID revise|skip|publish 版本号 | cut 直播ID verified BV号
投稿中断先看 queue --json。未提交用 cut 直播ID retry 版本号 --check 只读核验，串行获准后去掉 --check 直接重试，或只用 restore 终结旧许可
已存回执用 cut 直播ID recover-receipt 版本号，结果不明须先按原账号对账
方案与恢复：plan save < 方案.json | plan show 直播ID | plan amend 方案.json --confirmed | cut 直播ID recover 版本号 | cut 直播ID unsubmitted 版本号 --confirmed-no-post | cut 直播ID receipt BV号 [--aid AV数字] | cut 直播ID cleaned
复核锁定：cut 直播ID seal 版本号 [去向] --review 复审.json | 换片复审 preview review 任务名 复审.json
独立导出：export --local-only 方案.json [--supplement] [--clip 序号] | export status 目录 | export review 目录 序号 复审.json | export close 目录 --confirmed
任务：job 直播ID review/skip | job 直播ID reset --confirmed 原因
账号 account list [--json] | account login|import-legacy | account check|recent UID | account bind 成员ID UID [合集ID/小节ID] | account unbind 成员ID
本地合集 season cached [--json] | season configure 合集ID/小节ID（联网确认后保存）
已公开且明确不再补入合集：season waive 原合集ID/小节ID BV号… --confirmed（仅本地转单投）
本机共享登录：仅通过 BilibiliLogin.command 交互删除，影响本机当前用户的所有 IdolCut 项目
稿件与合集：posts | audit pending | audit BV号 [--aid AV数字] | season list | season sections 合集ID | season add BV号 合集ID/小节ID | season fill 批次号 合集ID/小节ID
新稿定时入集：指定合集的新稿在回执十分钟后回查，season resume 只恢复当前成员未尝试的定时待办
退稿处理：queue 查看退稿 | rejected revise BV号 | rejected abandon BV号（仅本地放弃）
批次：batch begin 直播ID... | batch list | batch keep|release 批次号 | cleanup 批次号 [--apply --preview-id 标识] [--offline] [--json]
联网回放（需要项目已接入）：list [成员] [--kind live|radio] [--live-id 直播ID] 默认最近 24 小时
指定日期：list 或 download YYYY-MM-DD 姓名或ID [--to 结束日期] [--kind live|radio] [--live-id 直播ID]"
        );
        return Ok(());
    }
    if let [cmd, action, path] = args.as_slice()
        && cmd == "plan"
        && action == "titles"
    {
        let plan: Value = serde_json::from_slice(&fs::read(path)?)?;
        let clips = plan["clips"]
            .as_array()
            .filter(|a| !a.is_empty())
            .context("缺少候选列表")?;
        plan::check_remaining(clips, 0)?;
        reply::put(json!({"checked":clips.len(),"matched":false,"scope":"title_aliases"}));
        println!(
            "已检查 {} 条，未命中已收录的 K-pop 人名。仍须核对别名和语境。",
            clips.len()
        );
        return Ok(());
    }
    let root = env::current_dir()?.canonicalize()?;
    let root = root.as_path();
    if let [action, key, flag, id] = args.as_slice()
        && action == "status"
        && flag == "--live-id"
    {
        return recordings::single(root, key, id);
    }
    if let [op, bv, wake] = args.as_slice()
        && op == "--season-due"
    {
        return audit::timer(root, bv, wake.parse()?, &args);
    }
    if let [cmd, kind, path, more @ ..] = args.as_slice()
        && cmd == "watch-profile"
        && more.len() <= 1
    {
        return watch::profile(root, kind, path, more.first());
    }
    control::lock(root, &args)?;
    if let [cmd, member, live, action] = args.as_slice()
        && cmd == "watch"
    {
        return watch::run(root, member, live, action);
    }
    // Explicit local scope never switches the active host or dispatches publishing.
    if let [rest @ .., flag, key] = args.as_slice()
        && flag == "--local-member"
    {
        let m = profile::resolve(root, key)?;
        let db = if rest.first().is_some_and(|c| c == "analyze") {
            watch::open(root)?
        } else {
            recordings::open(root)?
        };
        reply::put(json!({"member_id":m.id.to_string()}));
        return match rest {
            [cmd, id] if cmd == "analyze" => pipeline::analyze(root, &db, &m, id.parse()?),
            [cmd, action, input, opts @ ..]
                if cmd == "plan"
                    && action == "keywords"
                    && (opts.is_empty() || opts == ["--review"]) =>
            {
                keywords::plan_review(root, &db, m.id, input, !opts.is_empty())
            }
            [cmd, action, path, opts @ ..] if cmd == "export" && action == "--local-only" => {
                local::run(root, &db, &m, path, opts)
            }
            [cmd, action, path, rest @ ..]
                if cmd == "export" && matches!(action.as_str(), "status" | "review") =>
            {
                local::status(root, &db, &m, action, path, rest)
            }
            _ => bail!("仅允许本地转录、语境判断、导出及查看导出状态"),
        };
    }
    if args.first().is_some_and(|s| s == "preview") {
        return preview::run(root, &args[1..]);
    }
    if let Some(result) = extension(root, &args) {
        return result;
    }
    if control::route(root, &args)? {
        return Ok(());
    }
    if args == ["db", "init"] {
        return setup::databases(root);
    }
    if args.first().is_some_and(|s| s == "design") {
        return designs::run(root, &args[1..]);
    }
    if args == ["profile"] {
        let member = profile::current(root)?;
        if reply::enabled() {
            reply::put(json!({"profile":profile::brief(root,&member)?}));
            return Ok(());
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&profile::brief(root, &member)?)?
        );
        return Ok(());
    }
    if args == ["setup"] {
        return setup::check(root, None);
    }
    if let [cmd, flag, scope] = args.as_slice()
        && cmd == "setup"
        && flag == "--for"
    {
        return setup::check(root, Some(scope));
    }
    if args.first().is_some_and(|s| s == "members") {
        members::run(root, &args[1..])?;
        if args.get(1).is_some_and(|s| s == "init") {
            setup::databases(root)?;
        }
        return Ok(());
    }
    if let [action, name] = args.as_slice()
        && action == "status"
    {
        let m = profile::resolve(root, name)?;
        reply::put(json!({"member_id":m.id.to_string(),"items":[]}));
        recordings::report(root, &m)?;
        if profile::current(root).is_ok_and(|old| old.id == m.id) {
            profile::publish(root, &m, &recordings::open(root)?)?;
        }
        return Ok(());
    }
    if !matches!(args.first().map(String::as_str), Some("list" | "download")) {
        return work::run(root, &args);
    }
    replay::run(root, &args)
}
