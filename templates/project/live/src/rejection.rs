use super::*;
use ledger::{Job, exists};
use rusqlite::{Connection, params};

fn count(db: &Connection, batch: &str, live: &str) -> Result<usize> {
    Ok(db.query_row("SELECT count(*) FROM candidates c JOIN posts p USING(clip_id) WHERE c.batch=? AND c.live_id=? AND c.state='posted' AND p.state IN ('pending','public') AND p.zone_ok AND p.statement_ok AND p.season_ok AND p.error IS NULL",params![batch,live],|r|r.get(0))?)
}
// A late rejection only changes the count. Never displace another active review.
pub fn defer(db: &Connection, bv: &str) -> Result<()> {
    let Some(post)=ledger::rows(db,"SELECT p.member_id,p.live_id,p.version,p.clip_id,c.batch,c.position,c.state FROM posts p JOIN candidates c USING(clip_id) JOIN batch_jobs j ON c.batch=j.batch AND c.member_id=j.member_id AND c.live_id=j.live_id WHERE p.bvid=? AND p.state='rejected' AND j.closed=0 AND p.error IS NULL",[bv])?.pop() else{return Ok(())};
    let member = post["member_id"].as_i64().context("缺少成员")?;
    let live = post["live_id"].as_str().context("缺少场次")?;
    let Some(p) = cut::get(db, member, live.parse()?)? else {
        return Ok(());
    };
    let n = count(db, post["batch"].as_str().context("缺少批次")?, live)?;
    if p.phase != "posted" || post["version"] != p.version() {
        db.execute(
            "UPDATE cut_progress SET published=? WHERE member_id=? AND live_id=?",
            params![n, member, live],
        )?;
        return Ok(());
    }
    ensure!(
        p.bvid.as_deref() == Some(bv)
            && post["position"] == p.ordinal
            && post["state"] == "waiting",
        "退稿与当前条目不符"
    );
    let clip = post["clip_id"].as_str().context("缺少条目")?;
    db.execute(
        "UPDATE candidates SET state='posted' WHERE clip_id=?",
        [clip],
    )?;
    let repair = exists(
        db,
        "SELECT 1 FROM rejection_decisions WHERE replacement=?",
        [clip],
    )?;
    let next = domain::advance(p.ordinal, p.total, repair);
    if next == 0 {
        db.execute(
            "DELETE FROM cut_progress WHERE member_id=? AND live_id=?",
            params![member, live],
        )?;
        db.execute("UPDATE recordings SET edit_status='done',edited_at=datetime('now') WHERE member_id=? AND live_id=?",params![member,live])?;
    } else {
        db.execute("UPDATE cut_progress SET ordinal=?,phase='ready',bvid=NULL,published=? WHERE member_id=? AND live_id=?",params![next,n,member,live])?;
    }
    Ok(())
}
pub fn decide(db: &Connection, root: &Path, member: i64, bv: &str, action: &str) -> Result<()> {
    let (live,batch,pos,id,version,prior,replacement):(String,String,Option<usize>,String,String,Option<String>,Option<String>)=db.query_row("SELECT p.live_id,c.batch,c.position,p.clip_id,p.version,d.action,d.replacement FROM posts p JOIN candidates c USING(clip_id) LEFT JOIN rejection_decisions d USING(version) WHERE bvid=? AND p.member_id=? AND p.state='rejected' AND p.error IS NULL",params![bv,member],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).context("未找到当前成员身份已核实的退稿")?;
    let job = Job {
        db,
        root,
        member,
        live: &live,
    };
    ensure!(
        job.batch()?.id == batch && prior.as_deref() != Some("abandon"),
        "批次已结束或已放弃"
    );
    defer(db, bv)?;
    if let Some(new) = replacement {
        ensure!(action == "abandon", "已安排返修，请查 queue 和 plan show");
        ensure!(db.execute("DELETE FROM cut_progress WHERE member_id=? AND live_id=? AND phase IN ('ready','review') AND ordinal=(SELECT position FROM candidates WHERE clip_id=? AND state='waiting')",params![member,live,new])?==1,"仅可放弃尚未投稿的返修版本");
        db.execute(
            "UPDATE candidates SET state='skipped' WHERE clip_id=?",
            [new],
        )?;
        db.execute("UPDATE recordings SET edit_status='done',edited_at=datetime('now') WHERE member_id=? AND live_id=?",params![member,live])?;
    }
    db.execute("INSERT INTO rejection_decisions(version,action) VALUES(?,?) ON CONFLICT(version) DO UPDATE SET action=excluded.action",params![version,action])?;
    if action == "abandon" {
        println!("{bv} 已放弃返修，保留原投稿记录");
        return Ok(());
    }
    if exists(db, "SELECT 1 FROM cut_progress WHERE member_id=?", [member])? {
        println!("{bv} 已登记待返修，本成员当前任务完成后再执行 rejected revise {bv}");
        return Ok(());
    }
    plan::replacement(
        job,
        &id,
        pos.context("缺少原位置")?,
        &version,
        count(db, &batch, &live)?,
    )
}
