mod cut;
mod designs;
mod media;
mod replay;
mod setup;
use media::inspect;
use replay::Live;
mod members;
mod pipeline;
mod profile;
#[allow(dead_code)] // 回放接入前仅本地登记
mod recordings;
mod work;

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    env, fs,
    io::Write,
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

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "help" | "--help" | "-h") {
        println!(
            "首次配置：setup（离线汇总缺项） | ./首次配置.command（用户本机补凭据和扫码） | member 姓名 '#RRGGBB'
本地建库：db init | design list | design save live或radio 名称 说明 | design use live或radio 名称
本地成员：members init | members find 姓名 | use 姓名或ID | profile | color '#RRGGBB' user或来源网址
首次建库：members init [--from 完整快照.json | --online | --yaya-cache]（已有库只复用）
更新名册：members refresh [--from 完整快照.json | --online | --yaya-cache]
缺失补查：members find 姓名 --online（仅查无此人时更新一次，也可用 --from 或 --yaya-cache）
本地素材：register 直播ID 文件名 视频或电台 带时区的时间 | queue | status 姓名或ID
逐条制作：analyze 直播ID | render --next 方案.json | cut 直播ID show
逐条复核：cut 直播ID revise|skip|publish 版本号 | cut 直播ID verified BV号
单独操作：job 直播ID review/skip/reset | render --confirmed 方案.json
联网回放（需要项目已接入）：list 或 download YYYY-MM-DD 姓名或ID [--to 结束日期] [--live-id 直播ID]"
        );
        return Ok(());
    }
    if args == ["db", "init"] {
        return setup::databases(Path::new(ROOT));
    }
    if args.first().is_some_and(|s| s == "design") {
        return designs::run(Path::new(ROOT), &args[1..]);
    }
    if args == ["profile"] {
        let root = Path::new(ROOT);
        let member = profile::current(root)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&profile::brief(root, &member)?)?
        );
        return Ok(());
    }
    if args == ["setup"] {
        return setup::check(Path::new(ROOT));
    }
    if args.first().is_some_and(|s| s == "members") {
        members::run(&args[1..])?;
        if args.get(1).is_some_and(|s| s == "init") {
            setup::databases(Path::new(ROOT))?;
        }
        return Ok(());
    }
    if let [action, name] = args.as_slice()
        && action == "status"
    {
        let root = Path::new(ROOT);
        let m = profile::resolve(root, name)?;
        recordings::report(root, &m)?;
        if profile::current(root).is_ok_and(|old| old.id == m.id) {
            profile::publish(root, &m, &recordings::open(root)?)?;
        }
        return Ok(());
    }
    if !matches!(args.first().map(String::as_str), Some("list" | "download")) {
        return work::run(Path::new(ROOT), &args);
    }
    replay::run(Path::new(ROOT), &args)
}
