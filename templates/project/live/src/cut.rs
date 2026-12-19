// 逐条复核。每场只有一个游标，剪点、文案和字幕不进库。
// 跨网络请求先落 submitting，崩溃后必须与创作中心对账。
use super::*;
use domain::Phase;
use profile::Member;
impl Progress {
    pub fn stage(&self) -> Result<Phase> {
        Ok(match self.phase.as_str() {
            "ready" => Phase::Ready,
            "rendering" => Phase::Rendering,
            "review" => Phase::Review,
            "submitting" => Phase::Submitting,
            "posted" => Phase::Posted,
            _ => bail!("未知制作进度"),
        })
    }
}
use rusqlite::{Connection, OptionalExtension, params};

pub fn migrate(db: &Connection) -> Result<()> {
    db.execute_batch(include_str!("ledger.sql"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS cut_progress(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id),
        member_id INTEGER NOT NULL UNIQUE,
        total INTEGER NOT NULL CHECK(total>0),
        ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 1 AND total),
        published INTEGER NOT NULL DEFAULT 0,
        phase TEXT NOT NULL CHECK(phase IN ('ready','rendering','review','submitting','posted')),
        version TEXT NOT NULL,
        bvid TEXT,
        CHECK((phase='posted')=(bvid IS NOT NULL))
    );",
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
    ensure!(
        matches!(p.phase.as_str(), "review" | "posted"),
        "当前步骤不可结束"
    );
    let tx = db.unchecked_transaction()?;
    let key = id.to_string();
    if p.phase == "posted" {
        let checked = tx.query_row("SELECT state AS moderation,public_ok,zone_ok,statement_ok,season_ok,error IS NOT NULL AS failed
            FROM posts WHERE member_id=? AND live_id=? AND version=? AND bvid=?",
            params![uid,key,p.version,p.bvid],|r|domain::Publication::read(r,true))?;
        let checked = domain::checked(&checked);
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
    let published = p
        .published
        .checked_add(usize::from(p.phase == "posted"))
        .context("计数异常")?;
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
    let next = domain::advance(p.ordinal, p.total, repair);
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
        tx.commit()?;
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
        tx.commit()?;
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
) -> Result<()> {
    ensure!(p.phase == "review", "状态变化，禁止重投");
    ensure!(
        recordings::refresh(db, root, uid, id)? == "downloaded",
        "原片不可用"
    );
    let bv = posting::publish(db, root, uid, &id.to_string(), p.version())?;
    if let Some(bv) = bv {
        if advance_verified {
            let posted = get(db, uid, id)?.context("缺少已投稿状态")?;
            ensure!(
                posted.phase == "posted" && posted.bvid.as_deref() == Some(&bv),
                "回执已变化"
            );
            advance(db, uid, id, &posted)?;
            reply::put(json!({"verified":true,"next":"queue"}));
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
    if p.phase == "submitting" {
        reply::put(json!({"next":"reconcile_original_account","version":p.version()}));
    }
    let arg = value.unwrap_or_default();
    match action {
        "show" if value.is_none() => {}
        "revise" if p.phase == "review" && arg == p.version => {
            transition(db, uid, id, &p, Phase::Ready, false)?
        }
        "skip" if p.phase == "review" && arg == p.version => advance(db, uid, id, &p)?,
        "publish" if p.phase == "review" && arg == p.version => {
            submit(root, db, uid, id, &p, false)?
        }
        "unsubmitted" if p.phase == "submitting" && arg == p.version => {
            bail!(
                "提交结果不明，先按原账号对账。已投稿用 receipt，确认未产生稿件须登记核对依据并重新复核"
            )
        }
        "recover" if p.phase == "rendering" && arg == p.version => {
            let dest = ledger::safe(root, p.target())?;
            let found = dest.try_exists()?;
            ensure!(!found || dest.is_dir(), "成片路径被占用，保留现场");
            if found {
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
            }
            rendered(db, uid, id, &p, found)?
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
