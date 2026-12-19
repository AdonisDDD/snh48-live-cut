mod control;
mod cut;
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
use roster::domain;
mod guests;
mod keywords;
mod ledger;
mod local;
mod members;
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
#[path = "../../../../templates/roster/src/lib.rs"]
mod roster;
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
        !s.is_empty() && !s.chars().any(|c| c.is_control() || "/\\:".contains(c)),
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
            "只查回放：check-live [姓名或ID] [--date YYYY-MM-DD|today|yesterday] [--json]（北京时间昨天，未接入返回未知）
首次配置：setup [--for local|replay|transcribe|publish|season] | ./Setup.command（用户本机补凭据和扫码） | member 姓名或ID（点选24色）
投稿预检：submit --check-config | submit 成片目录 --recording 原片 --kind 类型 [--check] | zone BV号 [--aid AV数字] [--uid UID]
本地建库：db init | design list | design save live或radio 名称 说明 | design use live或radio 名称
本地成员：members init | members find 姓名 | use 姓名或ID | profile | color（重新点选）
首次建库：members init [--from 完整快照.json | --online | --yaya-cache]（已有库只复用）
更新名册：members refresh [--from 完整快照.json | --online | --yaya-cache]
离线更新：members import 完整快照.json | members sync（显式读取牙牙消息缓存）
缺失补查：members find 姓名 --online（仅查无此人时更新一次，也可用 --from 或 --yaya-cache）
本地素材：register 直播ID 文件名 视频或电台 带时区的时间 | queue [--json] | status 姓名或ID
单场判断：status 姓名或ID --live-id 直播ID --json | 指定配色 color 姓名或ID
成员设置：settings 姓名或ID [serial|direct|update]（update 从标准输入合并偏好）
关键词：settings global或成员 keywords [add 词…|remove 词…|update]（update 从标准输入合并主题和相关词）
语境检查：plan keywords 方案.json或直播ID [--review]（从标准输入记录判断，不投稿）
全流程：workflow 方案.json或直播ID 去向 [--publish-all [--reauthorize]]（默认逐条复核，授权范围变化须重新取得授权）
逐条制作：analyze 直播ID或已登记路径 | render --next 直播ID或方案.json | cut 直播ID show
审片：preview text 转录.jsonl [起点 终点] | preview frames 视频 列数 宽度 秒数… | preview audio 视频 起点 时长
本地导出检查：preview report Export/成员ID/导出目录 [--cuts [方案.json]]
设计预览：preview design 成员 radio 或 preview design 成员 live 场次 秒数
审片临时文件：预览加 --task 任务名，复核后 preview finish 任务名 --reviewed
色卡精确指定：color 成员 --name 色名… | 关联别名：settings 成员 keywords person 姓名或ID 别名…
改字幕：cut 直播ID revise 版本号 --line 3 --text 新字幕
逐条复核：cut 直播ID revise|skip|publish 版本号 | cut 直播ID verified BV号
方案与恢复：plan save < 方案.json | plan show 直播ID | plan amend 方案.json --confirmed | cut 直播ID recover 版本号 | cut 直播ID unsubmitted 版本号 --confirmed-no-post | cut 直播ID receipt BV号 [--aid AV数字] | cut 直播ID cleaned
复核锁定：cut 直播ID seal 版本号 standalone或awaiting-season或合集ID/小节ID
独立导出：export --local-only 方案.json [--clip 序号] | export status 目录 | export review 目录 序号 | export close 目录 --confirmed
任务：job 直播ID review/skip | job 直播ID reset --confirmed 原因
账号：account list [--json] | account login|import-legacy | account check|recent UID | account bind 成员ID UID | account unbind 成员ID
本机共享登录：仅通过 BilibiliLogin.command 交互删除，影响本机当前用户的所有 IdolCut 项目
稿件与合集：posts | audit pending | audit BV号 [--aid AV数字] | season list | season sections 合集ID | season add BV号 合集ID/小节ID | season fill 批次号 合集ID/小节ID
退稿处理：queue 查看退稿 | rejected revise BV号 | rejected abandon BV号（仅本地放弃）
批次：batch begin 直播ID... | batch list | batch keep|release 批次号 | cleanup 批次号 [--apply --preview-id 标识] [--offline] [--json]
联网回放（需要项目已接入）：list 或 download YYYY-MM-DD 姓名或ID [--to 结束日期] [--live-id 直播ID]"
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
    control::lock(root, &args)?;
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

#[test]
fn exact_json_cut_boundaries() {
    for i in 0..10_000 {
        for delta in [49, 50, 51] {
            let v = serde_json::from_str(&format!(
                "[{:.3},{:.3}]",
                i as f64 / 1000.,
                (i + delta) as f64 / 1000.
            ))
            .unwrap();
            assert_eq!(plan::range(&v, i64::MAX).is_ok(), delta >= 50);
        }
    }
    let exact = |s: &str| plan::nanos(&serde_json::from_str(s).unwrap());
    assert_eq!(exact("5e-2").unwrap(), 50_000_000);
    assert_eq!(exact("9223372036.854775807").unwrap(), i64::MAX);
    for t in [
        "9223372036.854775808",
        "0.0499999999",
        "1e125",
        "-1",
        "null",
    ] {
        assert!(exact(t).is_err());
    }
}
