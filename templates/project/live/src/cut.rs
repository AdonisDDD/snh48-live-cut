// 逐条复核。每场只有一个游标，剪点、文案和字幕不进库。
// 外层 submitting 保持互斥，恢复依据来自单次许可和持久化的提交边界。
use super::*;
use domain::Phase;
use profile::Member;
#[path = "../../../../scripts/domain/schema.rs"]
mod schema;
impl Phase {
    pub fn parse(s: &str) -> Result<Phase> {
        domain::protocol::phase(s).context("未知制作进度")
    }
}
use rusqlite::{Connection, OptionalExtension, params};

pub fn migrate(db: &Connection) -> Result<()> {
    schema::route(
        db,
        db.is_autocommit(),
        |db| {
            schema::owned(
                db,
                |db| {
                    let tx = db.unchecked_transaction()?;
                    ensure!(!tx.is_autocommit(), "未进入迁移事务");
                    Ok(tx)
                },
                |tx, sql, column| probe_schema(tx, sql, column),
                |tx, task| execute_schema(tx, task),
                |tx| Ok(tx.commit()?),
            )
        },
        probe_schema,
        execute_schema,
    )
}

fn probe_schema(db: &Connection, sql: &str, column: usize) -> Result<bool> {
    Ok(db.query_row(sql, [], |row| row.get(column))?)
}

fn execute_schema(db: &Connection, task: schema::Task) -> Result<()> {
    match task {
        schema::Task::Sql(sql) => Ok(db.execute_batch(sql)?),
        schema::Task::Rename => rename_history(db),
        schema::Task::Restore => restore_history(db),
    }
}

// The old UNIQUE(version) allowed no successor even after a proven
// non-submission. Keep all old attempts and permits, including spent ones.
fn rename_history(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS uploader_permits(
            attempt TEXT PRIMARY KEY REFERENCES submission_attempts(attempt), request_hash TEXT NOT NULL, consumed INTEGER NOT NULL DEFAULT 0);")?;
    db.execute_batch(
        "SAVEPOINT renew_schema;
            ALTER TABLE submission_attempts RENAME TO previous_attempts;
            ALTER TABLE uploader_permits RENAME TO previous_permits;",
    )?;
    Ok(())
}

fn restore_history(db: &Connection) -> Result<()> {
    db.execute_batch(
        "INSERT INTO submission_attempts(attempt,version,uid,started,result,evidence,resolved)
            SELECT attempt,version,uid,started,result,evidence,resolved FROM previous_attempts;
            INSERT INTO uploader_permits(attempt,request_hash,consumed)
            SELECT attempt,request_hash,consumed FROM previous_permits;",
    )?;
    ensure!(db.query_one("SELECT (SELECT count(*) FROM pragma_table_info('previous_attempts')) AS attempts,
            (SELECT count(*) FROM pragma_table_info('previous_permits')) AS permits,
            (SELECT count(*) FROM sqlite_schema WHERE tbl_name IN ('previous_attempts','previous_permits') AND type IN ('index','trigger') AND sql IS NOT NULL) AS custom,
            NOT EXISTS(
            SELECT attempt,version,uid,started,result,evidence,resolved FROM previous_attempts EXCEPT
            SELECT attempt,version,uid,started,result,evidence,resolved FROM submission_attempts)
            AND NOT EXISTS(SELECT attempt,request_hash,consumed FROM previous_permits EXCEPT
            SELECT attempt,request_hash,consumed FROM uploader_permits) AS unchanged",[],|r|Ok(domain::delivery::migrate(
                r.get("attempts")?,r.get("permits")?,r.get("custom")?,r.get("unchanged")?)))?,"投稿历史迁移核对失败，保留现场");
    db.execute_batch(
        "DROP TABLE previous_permits;
            DROP TABLE previous_attempts;
            RELEASE renew_schema;",
    )?;
    Ok(())
}

#[derive(Debug)]
pub struct Progress {
    pub ordinal: usize,
    pub(crate) total: usize,
    published: usize,
    pub(crate) phase: String,
    version: String,
    pub(crate) bvid: Option<String>,
    dir: String,
}

impl Progress {
    pub fn stage(&self) -> Result<Phase> {
        Phase::parse(&self.phase)
    }
    pub fn version(&self) -> &str {
        &self.version
    }
    pub fn target(&self) -> String {
        format!("{}/{:02}-{}", self.dir, self.ordinal, self.version)
    }
    pub fn show(&self) {
        println!(
            "第 {}/{} 条 · 提交信息已核实 {} 条 · {}",
            self.ordinal, self.total, self.published, self.phase
        );
        if self.phase != "ready" {
            println!("版本号 {}  目录 {}", self.version, self.target());
        }
        if let Some(bv) = &self.bvid {
            println!("待核验 {bv}");
        }
    }
}

pub fn get(db: &Connection, uid: i64, id: i64) -> Result<Option<Progress>> {
    Ok(db
        .query_row(
            "SELECT ordinal,total,published,phase,version,bvid,output_dir
        FROM cut_progress JOIN recordings USING(live_id,member_id) WHERE member_id=? AND live_id=?",
            params![uid, id.to_string()],
            |r| {
                Ok(Progress {
                    ordinal: r.get(0)?,
                    total: r.get(1)?,
                    published: r.get(2)?,
                    phase: r.get(3)?,
                    version: r.get(4)?,
                    bvid: r.get(5)?,
                    dir: r.get(6)?,
                })
            },
        )
        .optional()?)
}

pub fn active(db: &Connection, uid: i64, id: i64) -> Result<bool> {
    Ok(get(db, uid, id)?.is_some())
}

pub fn next(db: &Connection, uid: i64, id: i64, total: usize) -> Result<usize> {
    if let Some(p) = get(db, uid, id)? {
        ensure!(
            domain::transition(p.stage()?, Phase::Rendering, false, false, false),
            "当前为 {}，请先处理第 {} 条",
            p.phase,
            p.ordinal
        );
        ensure!(p.total == total, "中途不能更改候选总数或顺序");
        Ok(p.ordinal)
    } else {
        ensure!(
            !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?)",
                [uid],
                |r| r.get::<_, bool>(0)
            )?,
            "该成员已有逐条任务，请先用 queue 恢复"
        );
        Ok(1)
    }
}

pub fn reserve(
    db: &Connection,
    uid: i64,
    id: i64,
    total: usize,
    ordinal: usize,
    identity: (&str, i64),
) -> Result<Progress> {
    let tx = db.unchecked_transaction()?;
    ensure!(
        next(&tx, uid, id, total)? == ordinal,
        "进度已变化，请刷新队列"
    );
    let key = id.to_string();
    ensure!(tx.query_row("SELECT EXISTS(SELECT 1 FROM candidates c JOIN batch_jobs j USING(batch,member_id,live_id)
        WHERE member_id=? AND live_id=? AND closed=0 AND clip_id=? AND revision=? AND position=? AND state='waiting')",
        params![uid,key,identity.0,identity.1,ordinal],|r|r.get::<_,bool>(0))?,"候选身份、修订或顺序不一致");
    let version = Uuid::new_v4().to_string();
    if ordinal == 1 && !active(&tx, uid, id)? {
        let dir = format!("Export/{uid}/{id}-{}", Uuid::new_v4());
        let n=tx.execute("UPDATE recordings SET edit_status='editing',output_dir=? WHERE member_id=? AND live_id=?
            AND edit_status IN ('pending','review','failed') AND status='downloaded'",params![dir,uid,key])?;
        ensure!(n == 1, "该场不属于当前成员、原片缺失或已处理");
        tx.execute("INSERT INTO cut_progress(member_id,live_id,total,ordinal,phase,version) VALUES(?,?,?,1,'rendering',?)",params![uid,key,total,version])?;
    } else {
        ensure!(tx.execute("UPDATE cut_progress SET phase='rendering',version=? WHERE member_id=? AND live_id=? AND phase='ready'",params![version,uid,key])?==1,"当前不可渲染");
    }
    let p = get(&tx, uid, id)?.context("创建进度失败")?;
    tx.execute(
        "INSERT INTO render_versions(version,clip_id,folder) VALUES(?,?,?)",
        params![p.version, identity.0, p.target()],
    )?;
    tx.commit()?;
    Ok(p)
}

pub(crate) fn transition(
    db: &Connection,
    uid: i64,
    id: i64,
    p: &Progress,
    target: Phase,
    reconciled: bool,
) -> Result<()> {
    let recorded = ledger::exists(db, "SELECT 1 FROM posts WHERE version=?", [p.version()])?;
    ensure!(
        domain::transition(p.stage()?, target, reconciled, recorded, false),
        "不允许的版本回退或已有回执"
    );
    let phase = match target {
        Phase::Review => "review",
        Phase::Ready => "ready",
        _ => bail!("恢复目标无效"),
    };
    let n=db.execute("UPDATE cut_progress SET phase=?,bvid=? WHERE member_id=? AND live_id=? AND ordinal=? AND phase=? AND version=?",
        params![phase,Option::<&str>::None,uid,id.to_string(),p.ordinal,p.phase,p.version])?;
    ensure!(n == 1, "进度已变化，请刷新队列");
    Ok(())
}

pub fn rendered(db: &Connection, uid: i64, id: i64, p: &Progress, success: bool) -> Result<()> {
    ensure!(p.phase == "rendering", "没有渲染中的任务");
    transition(
        db,
        uid,
        id,
        p,
        if success { Phase::Review } else { Phase::Ready },
        false,
    )
}

fn advance(db: &Connection, uid: i64, id: i64, p: &Progress) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    finish(&tx, uid, id, p, None)?;
    Ok(tx.commit()?)
}
pub(crate) fn finish(
    tx: &Connection,
    uid: i64,
    id: i64,
    p: &Progress,
    rejected_count: Option<usize>,
) -> Result<()> {
    ensure!(
        matches!(p.phase.as_str(), "review" | "posted"),
        "当前步骤不可结束"
    );
    let key = id.to_string();
    let rejected = rejected_count.is_some();
    let mut verified = false;
    if p.phase == "posted" && !rejected {
        let checked = tx.query_row("SELECT state AS moderation,public_ok,zone_ok,statement_ok,season_ok,error IS NOT NULL AS failed,
            EXISTS(SELECT 1 FROM season_tasks t WHERE t.bvid=posts.bvid AND t.target=posts.target AND t.status!='verified') AS deferred
            FROM posts WHERE member_id=? AND live_id=? AND version=? AND bvid=?",
            params![uid,key,p.version,p.bvid],|r|Ok(domain::delivery::progress(&domain::Publication::read(r,true)?,r.get("deferred")?)))?;
        verified = checked;
        ensure!(
            domain::transition(p.stage()?, Phase::Ready, false, p.bvid.is_some(), checked),
            "尚未核实平台状态、分区、声明或合集，禁止推进"
        );
    }
    ensure!(
        tx.execute(
            "UPDATE candidates SET state=? WHERE member_id=? AND live_id=? AND position=?
        AND state='waiting' AND clip_id=(SELECT clip_id FROM render_versions WHERE version=?)",
            params![
                if p.phase == "posted" {
                    "posted"
                } else {
                    "skipped"
                },
                uid,
                key,
                p.ordinal,
                p.version
            ]
        )? == 1,
        "当前候选身份缺失或已处理，请先对账"
    );
    // 已完成场次只重做指定退稿，后面的条目已经处理过。
    let repair: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM rejection_decisions d JOIN render_versions v
            ON v.clip_id=d.replacement WHERE v.version=?)",
        [&p.version],
        |r| r.get(0),
    )?;
    if repair && p.phase == "review" {
        tx.execute(
            "UPDATE rejection_decisions SET action='abandon'
             WHERE replacement=(SELECT clip_id FROM render_versions WHERE version=?)",
            [&p.version],
        )?;
    }
    let (next, published) = domain::finish_step(
        p.stage()?,
        p.ordinal,
        p.total,
        repair,
        p.bvid.is_some(),
        verified,
        domain::PriorPosts {
            published: rejected_count.unwrap_or(p.published),
            rejected,
        },
    )
    .context("回执未核实、结束状态冲突或计数异常")?;
    if next == 0 {
        ensure!(tx.execute("DELETE FROM cut_progress WHERE member_id=? AND live_id=? AND phase=? AND version=?",
            params![uid,key,p.phase,p.version])?==1,"进度已变化");
        let submitted: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM candidates c JOIN batch_jobs b USING(batch,member_id,live_id)
                WHERE c.member_id=? AND c.live_id=? AND b.closed=0 AND c.state='posted')",
            params![uid, key],
            |r| r.get(0),
        )?;
        let state = if submitted { "done" } else { "skipped" };
        ensure!(tx.execute("UPDATE recordings SET edit_status=?,edited_at=datetime('now') WHERE member_id=? AND live_id=? AND edit_status='editing'",
            params![state,uid,key])?==1,"场次未在处理中");
        println!(
            "场次 {id} {state}，提交信息已核实 {published} 条，批次目录 {}",
            p.dir
        );
    } else {
        ensure!(
            tx.execute(
                "UPDATE cut_progress SET ordinal=?,published=?,phase='ready',bvid=NULL
            WHERE member_id=? AND live_id=? AND phase=? AND version=?",
                params![next, published, uid, key, p.phase, p.version]
            )? == 1,
            "进度已变化"
        );
    }
    Ok(())
}

pub fn recover_receipt(
    root: &Path,
    db: &Connection,
    uid: i64,
    id: i64,
    bv: &str,
    aid: Option<&str>,
) -> Result<()> {
    let p = get(db, uid, id)?.context("无进行中的逐条任务，先查 queue")?;
    ensure!(p.phase == "submitting", "只有提交结果不明的版本可补回执");
    posting::recover(db, root, uid, &id.to_string(), p.version(), bv, aid)?;
    if let Some(p) = get(db, uid, id)? {
        reply::put(
            json!({"phase":p.phase,"version":domain::current_version(p.stage()?).then_some(p.version()),"ordinal":p.ordinal,"total":p.total}),
        );
        p.show();
    }
    Ok(())
}

pub(crate) fn submit(
    root: &Path,
    db: &Connection,
    uid: i64,
    id: i64,
    p: &Progress,
    advance_verified: bool,
    run: Option<&posting::DirectRun>,
) -> Result<()> {
    let retry = p.phase == "submitting";
    if !retry {
        ensure!(p.phase == "review", "状态变化，禁止重投");
        ensure!(
            recordings::refresh(db, root, uid, id)? == "downloaded",
            "原片不可用"
        );
    }
    let bv = posting::publish(db, root, uid, &id.to_string(), p.version(), run, retry)?;
    if let Some(bv) = bv {
        if advance_verified {
            let posted = get(db, uid, id)?.context("缺少已投稿状态")?;
            ensure!(
                posted.phase == "posted" && posted.bvid.as_deref() == Some(&bv),
                "回执已变化"
            );
            advance(db, uid, id, &posted)?;
            reply::put(
                json!({"phase":if posted.ordinal==posted.total{"done"}else{"ready"},"archive_verified":true,
                    "verified":ledger::exists(db,"SELECT 1 FROM posts WHERE bvid=? AND season_ok=1",[&bv])?,"next":"queue"}),
            );
        } else {
            println!("已提交 {bv}，核对结果后用 verified 继续");
        }
    }
    Ok(())
}

pub fn run(
    root: &Path,
    db: &Connection,
    m: &Member,
    id: i64,
    action: &str,
    value: Option<&str>,
) -> Result<()> {
    let uid = m.id;
    if action == "cleaned" && value.is_none() {
        let key = id.to_string();
        ensure!(!db.query_row("SELECT EXISTS(SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0)",
                params![uid,key],|r| r.get::<_,bool>(0))?,"本批需先执行 cleanup，不能跳过保护检查");
        let dir:Option<String>=db.query_row("SELECT output_dir FROM recordings WHERE member_id=? AND live_id=? AND edit_status IN ('done','skipped')",
            params![uid,key],|r|r.get(0)).context("场次未结束，不能结清")?;
        if let Some(path) = dir {
            ensure!(!root.join(&path).try_exists()?, "成片目录仍存在，保留路径");
            ensure!(db.execute("UPDATE recordings SET output_dir=NULL WHERE member_id=? AND live_id=? AND output_dir=? AND edit_status IN ('done','skipped')",params![uid,key,path])?==1,"场次状态已变化");
        }
        recordings::refresh(db, root, uid, id)?;
        return Ok(());
    }
    let p = get(db, uid, id)?.context("无进行中的逐条任务，先查 queue")?;
    reply::put(json!({"live_id":id.to_string(),"next":"queue"}));
    if p.phase == "submitting"
        && let Ok(e) = posting::evidence(db, p.version())
    {
        let (stage, next) = domain::delivery::advice(e.state());
        reply::put(json!({"next":next,"delivery":stage,"failure":e.reason,"version":p.version()}));
    }
    let arg = value.unwrap_or_default();
    match action {
        "restore" | "recover-receipt" if p.phase == "submitting" && arg == p.version() => {
            posting::restore(
                db,
                root,
                uid,
                &id.to_string(),
                arg,
                action == "recover-receipt",
            )?;
        }
        "show" if value.is_none() => {
            if p.phase == "review" {
                let live = id.to_string();
                let scan = keywords::Scan::load(db, root, uid, &live)?;
                if scan.enabled() {
                    let job = ledger::Job {
                        db,
                        root,
                        member: uid,
                        live: &live,
                    };
                    scan.check(&plan::pending_clip(job, p.version(), p.ordinal)?, false)?
                        .report();
                }
            }
        }
        "revise" if p.phase == "review" && arg == p.version => {
            transition(db, uid, id, &p, Phase::Ready, false)?
        }
        "skip" if p.phase == "review" && arg == p.version => advance(db, uid, id, &p)?,
        "publish" | "retry" if domain::delivery::command(action, &p.phase) && arg == p.version => {
            submit(root, db, uid, id, &p, false, None)?
        }
        "unsubmitted" if p.phase == "submitting" && arg == p.version => {
            bail!(
                "先按 queue 核对证据。明确未提交可先用 retry 版本号 --check，提交不明先按原账号对账。"
            )
        }
        "recover" if p.phase == "rendering" && arg == p.version => {
            let dest = ledger::safe(root, p.target())?;
            let found = dest.try_exists()?;
            ensure!(!found || dest.is_dir(), "成片路径被占用，保留现场");
            let mut eligible = false;
            let mut owned = false;
            if found {
                let live = id.to_string();
                let job = ledger::Job {
                    db,
                    root,
                    member: uid,
                    live: &live,
                };
                let clip = plan::pending_clip(job, p.version(), p.ordinal)?;
                ledger::produced(
                    db,
                    root,
                    uid,
                    id,
                    ledger::Product::Output {
                        dir: &p.target(),
                        version: p.version(),
                    },
                )?;
                owned = true;
                eligible = watch::reviewable(job, &clip)?;
                if !eligible {
                    eprintln!("已按完成凭据保留原产物，观看或规则依据不足，退回待修订");
                    reply::put(json!({"retained_output":true,"watch_revision_required":true}));
                }
            }
            let review = domain::viewing::recover_review(found, owned, eligible)
                .context("成片归属未确认")?;
            rendered(db, uid, id, &p, review)?
        }
        "verified" if p.phase == "posted" && p.bvid.as_deref() == Some(arg) => {
            advance(db, uid, id, &p)?
        }
        _ => bail!("操作、阶段、版本号或 BV 号不匹配，请先 cut {id} show"),
    }
    if let Some(p) = get(db, uid, id)? {
        p.show();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Result<(std::path::PathBuf, Connection, Member)> {
        let root = Path::new(ROOT)
            .join(".tmp")
            .join(Uuid::new_v4().to_string());
        let db = recordings::open(&root)?;
        let m = Member {
            id: 7,
            name: "测试".into(),
            group: "团".into(),
            team: None,
        };
        db.execute_batch("INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,filename,status,source_path)
            VALUES('42',7,'测试','2026-12-11T21:00:00+08:00','电台','A','a.mp4','downloaded','Source/a.mp4'),
                  ('43',7,'测试','2026-12-11T22:00:00+08:00','视频','B','b.mp4','downloaded','Source/b.mp4');")?;
        db.execute_batch("INSERT INTO batch_jobs(batch,member_id,live_id,created,revision) VALUES('test',7,'42',1,1);
          INSERT INTO candidates VALUES('a','test',7,'42',1,'one','waiting'),('b','test',7,'42',2,'two','waiting');")?;
        Ok((root, db, m))
    }

    #[test]
    fn interruption_never_claims_manual_files() -> Result<()> {
        let (root, db, m) = fixture()?;
        let p = reserve(&db, 7, 42, 2, 1, ("a", 1))?;
        let path = root.join(p.target()).join("01-手工");
        fs::create_dir_all(&path)?;
        for file in ["视频.mp4", "封面.jpg"] {
            fs::write(path.join(file), b"kept!")?;
        }
        assert!(run(&root, &db, &m, 42, "recover", Some(p.version())).is_err());
        assert_eq!(get(&db, 7, 42)?.unwrap().phase, "rendering");
        assert!(!ledger::exists(&db, "SELECT 1 FROM generated_files", [])?);
        assert_eq!(fs::read(path.join("视频.mp4"))?, b"kept!");
        fs::rename(root.join(p.target()), root.join("external"))?;
        run(&root, &db, &m, 42, "recover", Some(p.version()))?;
        assert_eq!(get(&db, 7, 42)?.unwrap().phase, "ready");
        assert_eq!(fs::read(root.join("external/01-手工/封面.jpg"))?, b"kept!");
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn revision_resume_and_final_cleanup() -> Result<()> {
        let (root, db, m) = fixture()?;
        let p = reserve(&db, 7, 42, 2, 1, ("a", 1))?;
        rendered(&db, 7, 42, &p, true)?;
        assert!(next(&db, 7, 42, 2).is_err());
        assert!(next(&db, 7, 43, 1).is_err());
        assert!(work::change(&db, &root, &m, 42, "reset", None).is_err());
        assert!(run(&root, &db, &m, 42, "cleaned", None).is_err());
        run(&root, &db, &m, 42, "revise", Some(&p.version))?;
        let revised = reserve(&db, 7, 42, 2, 1, ("a", 1))?;
        assert_ne!(p.version, revised.version);
        rendered(&db, 7, 42, &revised, true)?;
        assert!(run(&root, &db, &m, 42, "publish", Some(&p.version)).is_err());
        let version = get(&db, 7, 42)?.unwrap();
        assert_eq!(
            db.execute(
                "UPDATE cut_progress SET phase='submitting' WHERE version=? AND phase='review'",
                [version.version()]
            )?,
            1
        );
        drop(db);
        let db = recordings::open(&root)?;
        assert!(run(&root, &db, &m, 42, "publish", Some(&version.version)).is_err());
        assert!(run(&root, &db, &m, 42, "skip", Some(&version.version)).is_err());
        let bv = concat!("BV1", "abcdefghj");
        let submitting = get(&db, 7, 42)?.unwrap();
        assert_eq!(db.execute("UPDATE cut_progress SET phase='posted',bvid=? WHERE version=? AND phase='submitting'",params![bv,submitting.version()])?,1);
        assert!(run(&root, &db, &m, 42, "verified", Some(bv)).is_err());
        db.execute(
            "INSERT INTO review_seals VALUES(?,'9','{}',1)",
            [&version.version],
        )?;
        db.execute("INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,title,submitted,zone_ok,statement_ok,season_ok,state)
            VALUES(?,'9',7,'42','a',?,'test',1,1,1,1,'pending')",params![version.version,bv])?;
        assert!(
            run(
                &root,
                &db,
                &m,
                42,
                "verified",
                Some(concat!("BV1", "000000000"))
            )
            .is_err()
        );
        run(&root, &db, &m, 42, "verified", Some(bv))?;
        assert_eq!(next(&db, 7, 42, 2)?, 2);
        assert!(next(&db, 7, 42, 1).is_err());
        let last = reserve(&db, 7, 42, 2, 2, ("b", 1))?;
        rendered(&db, 7, 42, &last, true)?;
        run(&root, &db, &m, 42, "skip", Some(&last.version))?;
        assert!(!active(&db, 7, 42)?);
        assert!(run(&root, &db, &m, 42, "cleaned", None).is_err());
        db.execute("UPDATE batch_jobs SET closed=1", [])?;
        run(&root, &db, &m, 42, "cleaned", None)?;
        assert_eq!(db.query_row("SELECT count(*) FROM recordings WHERE live_id='42' AND edit_status='done' AND status='missing' AND output_dir IS NULL",[],|r|r.get::<_,i64>(0))?,1);
        assert!(!recordings::needs_download(&db, 7, 42)?);
        assert!(reserve(&db, 7, 42, 2, 1, ("a", 1)).is_err());
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn no_success_or_all_skipped() -> Result<()> {
        let (root, db, m) = fixture()?;
        assert!(reserve(&db, 8, 42, 1, 1, ("a", 1)).is_err());
        let p = reserve(&db, 7, 42, 1, 1, ("a", 1))?;
        rendered(&db, 7, 42, &p, false)?;
        assert_eq!(next(&db, 7, 42, 1)?, 1);
        let retry = reserve(&db, 7, 42, 1, 1, ("a", 1))?;
        rendered(&db, 7, 42, &retry, true)?;
        run(&root, &db, &m, 42, "skip", Some(&retry.version))?;
        assert_eq!(
            db.query_row(
                "SELECT edit_status FROM recordings WHERE live_id='42'",
                [],
                |r| r.get::<_, String>(0)
            )?,
            "skipped"
        );
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
