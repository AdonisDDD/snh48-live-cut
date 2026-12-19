use super::*;
use profile::Member;
use rusqlite::{Connection, OptionalExtension, params};

pub fn migrate(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(
        domain::readable_schema(version),
        "不支持的数据库版本，保留现状"
    );
    if !tx.query_row(
        "SELECT count(*) FROM pragma_table_info('recordings') WHERE name='edit_status'",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        tx.execute_batch(
            "ALTER TABLE recordings ADD COLUMN edit_status TEXT NOT NULL DEFAULT 'pending'
 CHECK(edit_status IN ('pending','review','editing','done','skipped','failed'));
 ALTER TABLE recordings ADD COLUMN edited_at TEXT;
 ALTER TABLE recordings ADD COLUMN output_dir TEXT;
 CREATE INDEX member_work ON recordings(member_id,edit_status);",
        )?;
    }
    if tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('recordings') WHERE name='file_hash')",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS legacy_recording_identity(live_id TEXT PRIMARY KEY,file_hash TEXT,size_bytes INTEGER,mtime_ns INTEGER);
            INSERT INTO legacy_recording_identity SELECT live_id,file_hash,size_bytes,mtime_ns FROM recordings;
            DROP INDEX IF EXISTS recording_hash;
            ALTER TABLE recordings DROP COLUMN file_hash;
            ALTER TABLE recordings DROP COLUMN size_bytes;
            ALTER TABLE recordings DROP COLUMN mtime_ns;",
        )?;
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS manual_sources(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id), filename TEXT NOT NULL
    );",
    )?;
    cut::migrate(&tx)?;
    if version != 2 {
        tx.pragma_update(None, "user_version", 2)?;
    }
    tx.commit()?;
    Ok(())
}

fn register(
    root: &Path,
    db: &Connection,
    m: &Member,
    id: i64,
    file: &str,
    (kind, date): (&str, &str),
    replace: bool,
) -> Result<()> {
    ensure!(matches!(kind, "视频" | "电台"), "请选择 视频 或 电台");
    let dir = ledger::safe(root, "Source")?;
    let path = dir.join(component(file)?);
    ensure!(
        path.is_file() && !path.is_symlink() && !file.starts_with('.'),
        "请提供 Source 内的原片文件名"
    );
    let start =
        DateTime::parse_from_rfc3339(date)?.with_timezone(&FixedOffset::east_opt(28800).unwrap());
    ensure!(id > 0 && m.id > 0, "需要有效的直播 ID 和成员 ID");
    let key = id.to_string();
    let tx = db.unchecked_transaction()?;
    ensure!(!cut::active(&tx, m.id, id)?, "逐条任务进行中，不能替换原片");
    let owner: Option<Option<i64>> = tx
        .query_row(
            "SELECT member_id FROM recordings WHERE live_id=?",
            [&key],
            |r| r.get(0),
        )
        .optional()?;
    ensure!(domain::register(m.id, owner), "直播 ID 与成员不匹配");
    ensure!(!tx.query_row("SELECT EXISTS(SELECT 1 FROM recordings WHERE live_id<>? AND (source_path=? OR filename=?))",
        params![key,format!("Source/{file}"),file], |r|r.get::<_,bool>(0))?, "文件名已被其他直播登记");
    let start_text = start.to_rfc3339();
    let metadata_changed = ledger::exists(
        &tx,
        "SELECT 1 FROM recordings WHERE live_id=? AND (kind<>? OR started_at<>?)",
        params![key, kind, start_text],
    )?;
    ensure!(
        !metadata_changed
            || (replace
                && !ledger::exists(
                    &tx,
                    "SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
                    params![m.id, key]
                )?),
        "原片类型或日期冲突，核实后用 --replace"
    );
    inspect(&path, id, None, true, kind == "电台")?;
    recordings::register_source(&tx, m.id, id, &path, "manual", replace)?;
    tx.execute(
        "INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,filename)
        VALUES(?1,?2,?3,?4,?5,?6,?6) ON CONFLICT(live_id) DO UPDATE SET filename=excluded.filename,kind=excluded.kind,started_at=excluded.started_at,duration_sec=CASE WHEN ?7 THEN NULL ELSE duration_sec END",
        params![key, m.id, m.name, start_text, kind, file,replace],
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO manual_sources(live_id,filename) VALUES(?,?)",
        params![key, file],
    )?;
    recordings::mark(&tx, m.id, id, "downloaded", Some(file))?;
    ensure!(
        recordings::refresh(&tx, root, m.id, id)? == "downloaded",
        "手动导入的原片未通过校验"
    );
    tx.commit()?;
    reply::put(json!({"live_id":key,"outcome":"registered","next":"status"}));
    println!("已登记 {id}，保留原处理状态");
    Ok(())
}

impl domain::Edit {
    fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "pending" => Self::Pending,
            "review" => Self::Review,
            "editing" => Self::Editing,
            "done" => Self::Done,
            "skipped" => Self::Skipped,
            "failed" => Self::Failed,
            _ => bail!("未知场次状态"),
        })
    }
}
pub fn change(
    db: &Connection,
    root: &Path,
    m: &Member,
    id: i64,
    action: &str,
    reason: Option<&str>,
) -> Result<()> {
    let key = id.to_string();
    ensure!(
        db.query_row(
            "SELECT count(*) FROM recordings WHERE live_id=? AND member_id=?",
            params![key, m.id],
            |r| r.get::<_, bool>(0)
        )?,
        "素材不属于当前成员"
    );
    if action != "reset" {
        ensure!(
            recordings::refresh(db, root, m.id, id)? == "downloaded",
            "原片缺失或校验失败"
        );
    }
    let next = match action {
        "review" => "review",
        "skip" => "skipped",
        "reset" => "pending",
        _ => bail!("可用操作 review、skip 或 reset --confirmed 原因"),
    };
    ensure!(
        reason.is_some() == (action == "reset"),
        "重做须明确授权并附 --confirmed 原因"
    );
    // 直接跳过和保存首份方案串行生效，避免在已跳过的场次上留下待制作项。
    let tx = db.unchecked_transaction()?;
    if action == "skip"
        && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM batch_jobs
              WHERE member_id=? AND live_id=? AND closed=0 AND plan IS NOT NULL)",
            params![m.id, key],
            |r| r.get::<_, bool>(0),
        )?
    {
        plan::skip(ledger::Job {
            db: &tx,
            root,
            member: m.id,
            live: &key,
        })?;
        tx.commit()?;
        return Ok(());
    }
    let reset = action == "reset";
    let open = reset
        && ledger::exists(
            &tx,
            "SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
            params![m.id, key],
        )?;
    let from: String = tx.query_row(
        "SELECT edit_status FROM recordings WHERE member_id=? AND live_id=?",
        params![m.id, key],
        |r| r.get(0),
    )?;
    ensure!(
        domain::change(
            domain::Edit::parse(&from)?,
            domain::Edit::parse(next)?,
            cut::active(&tx, m.id, id)?,
            open
        ),
        "当前条、批次未结或状态不允许，请用 queue 和 cut 核对进度"
    );
    if reset {
        ensure!(
            !ledger::exists(
                &tx,
                "SELECT 1 FROM submission_attempts a JOIN review_seals s USING(version) WHERE a.result='unknown' AND json_extract(s.snapshot,'$.member_id')=? AND json_extract(s.snapshot,'$.live_id')=?",
                params![m.id, key]
            )?,
            "有未对账提交，禁止重置"
        );
        tx.execute("INSERT INTO redo_history SELECT member_id,live_id,edit_status,edited_at,?,? FROM recordings WHERE member_id=? AND live_id=?",params![reason,ledger::now(),m.id,key])?;
    }
    let changed = tx.execute(
        "UPDATE recordings SET edit_status=?1,
         edited_at=CASE WHEN ?1='skipped' THEN datetime('now') END,output_dir=NULL
         WHERE live_id=?2 AND member_id=?3 AND edit_status=?4",
        params![next, key, m.id, from],
    )?;
    ensure!(changed == 1, "已有处理记录或状态不允许，停止重复处理");
    tx.commit()?;
    Ok(())
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if let [cmd, id, action, rest @ ..] = args
        && cmd == "job"
        && action == "reset"
        && rest.len() != 2
    {
        reply::put(
            json!({"live_id":id,"status":"needs_authorization","error":"explicit_redo_required","next":"confirm_redo"}),
        );
        bail!("重做需要明确授权和原因");
    }
    if let [cmd, id, action] = args
        && cmd == "cut"
        && matches!(action.as_str(), "revise" | "publish" | "skip")
    {
        reply::put(
            json!({"live_id":id,"status":"needs_input","required":["version"],"next":"queue"}),
        );
        bail!("请提供当前版本号");
    }
    let db = recordings::open(root)?;
    let m = match args {
        [cmd, key, flag, ..] if cmd == "color" && flag == "--name" => profile::resolve(root, key)?,
        [cmd, key] if cmd == "member" || cmd == "color" => profile::resolve(root, key)?,
        [cmd, key] if cmd == "use" => profile::resolve(root, key)?,
        _ => profile::current(root)?,
    };
    reply::put(
        json!({"member_id":m.id.to_string(),"name":m.name,"team":m.team,"group":m.group,"mode":profile::mode(&db,m.id)?}),
    );
    match args {
        [cmd, _] if cmd == "use" => {
            ensure!(domain::update_host(m.id, None, true), "成员 ID 无效");
        }
        [cmd] if cmd == "queue" => {
            let mut stmt = db.prepare(
                "SELECT p.live_id,p.bvid,p.title,coalesce(nullif(p.reason,''),'平台未提供原因'),
                    CASE WHEN p.error IS NOT NULL THEN '待对账' WHEN d.version IS NULL THEN '待决定'
                         WHEN d.replacement IS NULL THEN '待返修' ELSE '返修中' END
                 FROM posts p LEFT JOIN rejection_decisions d USING(version)
                 LEFT JOIN candidates c ON c.clip_id=d.replacement
                 WHERE p.member_id=? AND p.state='rejected'
                   AND (d.version IS NULL OR (d.action='revise' AND (d.replacement IS NULL OR c.state='waiting')))
                 ORDER BY p.submitted",
            )?;
            let mut rows = stmt.query([m.id])?;
            while let Some(row) = rows.next()? {
                let [live, bv, title, reason, status] =
                    [0, 1, 2, 3, 4].map(|i| row.get::<_, String>(i));
                println!(
                    "退稿{} · 场次 {} · {} · {} · {}",
                    status?, live?, bv?, title?, reason?
                );
            }
        }
        [cmd, _, rest @ ..] if (cmd == "member" && rest.is_empty()) || cmd == "color" => {
            match rest {
                [] if cmd == "member" && profile::palette_info(root, &m)?.value.is_some() => {
                    reply::put(json!({"outcome":"reused"}))
                }
                [] => profile::choose(root, &m)?,
                [flag, names @ ..] if flag == "--name" && !names.is_empty() => {
                    profile::by_name(root, &m, names)?
                }
                _ => bail!("请点选或提供 --name 色名"),
            }
            let value = profile::palette_info(root, &m)?.value;
            let active = profile::current_id(root)
                .ok()
                .and_then(|id| id.parse().ok());
            if domain::update_host(m.id, active, false) {
                profile::publish(root, &m, &db)?;
            }
            println!("{}（{}）配色 {}", m.name, m.id, json!(value));
            reply::put(json!({"palette":value}));
            return Ok(());
        }
        [cmd, id, action, version, flag, no, opt, text]
            if cmd == "cut"
                && action == "revise"
                && matches!(flag.as_str(), "--line" | "--line-id")
                && opt == "--text" =>
        {
            let rev = plan::patch(
                ledger::Job {
                    db: &db,
                    root,
                    member: m.id,
                    live: id,
                },
                version,
                flag == "--line-id",
                no,
                text,
            )?;
            reply::put(json!({"revision":rev.number,"plan":rev.path,"next":"render_next"}));
            return pipeline::render(root, &db, &m, &rev.path);
        }
        [cmd, id, action, version, flag]
            if cmd == "cut" && action == "publish" && flag == "--advance" =>
        {
            let p = cut::get(&db, m.id, id.parse()?)?.context("无待复核版本")?;
            ensure!(
                p.phase == "review" && p.version() == version,
                "待复核版本不匹配"
            );
            cut::submit(root, &db, m.id, id.parse()?, &p, true, None)?;
            return profile::publish(root, &m, &db);
        }
        [cmd, id, action, version, flag]
            if cmd == "cut" && action == "unsubmitted" && flag == "--confirmed-no-post" =>
        {
            return posting::reconcile(root, &db, m.id, id.parse()?, version);
        }
        [cmd, id, action, flag, reason]
            if cmd == "job" && action == "reset" && flag == "--confirmed" =>
        {
            ensure!(
                !reason.trim().is_empty() && reason.chars().count() <= 200,
                "需提供用户明确重做的简短原因"
            );
            return change(&db, root, &m, id.parse()?, "reset", Some(reason));
        }
        [cmd, id, action, bv, rest @ ..] if cmd == "cut" && action == "receipt" => {
            let aid = match rest {
                [] => None,
                [flag, aid] if flag == "--aid" => Some(aid.as_str()),
                _ => bail!("用法：cut 直播ID receipt BV号 [--aid AV数字]"),
            };
            cut::recover_receipt(root, &db, m.id, id.parse()?, bv, aid)?;
            return profile::publish(root, &m, &db);
        }
        [cmd, id, action, rest @ ..] if cmd == "cut" && rest.len() <= 1 => {
            cut::run(
                root,
                &db,
                &m,
                id.parse()?,
                action,
                rest.first().map(String::as_str),
            )?;
            return profile::publish(root, &m, &db);
        }
        [cmd, id] if cmd == "analyze" => {
            let number = if let Ok(n) = id.parse() {
                n
            } else {
                let path = Path::new(id).canonicalize()?;
                ensure!(path.parent() == Some(&root.join("Source")), "请先登记原片");
                let mut stmt = db.prepare(
                    "SELECT live_id FROM recordings WHERE member_id=? AND source_path=?",
                )?;
                let ids = stmt
                    .query_map(params![m.id, path.strip_prefix(root)?.to_str()], |r| {
                        r.get::<_, String>(0)
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                ensure!(ids.len() == 1, "请先核对成员和登记记录");
                ids[0].parse()?
            };
            return pipeline::analyze(root, &db, &m, number);
        }
        [cmd, path, target, flags @ ..]
            if cmd == "workflow"
                && (flags.is_empty()
                    || flags == ["--publish-all"]
                    || flags == ["--publish-all", "--reauthorize"]) =>
        {
            return pipeline::workflow(
                root,
                &db,
                &m,
                path,
                target,
                !flags.is_empty(),
                flags.len() == 2,
            );
        }
        [cmd, flag, path, rest @ ..] if cmd == "export" && flag == "--local-only" => {
            return local::run(root, &db, &m, path, rest);
        }
        [cmd, action, folder, rest @ ..]
            if cmd == "export" && matches!(action.as_str(), "status" | "review" | "close") =>
        {
            return local::status(root, &db, &m, action, folder, rest);
        }
        [cmd, flag, path] if cmd == "render" && flag == "--next" => {
            if path.parse::<i64>().is_ok() {
                let file = ledger::Job {
                    db: &db,
                    root,
                    member: m.id,
                    live: path,
                }
                .batch()?
                .plan
                .context("缺少方案")?;
                return pipeline::render(root, &db, &m, &file);
            }
            return pipeline::render(root, &db, &m, path);
        }
        [cmd] if cmd == "color" => profile::choose(root, &m)?,
        [cmd, id, file] if cmd == "register" => {
            let info: Option<(String, String)> = db
                .query_row(
                    "SELECT kind,started_at FROM recordings WHERE member_id=? AND live_id=?",
                    params![m.id, id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((kind, date)) = info else {
                reply::put(
                    json!({"status":"needs_input","required":["kind","started_at"],"next":"register"}),
                );
                bail!("需提供类型和带时区时间");
            };
            register(root, &db, &m, id.parse()?, file, (&kind, &date), false)?;
        }
        [cmd, id, file, kind, date, rest @ ..]
            if cmd == "register" && (rest.is_empty() || rest == ["--replace"]) =>
        {
            register(
                root,
                &db,
                &m,
                id.parse()?,
                file,
                (kind, date),
                !rest.is_empty(),
            )?
        }
        [cmd, id, action] if cmd == "job" && matches!(action.as_str(), "review" | "skip") => {
            change(&db, root, &m, id.parse()?, action, None)?;
            return profile::publish(root, &m, &db);
        }
        _ => bail!(
            "用法：use 姓名或ID | queue | member 姓名或ID | color（点选） | register 直播ID 文件名 类型 时间 | job 直播ID review、skip 或 reset --confirmed 原因"
        ),
    }
    let palette = profile::palette_info(root, &m)?;
    reply::put(
        json!({"palette":palette.value,"next":if palette.value.is_none(){"choose_color"}else if args.first().is_some_and(|s|s=="register"){"status"}else{"none"}}),
    );
    if reply::enabled() {
        return profile::publish(root, &m, &db);
    }
    println!(
        "{} · {} · {} · {}  {}",
        m.group,
        m.team.as_deref().unwrap_or("队伍未提供"),
        m.name,
        m.id,
        palette
            .value
            .as_ref()
            .and_then(|v| v["main"].as_str())
            .or(palette.notice)
            .unwrap_or("应援色待补充")
    );
    recordings::report(root, &m)?;
    let fresh:i64=db.query_row("SELECT count(*) FROM recordings WHERE member_id=? AND status='downloaded' AND edit_status='pending'",[m.id],|r|r.get(0))?;
    println!("可开始分析 {fresh} 场");
    profile::publish(root, &m, &db)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn member_isolation_and_dedup() -> Result<()> {
        let root = Path::new(ROOT)
            .join(".tmp")
            .join(Uuid::new_v4().to_string());
        fs::create_dir_all(root.join("Source"))?;
        let db = recordings::open(&root)?;
        let members = Connection::open(root.join("data/members.sqlite3"))?;
        members.execute_batch(include_str!("../../../roster/src/members.sql"))?;
        for (id, name) in [(1, "甲"), (2, "乙"), (3, "乙")] {
            members.execute(
                "INSERT INTO members VALUES(?,?)",
                params![
                    id,
                    json!({"id":id,"ownerName":name,"groupName":"集团","isInGroup":true})
                        .to_string()
                ],
            )?;
        }
        let colors = Connection::open(root.join("data/support_colors.sqlite3"))?;
        colors.execute_batch("CREATE TABLE support_colors(member TEXT PRIMARY KEY,color_name,official_hex,on_light,on_dark,underline,paper,source);
 INSERT INTO support_colors VALUES('甲','蓝','#123456','#123456','#123456','#123456','#123456','用户指定');")?;
        drop(colors);
        let a = profile::resolve(&root, "甲")?;
        assert!(profile::resolve(&root, "乙").is_err());
        let b = profile::resolve(&root, "2")?;
        let old = profile::palette_info(&root, &a)?;
        assert!(old.value.is_none());
        assert_eq!(old.notice, Some("需重新点选应援色"));
        assert!(profile::palette_info(&root, &a)?.value.is_none());
        let empty = profile::palette_info(&root, &b)?;
        assert!(empty.value.is_none() && empty.notice.is_none());
        profile::save_selection(&root, &b, &["24".into(), "18".into()])?;
        assert_eq!(
            profile::palette_info(&root, &b)?.value.unwrap()["ordered"][1]["hex"],
            "#FF69B4"
        );
        assert!(profile::save_selection(&root, &b, &["#000000".into()]).is_err());
        assert!(
            profile::palette_info(&root, &profile::resolve(&root, "3")?)?
                .value
                .is_none()
        );
        profile::publish(&root, &b, &db)?;
        assert_eq!(profile::current(&root)?.id, 2);
        let src = root.join("Source/a.mp4");
        ensure!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-n",
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=0.2"
                ])
                .arg(&src)
                .status()?
                .success(),
            "fixture"
        );
        let date = "2026-01-01T00:00:00+08:00";
        register(&root, &db, &a, 42, "a.mp4", ("电台", date), false)?;
        assert!(register(&root, &db, &a, 42, "a.mp4", ("视频", date), false).is_err());
        assert_eq!(
            db.query_row("SELECT kind FROM recordings", [], |r| r.get::<_, String>(0))?,
            "电台"
        );
        let id = db
            .query_row("SELECT live_id FROM recordings", [], |r| {
                r.get::<_, String>(0)
            })?
            .parse::<i64>()?;
        let job = |cmd: &str| change(&db, &root, &a, id, cmd, None);
        assert!(change(&db, &root, &b, id, "review", None).is_err());
        job("review")?;
        for retired in ["start", "done", "fail"] {
            assert!(job(retired).is_err());
        }
        // A completed recording normally comes from the per-clip workflow.
        db.execute(
            "UPDATE recordings SET edit_status='done' WHERE member_id=? AND live_id=?",
            params![a.id, id.to_string()],
        )?;
        fs::rename(&src, root.join("Source/b.mp4"))?;
        register(&root, &db, &a, 42, "b.mp4", ("电台", date), false)?;
        assert!(register(&root, &db, &b, 42, "b.mp4", ("电台", date), false).is_err());
        assert!(job("review").is_err());
        assert_eq!(db.query_row("SELECT count(*) FROM recordings WHERE edit_status='done' AND source_path='Source/b.mp4'",[],|r|r.get::<_,i64>(0))?,1);
        assert!(job("reset").is_err());
        change(&db, &root, &a, id, "reset", Some("用户明确要求重剪"))?;
        assert_eq!(
            db.query_row("SELECT prior FROM redo_history", [], |r| r
                .get::<_, String>(0))?,
            "done"
        );
        job("skip")?;
        assert!(job("review").is_err());
        drop(db);
        drop(members);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
