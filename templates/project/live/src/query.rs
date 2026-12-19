//! Local command handling only. The project supplies the remote adapter.
use super::*;
use chrono::{Datelike, NaiveDate};

pub type Lookup = fn(&Path, NaiveDate, &profile::Member, &mut &'static str) -> Result<Vec<Live>>;

#[allow(dead_code)] // Filled only by an installed replay adapter.
pub struct Query {
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub only: Option<i64>,
    pub download: bool,
    pub kind: Option<bool>,
}
#[allow(dead_code)]
pub(crate) fn numbered(rows: &[Live], only: Option<i64>) -> Result<Vec<(&Live, usize)>> {
    let mut day = None;
    let mut index = 0;
    let mut chosen = Vec::new();
    for row in rows {
        let current = Some(row.start.date_naive());
        index = domain::daily_number(index, current == day).context("场次编号越界")?;
        day = current;
        if only.is_none_or(|id| id == row.id) {
            chosen.push((row, index));
        }
    }
    ensure!(
        only.is_none() || !chosen.is_empty(),
        "指定直播 ID 不属于所选成员和日期范围"
    );
    Ok(chosen)
}

pub(crate) fn beijing_today(now: std::time::SystemTime) -> NaiveDate {
    DateTime::<chrono::Utc>::from(now)
        .with_timezone(&FixedOffset::east_opt(28800).unwrap())
        .date_naive()
}
pub(crate) fn day_at(input: &str, today: NaiveDate) -> Result<NaiveDate> {
    match input {
        "today" | "今天" => Ok(today),
        "yesterday" | "昨天" => today.pred_opt().context("日期越界"),
        raw => {
            let day = NaiveDate::parse_from_str(raw, "%Y-%m-%d")?;
            ensure!(
                day.to_string() == raw && day.year() > 0,
                "日期须为 YYYY-MM-DD"
            );
            Ok(day)
        }
    }
}
pub(crate) fn presence(out: &mut Value, rows: Option<&[Live]>) {
    let mut video = 0;
    let mut radio = 0;
    if let Some(rows) = rows {
        let items: Vec<_> = rows
            .iter()
            .map(|r| {
                if r.radio {
                    radio += 1;
                } else {
                    video += 1;
                }
                json!({
                    "live_id":r.id.to_string(),
                    "started_at":r.start.to_rfc3339(),
                    "kind":if r.radio { "radio" } else { "live" }
                })
            })
            .collect();
        out["counts"] = json!({"live":video,"radio":radio,"total":items.len()});
        out["items"] = json!(items);
    }
    let status = domain::replay_presence(rows.is_some(), video, radio);
    out["complete"] = json!(status.is_some());
    out["has_replay"] = json!(status.map(|v| v.0));
    out["has_live"] = json!(status.map(|v| v.1));
    out["has_radio"] = json!(status.map(|v| v.2));
}
pub fn check_live(args: &[String], lookup: Option<Lookup>) -> (Value, i32) {
    let mut out = json!({"schema":1,"intent":"check-live","timezone":"Asia/Shanghai","status":"unknown","member_id":null,"date":null,"counts":null,"items":null});
    presence(&mut out, None);
    if args == ["--help"] || args == ["-h"] {
        out["usage"] = json!("check-live [MEMBER] [--date YYYY-MM-DD|today|yesterday] [--json]");
        out["default"] = json!({"date":"yesterday","member":"current"});
        out["status"] = json!("help");
        return (out, 0);
    }
    let Some(lookup) = lookup else {
        out["error"] = json!("adapter_unavailable");
        out["next"] = json!("configure_replay");
        return (out, 3);
    };
    let mut code = "invalid_arguments";
    let answer = (|| -> Result<Vec<Live>> {
        let mut day = None;
        let mut key = None;
        let mut json_flag = false;
        let mut iter = args.iter().map(String::as_str);
        while let Some(s) = iter.next() {
            match s {
                "--date" if day.is_none() => day = Some(iter.next().context("缺日期")?),
                "--member" if key.is_none() => key = Some(iter.next().context("缺成员")?),
                "--json" if !json_flag => json_flag = true,
                k if !k.starts_with('-') && key.is_none() => key = Some(k),
                _ => bail!("选项无效"),
            }
        }
        let date = day_at(
            day.unwrap_or("yesterday"),
            beijing_today(std::time::SystemTime::now()),
        )?;
        out["date"] = json!(date.to_string());
        let root = env::current_dir()?.canonicalize()?;
        ensure!(Path::new(ROOT).canonicalize()? == root, "运行目录异常");
        code = "member_unresolved";
        let user = match key {
            Some(k) => k.trim().to_owned(),
            None => profile::current_id(&root)?,
        };
        ensure!(!user.is_empty(), "成员为空");
        let m = members::readonly(&root, &user)?;
        out["member_id"] = json!(m.id.to_string());
        out["member"] = json!(m.name);
        lookup(&root, date, &m, &mut code)
    })();
    match answer {
        Ok(rows) => {
            presence(&mut out, Some(&rows));
            out["status"] = json!("ok");
            out["next"] = json!("none");
            (out, 0)
        }
        Err(_) => {
            out["error"] = json!(code);
            out["next"] = json!(match code {
                "invalid_arguments" => "check_arguments",
                "member_unresolved" => "specify_member_id",
                "credentials_unavailable" => "configure_locally",
                _ => "check_source",
            });
            (
                out,
                if matches!(code, "invalid_arguments" | "member_unresolved") {
                    2
                } else {
                    3
                },
            )
        }
    }
}
#[allow(dead_code)]
pub fn run(
    root: &Path,
    args: &[String],
    execute: impl FnOnce(&profile::Member, Query) -> Result<()>,
) -> Result<()> {
    let derived;
    let args = if let [action, name, flag, id] = args
        && action == "download"
        && flag == "--live-id"
    {
        let m = profile::resolve(root, name)?;
        let db = recordings::open(root)?;
        let started: String = db
            .query_row(
                "SELECT started_at FROM recordings WHERE member_id=? AND live_id=?",
                rusqlite::params![m.id, id],
                |r| r.get(0),
            )
            .context("请提供日期或先查清单")?;
        let local = DateTime::parse_from_rfc3339(&started)?
            .with_timezone(&FixedOffset::east_opt(28800).unwrap())
            .date_naive();
        recordings::refresh(&db, root, m.id, id.parse()?)?;
        if !recordings::needs_download(&db, m.id, id.parse()?)? {
            reply::put(
                json!({"outcome":"not_needed","member_id":m.id.to_string(),"live_id":id,"next":"status"}),
            );
            println!("无需重复下载");
            return Ok(());
        }
        derived = vec![
            action.clone(),
            local.to_string(),
            name.clone(),
            flag.clone(),
            id.clone(),
        ];
        derived.as_slice()
    } else {
        args
    };
    let [action, day, name, options @ ..] = args else {
        bail!("用法：list|download YYYY-MM-DD 成员 [--to 结束日期] [--live-id 直播ID]")
    };
    let today = beijing_today(std::time::SystemTime::now());
    let first = day_at(day, today)?;
    let mut kind = None;
    let mut end = None;
    let mut only = None;
    for pair in options.chunks(2) {
        match pair {
            [key, value] if key == "--kind" && kind.is_none() => {
                kind = Some(match value.as_str() {
                    "live" | "视频" => false,
                    "radio" | "电台" => true,
                    _ => bail!("类型须为 live 或 radio"),
                })
            }
            [key, value] if key == "--to" && end.is_none() => end = Some(day_at(value, today)?),
            [key, value] if key == "--live-id" && only.is_none() => {
                let id = value.parse::<i64>()?;
                ensure!(id > 0, "直播 ID 必须为正整数");
                only = Some(id);
            }
            _ => bail!("选项无效或重复，请用 --to YYYY-MM-DD 或 --live-id 直播ID"),
        }
    }
    let last = end.unwrap_or(first);
    ensure!(first <= last, "结束日期早于开始日期");
    let member = profile::resolve(root, name.trim())?;
    execute(
        &member,
        Query {
            first,
            last,
            only,
            download: action == "download",
            kind,
        },
    )
}

#[allow(dead_code)]
pub fn record(
    root: &Path,
    member: &profile::Member,
    q: Query,
    rows: &[Live],
    mut save: impl FnMut(&Path, &Live) -> Result<(bool, Option<media::Verified>)>,
) -> Result<()> {
    let name = component(&member.name)?;
    let Query {
        first,
        last,
        only,
        kind,
        download,
    } = q;
    let chosen: Vec<_> = numbered(rows, only)?
        .into_iter()
        .filter(|(row, _)| kind.is_none_or(|r| r == row.radio))
        .collect();
    ensure!(only.is_none() || !chosen.is_empty(), "指定类型不匹配");
    reply::put(
        json!({"member_id":member.id.to_string(),"first":first.to_string(),"last":last.to_string(),"count":chosen.len(),"items":[],"next":if chosen.is_empty(){"none"}else{"inspect_items"}}),
    );
    let radios = chosen.iter().filter(|(row, _)| row.radio).count();
    println!(
        "{first} 至 {last} {name}（{}）共 {} 场回放，直播 {} 场，电台 {radios} 场",
        member.id,
        chosen.len(),
        chosen.len() - radios
    );
    if chosen.is_empty() {
        println!("指定范围内未查到可用回放，已结束。");
        return Ok(());
    }
    let db = recordings::open(root)?;
    for (row, index) in chosen {
        let file = row.filename(name, index);
        recordings::remember(&db, row, name, &file)?;
        let state = recordings::refresh(&db, root, member.id, row.id)?;
        let edit: String = db.query_row(
            "SELECT edit_status FROM recordings WHERE member_id=? AND live_id=?",
            rusqlite::params![member.id, row.id.to_string()],
            |r| r.get(0),
        )?;
        println!(
            "{} {} {} {} {} {state} {edit} {file} {}",
            row.start.format("%F %T"),
            if row.radio { "电台" } else { "视频" },
            row.id,
            row.seconds
                .map(|s| format!("{s}秒"))
                .unwrap_or_else(|| "时长未知".into()),
            name,
            row.title.escape_debug()
        );
        let needed = recordings::needs_download(&db, member.id, row.id)?;
        let mut item = json!({"live_id":row.id.to_string(),"started_at":row.start.to_rfc3339(),"kind":if row.radio{"radio"}else{"live"},"edit_status":edit,"media_status":state,"filename":file,"needs_download":needed,"next":if edit=="done" || edit=="skipped"{"none"}else if needed{"download"}else{"queue"}});
        if !domain::fetch_media(download, needed) {
            reply::append("items", item);
            continue;
        }
        let source = ledger::safe(root, "Source")?;
        fs::create_dir_all(&source)?;
        // 同名文件可能在查重和实际下载之间出现。复用原件时 save 不会请求地址。
        let result = save(&source.join(&file), row).with_context(|| format!("处理 {file} 失败"));
        if result.is_err() {
            recordings::mark(&db, member.id, row.id, "failed", None)?;
        }
        let (downloaded_here, verification) = result?;
        let tx = db.unchecked_transaction()?;
        if downloaded_here {
            recordings::register_source(
                &tx,
                member.id,
                row.id,
                &source.join(&file),
                "download",
                false,
            )?;
        }
        if let Some(v) = verification {
            db.execute("INSERT OR REPLACE INTO verified_media(live_id,size_bytes,duration_ms,playlist_ms,segments) VALUES(?,?,?,?,?)",rusqlite::params![row.id.to_string(),v.bytes,v.duration_ms,v.playlist_ms,v.segments])?;
        }
        ensure!(
            recordings::refresh(&db, root, member.id, row.id)? == "downloaded",
            "下载后复核失败"
        );
        tx.commit()?;
        if downloaded_here {
            ledger::produced(&db, root, member.id, row.id, ledger::Product::Source(&file))?;
        }
        item["media_status"] = json!("downloaded");
        item["needs_download"] = json!(false);
        item["next"] = json!("analyze");
        reply::append("items", item);
    }
    if profile::current(root).is_ok_and(|m| m.id == member.id) {
        profile::publish(root, member, &db)?;
    }
    Ok(())
}

#[test]
fn read_only_query_does_not_guess() {
    let (unknown, code) = check_live(&[], None);
    assert_eq!(code, 3);
    assert!(unknown["has_replay"].is_null());
    let (invalid, code) = check_live(
        &["--date".into(), "2024-02-30".into()],
        Some(|_, _, _, _| unreachable!()),
    );
    assert_eq!(code, 2);
    assert_eq!(invalid["error"], "invalid_arguments");
    let mut output = json!({});
    presence(&mut output, Some(&[]));
    assert_eq!(output["has_replay"], false);
}
