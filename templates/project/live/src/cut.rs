//! 逐条复核。每场只有一个游标，剪点、文案和字幕不进库。
//! 跨网络请求先落 submitting，崩溃后必须与创作中心对账。
use super::*;
use profile::Member;
use rusqlite::{Connection, OptionalExtension, params};

pub fn migrate(db: &Connection) -> Result<()> {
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
    total: usize,
    published: usize,
    phase: String,
    version: String,
    bvid: Option<String>,
    dir: String,
}

impl Progress {
    pub fn target(&self) -> String {
        format!("{}/{:02}-{}", self.dir, self.ordinal, self.version)
    }
    pub fn show(&self) {
        println!(
            "第 {}/{} 条 · 已核验 {} 条 · {}",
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
            p.phase == "ready",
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
) -> Result<Progress> {
    let tx = db.unchecked_transaction()?;
    ensure!(
        next(&tx, uid, id, total)? == ordinal,
        "进度已变化，请刷新队列"
    );
    let key = id.to_string();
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
    tx.commit()?;
    Ok(p)
}

fn transition(
    db: &Connection,
    uid: i64,
    id: i64,
    p: &Progress,
    phase: &str,
    bv: Option<&str>,
) -> Result<()> {
    let n=db.execute("UPDATE cut_progress SET phase=?,bvid=? WHERE member_id=? AND live_id=? AND ordinal=? AND phase=? AND version=?",
        params![phase,bv,uid,id.to_string(),p.ordinal,p.phase,p.version])?;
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
        if success { "review" } else { "ready" },
        None,
    )
}

fn advance(db: &Connection, uid: i64, id: i64, p: &Progress) -> Result<()> {
    ensure!(
        matches!(p.phase.as_str(), "review" | "posted"),
        "当前步骤不可结束"
    );
    let tx = db.unchecked_transaction()?;
    let key = id.to_string();
    let published = p.published + usize::from(p.phase == "posted");
    if p.ordinal == p.total {
        ensure!(tx.execute("DELETE FROM cut_progress WHERE member_id=? AND live_id=? AND phase=? AND version=?",
            params![uid,key,p.phase,p.version])?==1,"进度已变化");
        let state = if published == 0 { "skipped" } else { "done" };
        ensure!(tx.execute("UPDATE recordings SET edit_status=?,edited_at=datetime('now') WHERE member_id=? AND live_id=? AND edit_status='editing'",
            params![state,uid,key])?==1,"场次未在处理中");
        tx.commit()?;
        println!(
            "场次 {id} {state}，已核验 {published} 条，批次目录 {}",
            p.dir
        );
    } else {
        ensure!(
            tx.execute(
                "UPDATE cut_progress SET ordinal=ordinal+1,published=?,phase='ready',bvid=NULL
            WHERE member_id=? AND live_id=? AND phase=? AND version=?",
                params![published, uid, key, p.phase, p.version]
            )? == 1,
            "进度已变化"
        );
        tx.commit()?;
    }
    Ok(())
}

fn valid_bv(bv: &str) -> bool {
    bv.len() == 12 && bv.starts_with("BV") && bv.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn receipt(text: &str) -> Result<(String, Option<u64>)> {
    let data = text.rsplit_once("投稿成功 ").context("未取得投稿回执")?.1;
    let result: Value = serde_json::from_str(data.lines().next().unwrap_or_default())?;
    let bv = result["bvid"]
        .as_str()
        .filter(|s| valid_bv(s))
        .context("无有效 BV 号")?
        .to_owned();
    let aid = result["aid"]
        .as_u64()
        .or_else(|| result["aid"].as_str()?.parse().ok())
        .filter(|n| *n > 0);
    Ok((bv, aid))
}

fn submit(root: &Path, db: &Connection, uid: i64, id: i64, p: &Progress) -> Result<()> {
    ensure!(p.phase == "review", "当前不在待复核阶段，禁止重复投稿");
    let folder = root.join(p.target());
    let dirs = fs::read_dir(&folder)?.collect::<std::io::Result<Vec<_>>>()?;
    ensure!(
        dirs.len() == 1 && dirs[0].file_type()?.is_dir(),
        "请核实待审目录下的唯一成片包"
    );
    ensure!(
        recordings::refresh(db, root, uid, id)? == "downloaded",
        "原片不可用"
    );
    let (src, kind): (String, String) = db.query_row(
        "SELECT source_path,kind FROM recordings WHERE member_id=? AND live_id=?",
        params![uid, id.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut cmd = Command::new("python3");
    cmd.current_dir(root)
        .arg("submit.py")
        .arg(dirs[0].path())
        .arg("--recording")
        .arg(src)
        .args(["--kind", if kind == "电台" { "电台" } else { "直播" }]);
    cmd.arg("--check");
    ensure!(cmd.status()?.success(), "投稿预检失败");
    // 只在用户复核通过并指定当前版本后执行真实提交。
    cmd.args(["--submit"]);
    transition(db, uid, id, p, "submitting", None)?;
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    child
        .stdin
        .take()
        .context("投稿输入不可用")?
        .write_all("确认投稿\n".as_bytes())?;
    let out = child.wait_with_output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (bv, aid) = receipt(&text).context("投稿结果不明，先回查创作中心，切勿重投")?;
    if let Some(aid) = aid {
        println!("投稿回执 av{aid} {bv}");
    }
    let locked = get(db, uid, id)?.context("投稿进度缺失")?;
    ensure!(
        locked.version == p.version && locked.phase == "submitting",
        "投稿期间进度异常，请回查 {bv}"
    );
    transition(db, uid, id, &locked, "posted", Some(&bv))?;
    println!("已提交 {bv}，请核验分区及合集");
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
    let arg = value.unwrap_or_default();
    match action {
        "show" if value.is_none() => {}
        "revise" if p.phase == "review" && arg == p.version => {
            transition(db, uid, id, &p, "ready", None)?
        }
        "skip" if p.phase == "review" && arg == p.version => advance(db, uid, id, &p)?,
        "publish" if p.phase == "review" && arg == p.version => submit(root, db, uid, id, &p)?,
        "receipt" if p.phase == "submitting" && valid_bv(arg) => {
            transition(db, uid, id, &p, "posted", Some(arg))?
        }
        "unsubmitted" if p.phase == "submitting" && arg == p.version => {
            transition(db, uid, id, &p, "review", None)?
        }
        "recover" if p.phase == "rendering" && arg == p.version => {
            rendered(db, uid, id, &p, root.join(p.target()).is_dir())?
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
