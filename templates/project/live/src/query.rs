//! Local command handling only. The project supplies the remote adapter.
use super::*;
use chrono::{Datelike, NaiveDate};
use domain::listing;
#[path = "../../../../scripts/domain/availability.rs"]
mod availability;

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
pub(crate) fn numbered(
    rows: &[Live],
    only: Option<i64>,
    kind: Option<bool>,
) -> Result<Vec<(&Live, usize)>> {
    let slots = rows.iter().map(Live::position).collect::<Vec<_>>();
    listing::numbered_rows(rows, &slots, only, kind)
        .context("清单顺序错误或指定直播 ID 不属于所选成员、日期范围和类型")
}

pub(crate) fn beijing_today(now: std::time::SystemTime) -> Result<NaiveDate> {
    let (prior, span) = match now.duration_since(std::time::UNIX_EPOCH) {
        Ok(t) => (false, t),
        Err(e) => (true, e.duration()),
    };
    domain::calendar::epoch_day(prior, span.as_secs(), span.subsec_nanos())
        .and_then(NaiveDate::from_epoch_days)
        .context("北京时间越界")
}
pub(crate) fn day_at(input: &str, today: NaiveDate) -> Result<NaiveDate> {
    resolve_day(
        domain::listing::civil_day(input, input.as_bytes()).context("日期须为 YYYY-MM-DD")?,
        today,
    )
}
fn resolve_day(day: domain::listing::Day, today: NaiveDate) -> Result<NaiveDate> {
    domain::listing::resolve(day, (today.year(), today.month(), today.day()))
        .and_then(|(y, m, d)| NaiveDate::from_ymd_opt(y, m, d))
        .context("日期越界")
}
pub(crate) fn date_text(day: NaiveDate) -> String {
    domain::calendar::spelling(day.year(), day.month(), day.day())
        .unwrap_or_else(|| day.to_string())
}
pub(crate) fn presence(out: &mut Value, rows: Option<&[Live]>) {
    let source = rows.map(|a| {
        a.iter()
            .map(|r| availability::Input {
                id: r.id.to_string(),
                start: r.start.to_rfc3339(),
                radio: r.radio,
            })
            .collect::<Vec<_>>()
    });
    if let Value::Object(fields) = json!(availability::project(source.as_deref())) {
        for (key, value) in fields {
            out[key] = value;
        }
    }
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
    let reject = |mut output: Value, error: domain::listing::Failure| {
        output["error"] = json!(error.code);
        output["next"] = json!(error.next);
        (output, error.status)
    };
    let failure = |code: &'static str| {
        let (next, status) = domain::listing::failure(code);
        domain::listing::Failure { code, next, status }
    };
    let Some(lookup) = lookup else {
        return reject(out, failure("adapter_unavailable"));
    };
    let tokens = args
        .iter()
        .map(|raw| domain::listing::token(raw, raw.as_bytes(), raw.trim()))
        .collect::<Vec<_>>();
    let parsed = match domain::listing::request(&tokens) {
        Ok(q) => q,
        Err(error) => return reject(out, error),
    };
    let mut code = "invalid_arguments";
    let answer = (|| -> Result<Vec<Live>> {
        let date = resolve_day(parsed.day, beijing_today(std::time::SystemTime::now())?)?;
        out["date"] = json!(date_text(date));
        let root = env::current_dir()?.canonicalize()?;
        ensure!(Path::new(ROOT).canonicalize()? == root, "运行目录异常");
        code = "member_unresolved";
        let user = match parsed.member {
            Some(k) => k.trim().to_owned(),
            None => profile::current_id(&root)?,
        };
        ensure!(!user.is_empty(), "成员为空");
        let m = members::readonly(&root, &user)?;
        let bytes = domain::codec::encode_id(m.id).context("无效成员 ID")?;
        out["member_id"] = json!(String::from_utf8(bytes)?);
        out["member"] = json!(m.name);
        lookup(&root, date, &m, &mut code)
    })();
    match answer {
        Ok(rows) => {
            presence(&mut out, Some(&rows));
            out["status"] = json!("ok");
            out["next"] = json!("none");
            (out, domain::boundary::query_exit(true, false, false))
        }
        Err(_) => reject(out, failure(code)),
    }
}
#[allow(dead_code)]
pub fn run(
    root: &Path,
    args: &[String],
    execute: impl FnOnce(&profile::Member, Query) -> Result<()>,
) -> Result<()> {
    run_with_resume(root, args, |_, _, _| Ok(()), execute)
}
#[allow(dead_code)]
pub(crate) fn run_with_resume(
    root: &Path,
    args: &[String],
    resume: impl FnOnce(&rusqlite::Connection, i64, i64) -> Result<()>,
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
        let number = domain::codec::positive(id.as_bytes()).context("场次编号无效")?;
        resume(&db, m.id, number)?;
        recordings::refresh(&db, root, m.id, number)?;
        if !recordings::needs_download(&db, m.id, number)? {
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
    let today = beijing_today(std::time::SystemTime::now())?;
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
    record_prepared(root, member, q, rows, |db, path, row| {
        let (new, verified) = save(path, row)?;
        let tx = db.unchecked_transaction()?;
        if new {
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .context("缺少原片名")?;
            store_download(&tx, root, member.id, row.id, name, verified, None)?;
        } else {
            ensure!(verified.is_none(), "复用原件不能补写下载凭据");
        }
        tx.commit()?;
        Ok(())
    })
}
#[allow(dead_code)]
pub(crate) fn store_download(
    db: &rusqlite::Connection,
    root: &Path,
    member: i64,
    id: i64,
    file: &str,
    verified: Option<media::Verified>,
    expected: Option<(&str, &str)>,
) -> Result<()> {
    ensure!(!db.is_autocommit(), "缺少下载登记事务");
    let path = ledger::safe(root, format!("Source/{}", component(file)?))?;
    let stamp = ledger::fingerprint(&path)?;
    let sha = recordings::register_source(db, member, id, &path, "download", false)?;
    if let Some((prior, digest)) = expected {
        ensure!(
            stamp.stable == prior && sha == digest,
            "下载成品身份或摘要不一致"
        );
    }
    if let Some(v) = verified {
        ensure!(
            path.metadata()?.len() == v.bytes
                && v.duration_ms > 0
                && v.playlist_ms > 0
                && v.segments > 0,
            "清单凭据不符"
        );
        db.execute("INSERT OR REPLACE INTO verified_media(live_id,size_bytes,duration_ms,playlist_ms,segments) VALUES(?,?,?,?,?)",rusqlite::params![id.to_string(),v.bytes,v.duration_ms,v.playlist_ms,v.segments])?;
    } else {
        db.execute(
            "DELETE FROM verified_media WHERE live_id=?",
            [id.to_string()],
        )?;
    }
    recordings::mark(db, member, id, "downloaded", Some(file))?;
    ensure!(
        recordings::refresh(db, root, member, id)? == "downloaded"
            && ledger::identity(&path)? == stamp.full,
        "下载后复核失败"
    );
    ledger::produced(db, root, member, id, ledger::Product::Source(file))?;
    ensure!(
        ledger::identity(&path)? == stamp.full,
        "原片在登记时发生变化"
    );
    Ok(())
}
#[allow(dead_code)]
pub(crate) fn record_prepared(
    root: &Path,
    member: &profile::Member,
    q: Query,
    rows: &[Live],
    mut save: impl FnMut(&rusqlite::Connection, &Path, &Live) -> Result<()>,
) -> Result<()> {
    let name = component(&member.name)?;
    let Query {
        first,
        last,
        only,
        kind,
        download,
    } = q;
    let chosen = numbered(rows, only, kind)?;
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
        let result =
            save(&db, &source.join(&file), row).with_context(|| format!("处理 {file} 失败"));
        if result.is_err() {
            // A post-commit cache cleanup failure must not erase a receipt.
            db.execute(
                "UPDATE recordings SET status='failed',source_path=NULL,checked_at=datetime('now')
                WHERE member_id=? AND live_id=? AND status<>'downloaded'",
                rusqlite::params![member.id, row.id.to_string()],
            )?;
        }
        result?;
        ensure!(
            recordings::refresh(&db, root, member.id, row.id)? == "downloaded",
            "下载后复核失败"
        );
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
