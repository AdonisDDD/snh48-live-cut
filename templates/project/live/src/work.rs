use super::*;
use profile::Member;
use rusqlite::{Connection, OptionalExtension, params};

pub fn migrate(db: &Connection) -> Result<()> {
    let tx = db.unchecked_transaction()?;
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
            "DROP INDEX IF EXISTS recording_hash;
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
    tx.commit()?;
    Ok(())
}

fn register(
    root: &Path,
    db: &Connection,
    m: &Member,
    id: i64,
    file: &str,
    kind: &str,
    date: &str,
) -> Result<()> {
    ensure!(matches!(kind, "视频" | "电台"), "请选择 视频 或 电台");
    let dir = root.join("Source");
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
    ensure!(
        owner.is_none() || owner == Some(Some(m.id)),
        "直播 ID 与成员不匹配"
    );
    ensure!(!tx.query_row("SELECT EXISTS(SELECT 1 FROM recordings WHERE live_id<>? AND (source_path=? OR filename=?))",
        params![key,format!("Source/{file}"),file], |r|r.get::<_,bool>(0))?, "文件名已被其他直播登记");
    inspect(&path, id, None, true)?;
    tx.execute(
        "INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,filename)
        VALUES(?1,?2,?3,?4,?5,?6,?6) ON CONFLICT(live_id) DO NOTHING",
        params![key, m.id, m.name, start.to_rfc3339(), kind, file],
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
    println!("已登记 {id}，保留原处理状态");
    Ok(())
}

pub fn change(
    db: &Connection,
    root: &Path,
    m: &Member,
    id: i64,
    action: &str,
    out: Option<&str>,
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
    ensure!(
        !cut::active(db, m.id, id)?,
        "逐条任务进行中，请用 cut 查看并继续，不能直接重置或标记完成"
    );
    if !matches!(action, "fail" | "reset") {
        ensure!(
            recordings::refresh(db, root, m.id, id)? == "downloaded",
            "原片缺失或校验失败"
        );
    }
    let (next, allowed) = match action {
        "review" => ("review", "pending,failed"),
        "start" => ("editing", "pending,review,failed"),
        "done" => ("done", "editing"),
        "fail" => ("failed", "editing"),
        "skip" => ("skipped", "pending,review,failed"),
        "reset" => ("pending", "done,skipped,failed,review,editing"),
        _ => bail!("可用操作 review/start/done/fail/skip/reset"),
    };
    ensure!(
        out.is_some() == (action == "done"),
        "仅 done 需要指定成片目录"
    );
    if let Some(dir) = out {
        ensure!(root.join(dir).is_dir(), "成片目录不存在");
    }
    let changed=db.execute("UPDATE recordings SET edit_status=?1,edited_at=CASE WHEN ?1 IN ('done','skipped') THEN datetime('now') END,output_dir=?2
 WHERE live_id=?3 AND member_id=?4 AND instr(','||?5||',',','||edit_status||',')>0",
 params![next,out,key,m.id,allowed])?;
    ensure!(changed == 1, "已有处理记录或状态不允许，停止重复处理");
    Ok(())
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let db = recordings::open(root)?;
    let m = match args {
        [cmd, key, _] if cmd == "member" => profile::resolve(root, key)?,
        [cmd, key] if cmd == "use" => profile::resolve(root, key)?,
        _ => profile::current(root)?,
    };
    match args {
        [cmd, _] if cmd == "use" => {}
        [cmd] if cmd == "queue" => {}
        [cmd, _, hex] if cmd == "member" => profile::set_color(root, &m, hex, "user")?,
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
        [cmd, id] if cmd == "analyze" => return pipeline::analyze(root, &db, &m, id.parse()?),
        [cmd, flag, path]
            if cmd == "render" && matches!(flag.as_str(), "--confirmed" | "--next") =>
        {
            return pipeline::render(root, &db, &m, path, flag == "--next");
        }
        [cmd, hex, source] if cmd == "color" => profile::set_color(root, &m, hex, source)?,
        [cmd, id, file, kind, date] if cmd == "register" => {
            register(root, &db, &m, id.parse()?, file, kind, date)?
        }
        [cmd, id, action, rest @ ..] if cmd == "job" && rest.len() <= 1 => {
            change(
                &db,
                root,
                &m,
                id.parse()?,
                action,
                rest.first().map(String::as_str),
            )?;
            return profile::publish(root, &m, &db);
        }
        _ => bail!(
            "用法：use 姓名或ID | queue | color 色号 来源 | register 直播ID 文件名 类型 时间 | job 直播ID 操作 [目录]"
        ),
    }
    println!(
        "{} · {} · {} · {}  {}",
        m.group,
        m.team.as_deref().unwrap_or("队伍未提供"),
        m.name,
        m.id,
        profile::palette(root, &m)?
            .map(|v| v["main"].as_str().unwrap_or_default().to_owned())
            .unwrap_or_else(|| "应援色待补充".into())
    );
    recordings::report(root, &m)?;
    let fresh:i64=db.query_row("SELECT count(*) FROM recordings WHERE member_id=? AND status='downloaded' AND edit_status='pending'",[m.id],|r|r.get(0))?;
    println!("可开始分析 {fresh} 场");
    profile::publish(root, &m, &db)
}
