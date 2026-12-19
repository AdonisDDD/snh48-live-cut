use super::*;
use rusqlite::{Connection, OptionalExtension, params};

pub fn open(root: &Path) -> Result<Connection> {
    fs::create_dir_all(root.join("data"))?;
    let db = Connection::open(root.join("data/recordings.sqlite3"))?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(
        domain::readable_schema(version),
        "不支持的数据库版本，保留现状"
    );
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
    let tx = db.unchecked_transaction()?;
    let old: Option<(i64, String, bool, Option<i64>, bool)> = tx
        .query_row(
            "SELECT member_id,started_at,kind='电台',duration_sec,
          EXISTS(SELECT 1 FROM manual_sources WHERE live_id=recordings.live_id)
         FROM recordings WHERE live_id=?",
            [row.id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()?;
    if let Some((owner, start, radio, seconds, manual)) = old {
        ensure!(
            domain::replay_consistent(
                owner,
                row.uid.unwrap(),
                DateTime::parse_from_rfc3339(&start)? == row.start,
                radio == row.radio,
                seconds.zip(row.seconds).is_none_or(|(a, b)| a == b),
                manual
            ),
            "回放身份、时间、类型或时长冲突，或该 ID 已登记手工原件，保留旧记录"
        );
    }
    let changed=tx.execute("INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,duration_sec,filename)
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
    tx.commit()?;
    Ok(())
}

pub fn needs_download(db: &Connection, uid: i64, id: i64) -> Result<bool> {
    let (missing,state):(bool,String)=db.query_row("SELECT status<>'downloaded',edit_status FROM recordings WHERE member_id=? AND live_id=?",params![uid,id.to_string()],|r|Ok((r.get(0)?,r.get(1)?))).context("直播与成员不匹配")?;
    Ok(domain::needs_download(
        missing,
        state == "pending",
        state == "failed",
        state == "done",
        state == "skipped",
    ))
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
    let radio: bool = db.query_row(
        "SELECT kind='电台' FROM recordings WHERE live_id=? AND member_id=?",
        params![id.to_string(), uid],
        |r| r.get(0),
    )?;
    let source = ledger::safe(root, "Source")?;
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

        let stamp = ledger::identity(&path).unwrap_or_default(); // untracked read-only media may be hard-linked, never claim it
        if ledger::exists(
            db,
            "SELECT 1 FROM source_revisions WHERE member_id=? AND live_id=? AND stamp<>?",
            params![uid, id.to_string(), stamp],
        )? && verify_source(db, uid, id, &path).is_err()
        {
            state = "invalid";
            continue;
        }
        // 直播跨越断流时，已逐段核实的回放可能比直播清单短。
        // 同时核对已登记的修订身份。旧记录缺证据时重新检查媒体。
        let expected = {
            let measured:Option<i64>=db.query_row(
                "SELECT max(v.duration_ms) FROM verified_media v JOIN source_revisions s USING(live_id) WHERE v.live_id=?1 AND v.size_bytes=?2 AND s.stamp=?3",
                params![id.to_string(),path.metadata()?.len(),stamp],|r|r.get(0))?;
            measured.map(|ms| (ms + 500) / 1000).or(seconds)
        };
        if inspect(&path, id, expected, manual.as_ref() == Some(&file), radio).is_ok() {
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
        if reply::enabled() {
            reply::append(
                "items",
                json!({"live_id":id,"started_at":start,"kind":kind,"media_status":status,"edit_status":edit,"edited":edit=="done","skipped":edit=="skipped"}),
            );
        }
        println!("{id} {start} {kind} {title} {status} {edit}");
        let exported: i64 = db.query_row(
            "SELECT count(*) FROM local_exports WHERE member_id=? AND live_id=?",
            params![member.id, id],
            |r| r.get(0),
        )?;
        if exported > 0 {
            println!("已本地导出 {exported} 次，独立于投稿进度");
        }
        let mut dirs = db.prepare(
            "SELECT folder FROM local_tasks WHERE member_id=? AND live_id=? ORDER BY rowid",
        )?;
        for dir in dirs.query_map(params![member.id, id], |r| r.get::<_, String>(0))? {
            let folder = dir?;
            println!("本地任务 export status {folder}");
            reply::append("local_tasks", json!({"live_id":id,"folder":folder}));
        }
        let mut plans = db.prepare(
            "SELECT batch,plan FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
        )?;
        for plan in plans.query_map(params![member.id, id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?))
        })? {
            let (batch, path) = plan?;
            println!("批次 {batch} 方案 {}", path.as_deref().unwrap_or("待分析"));
        }
        if let Some(progress) = cut::get(&db, member.id, id.parse()?)? {
            progress.show();
        }
    }
    println!("本地共登记 {} 场", entries.len());
    Ok(())
}

pub fn register_source(
    db: &Connection,
    uid: i64,
    id: i64,
    path: &Path,
    origin: &str,
    replace: bool,
) -> Result<String> {
    use rusqlite::OptionalExtension;
    let key = id.to_string();
    let stamp = ledger::identity(path)?;
    let digest = ledger::digest(path)?;
    ensure!(stamp == ledger::identity(path)?, "素材核验中发生变化");
    let old: Option<String> = db
        .query_row(
            "SELECT digest FROM source_revisions WHERE member_id=? AND live_id=?",
            params![uid, key],
            |r| r.get(0),
        )
        .optional()?;
    if old.as_ref().is_some_and(|d| *d != digest) {
        ensure!(
            replace
                && !ledger::exists(
                    db,
                    "SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
                    params![uid, key]
                )?,
            "原片已变化，先核实来源和未结任务，确认后用 register … --replace"
        );
        db.execute("DELETE FROM verified_media WHERE live_id=?", [&key])?;
    }
    db.execute("INSERT INTO source_revisions VALUES(?,?,?,?,?,1) ON CONFLICT(member_id,live_id) DO UPDATE SET stamp=excluded.stamp,revision=revision+(digest<>excluded.digest),digest=excluded.digest,origin=excluded.origin",params![uid,key,digest,stamp,origin])?;
    Ok(digest)
}
pub fn verify_source(db: &Connection, uid: i64, id: i64, path: &Path) -> Result<String> {
    use rusqlite::OptionalExtension;
    let origin: Option<String> = db
        .query_row(
            "SELECT origin FROM source_revisions WHERE member_id=? AND live_id=?",
            params![uid, id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    register_source(
        db,
        uid,
        id,
        path,
        origin.as_deref().unwrap_or("existing"),
        false,
    )
}

pub fn single(root: &Path, key: &str, id: &str) -> Result<()> {
    let n: i64 = id.parse()?;
    ensure!(n > 0 && n.to_string() == id, "直播 ID 无效");
    let m = members::readonly(root, key)?;
    let path = ledger::safe(root, "data/recordings.sqlite3")?;
    let row = if path.try_exists()? {
        let db = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        ledger::rows(&db,"SELECT edit_status,status AS media_status,started_at,kind FROM recordings WHERE member_id=? AND live_id=?",params![m.id,id])?.pop()
    } else {
        None
    };
    let mut data =
        json!({"schema":1,"member_id":m.id.to_string(),"live_id":id,"found":row.is_some()});
    if let Some(row) = row {
        let (done, skipped) = domain::processed(
            row["edit_status"] == "done",
            row["edit_status"] == "skipped",
        );
        data["edited"] = json!(done);
        data["skipped"] = json!(skipped);
        data["next"] = json!(if done || skipped {
            "none"
        } else if row["edit_status"] == "editing" {
            "queue"
        } else if row["media_status"] == "downloaded" {
            "analyze"
        } else {
            "check_source"
        });
        data.as_object_mut()
            .unwrap()
            .extend(row.as_object().unwrap().clone());
    } else {
        data["edited"] = Value::Null;
        data["skipped"] = Value::Null;
        data["next"] = json!("list");
    }
    println!("{data}");
    reply::put(data);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_without_source_survives_migration_and_relisting() -> Result<()> {
        let root = Path::new(ROOT)
            .join(".tmp")
            .join(Uuid::new_v4().to_string());
        let db = open(&root)?;
        let mut row = Live {
            id: 42,
            uid: Some(7),
            start: DateTime::parse_from_rfc3339("2026-12-11T21:00:00+08:00")?,
            team: "Team".into(),
            radio: true,
            title: "测试".into(),
            seconds: None,
        };
        remember(&db, &row, "甲", "a.mp4")?;
        row.radio = false;
        assert!(remember(&db, &row, "甲", "b.mp4").is_err());
        row.radio = true;
        assert!(needs_download(&db, 7, row.id)?);
        db.execute_batch(
            "ALTER TABLE recordings ADD COLUMN file_hash TEXT;
             ALTER TABLE recordings ADD COLUMN size_bytes INTEGER;
             ALTER TABLE recordings ADD COLUMN mtime_ns INTEGER;
             CREATE UNIQUE INDEX recording_hash ON recordings(file_hash);
             UPDATE recordings SET edit_status='done', file_hash='old',edited_at='2026-12-18';",
        )?;
        drop(db);
        let db = open(&root)?;
        work::migrate(&db)?;
        remember(&db, &row, "甲", "b.mp4")?;
        assert_eq!(refresh(&db, &root, 7, row.id)?, "missing");
        assert!(!needs_download(&db, 7, row.id)?);
        assert_eq!(
            db.query_row("SELECT edited_at FROM recordings", [], |r| r
                .get::<_, String>(0))?,
            "2026-12-18"
        );
        assert_eq!(db.query_row("SELECT count(*) FROM pragma_table_info('recordings') WHERE name IN ('file_hash','mtime_ns','size_bytes')",[],|r|r.get::<_,i64>(0))?,0);
        assert_eq!(
            db.query_row("SELECT file_hash FROM legacy_recording_identity", [], |r| r
                .get::<_, String>(0))?,
            "old"
        );
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
            2
        );
        row.id += 1;
        remember(&db, &row, "甲", "c.mp4")?;
        assert!(needs_download(&db, 7, row.id)?);
        db.execute(
            "UPDATE recordings SET edit_status='skipped' WHERE live_id=?",
            [row.id.to_string()],
        )?;
        assert!(!needs_download(&db, 7, row.id)?);
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn member_conflict_cannot_transfer_a_recording() -> Result<()> {
        let root = Path::new(ROOT)
            .join(".tmp")
            .join(Uuid::new_v4().to_string());
        let db = open(&root)?;
        let mut row = Live {
            id: 42,
            uid: Some(1),
            start: DateTime::parse_from_rfc3339("2026-12-11T21:00:00+08:00")?,
            team: "Team".into(),
            radio: false,
            title: "测试".into(),
            seconds: None,
        };
        remember(&db, &row, "同名", "a.mp4")?;
        row.uid = Some(2);
        assert!(remember(&db, &row, "同名", "b.mp4").is_err());
        assert!(needs_download(&db, 2, 42).is_err());
        assert!(refresh(&db, &root, 2, 42).is_err());
        assert!(mark(&db, 2, 42, "failed", None).is_err());
        assert!(needs_download(&db, 1, 42)?);
        assert_eq!(
            db.query_row("SELECT filename FROM recordings", [], |r| r
                .get::<_, String>(0))?,
            "a.mp4"
        );
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
