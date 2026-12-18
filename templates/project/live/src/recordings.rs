use super::*;
use rusqlite::{Connection, params};

pub fn open(root: &Path) -> Result<Connection> {
    fs::create_dir_all(root.join("data"))?;
    let db = Connection::open(root.join("data/recordings.sqlite3"))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS recordings(
        live_id TEXT PRIMARY KEY NOT NULL, member_id INTEGER NOT NULL, member TEXT NOT NULL,
        started_at TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
        duration_sec INTEGER, filename TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'missing' CHECK(status IN ('missing','downloaded','invalid','failed')),
        source_path TEXT, checked_at TEXT,
        CHECK((status='downloaded')=(source_path IS NOT NULL))
    );
    CREATE TABLE IF NOT EXISTS verified_media(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id),
        size_bytes INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
        playlist_ms INTEGER NOT NULL, segments INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS by_member ON recordings(member,started_at);")?;
    work::migrate(&db)?;
    Ok(db)
}

pub fn remember(db: &Connection, row: &Live, name: &str, file: &str) -> Result<()> {
    ensure!(
        row.uid.is_some_and(|v| v > 0) && row.id > 0,
        "缺少有效的成员或直播 ID"
    );
    let changed=db.execute("INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,duration_sec,filename)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(live_id) DO UPDATE SET member=excluded.member,
        title=excluded.title,duration_sec=coalesce(excluded.duration_sec,duration_sec),
        filename=excluded.filename WHERE recordings.member_id=excluded.member_id",
        params![row.id.to_string(),row.uid,name,row.start.to_rfc3339(),if row.radio{"电台"}else{"视频"},row.title,row.seconds,file])?;
    ensure!(
        changed == 1,
        "直播 ID {} 与已登记的成员不一致，停止处理",
        row.id
    );
    Ok(())
}

pub fn needs_download(db: &Connection, uid: i64, id: i64) -> Result<bool> {
    db.query_row("SELECT status <> 'downloaded' AND edit_status IN ('pending','failed') FROM recordings WHERE member_id=? AND live_id=?",
        params![uid,id.to_string()],|r|r.get(0)).context("直播与成员不匹配")
}

pub fn mark(db: &Connection, uid: i64, id: i64, status: &str, file: Option<&str>) -> Result<()> {
    ensure!(db.execute("UPDATE recordings SET status=?1,source_path=?2,checked_at=datetime('now') WHERE live_id=?3 AND member_id=?4",
        params![status,file.map(|s|format!("Source/{s}")),id.to_string(),uid])?==1,"未登记的直播");
    Ok(())
}

pub fn refresh(db: &Connection, root: &Path, uid: i64, id: i64) -> Result<String> {
    let (filename,seconds,old,status,manual):(String,Option<i64>,Option<String>,String,Option<String>)=
        db.query_row("SELECT filename,duration_sec,source_path,status,(SELECT filename FROM manual_sources WHERE live_id=r.live_id)
            FROM recordings r WHERE live_id=?1 AND member_id=?2",
            params![id.to_string(),uid],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    let source = root.join("Source");
    let mut files = Vec::new();
    for file in [
        old.and_then(|s| s.strip_prefix("Source/").map(str::to_owned)),
        manual.clone(),
        Some(filename),
    ]
    .into_iter()
    .flatten()
    {
        if !files.contains(&file) {
            files.push(file)
        }
    }
    let mut state = if status == "failed" {
        "failed"
    } else {
        "missing"
    };
    for file in files {
        let path = source.join(component(&file)?);
        if !path.try_exists()? || path.is_symlink() || !path.is_file() {
            continue;
        }

        // 直播跨越断流时，已逐段核实的回放可能比直播清单短。
        // 仅对同 ID、同字节数的文件使用已核验的媒体时长。
        let expected =
            {
                let measured:Option<i64>=db.query_row(
                "SELECT max(duration_ms) FROM verified_media WHERE live_id=?1 AND size_bytes=?2",
                params![id.to_string(),path.metadata()?.len()],|r|r.get(0))?;
                measured.map(|ms| (ms + 500) / 1000).or(seconds)
            };
        if inspect(&path, id, expected, manual.as_ref() == Some(&file)).is_ok() {
            mark(db, uid, id, "downloaded", Some(&file))?;
            return Ok("downloaded".into());
        }
        state = "invalid";
    }
    mark(db, uid, id, state, None)?;
    Ok(state.into())
}

pub fn report(root: &Path, member: &profile::Member) -> Result<()> {
    let db = open(root)?;
    let mut stmt=db.prepare("SELECT live_id,started_at,kind,title,edit_status FROM recordings WHERE member_id=?1 ORDER BY started_at DESC")?;
    let entries = stmt
        .query_map([member.id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, start, kind, title, edit) in &entries {
        let status = refresh(&db, root, member.id, id.parse()?)?;
        println!("{id} {start} {kind} {title} {status} {edit}");
        if let Some(progress) = cut::get(&db, member.id, id.parse()?)? {
            progress.show();
        }
    }
    println!("本地共登记 {} 场", entries.len());
    Ok(())
}
