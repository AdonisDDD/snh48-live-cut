use super::*;
use ledger::{Batch, Job, exists, safe};
use rusqlite::{Connection, params};

pub struct Revision {
    pub path: String,
    pub ordinal: usize,
    pub number: i64,
    pub finished: bool,
}
struct Candidate {
    id: String,
    hash: String,
    state: String,
    pos: usize,
}
// Legacy manifests hash compact sorted JSON with padded decimal exponents.
struct Canonical;
impl serde_json::ser::Formatter for Canonical {
    fn write_f64<W: std::io::Write + ?Sized>(
        &mut self,
        w: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        let text = value.to_string();
        if value != 0.0 && !(1e-4..1e16).contains(&value.abs()) {
            let scientific = format!("{value:e}");
            let (mantissa, exp) = scientific
                .split_once('e')
                .expect("finite scientific notation");
            let power = exp.parse::<i32>().expect("decimal exponent");
            write!(w, "{mantissa}e{power:+03}")
        } else if value.fract() == 0.0 {
            write!(w, "{text}.0")
        } else {
            w.write_all(text.as_bytes())
        }
    }
}
pub(crate) fn signature(clip: &Value) -> Result<String> {
    let mut data = clip.as_object().context("候选须为对象")?.clone();
    data.remove("clip_id");
    let mut bytes = Vec::new();
    serde::Serialize::serialize(
        &data,
        &mut serde_json::Serializer::with_formatter(&mut bytes, Canonical),
    )?;
    Ok(crate::integrity::hash(&bytes))
}

// Numeric JSON lexemes are preserved by arbitrary_precision. Accept exact
// nanoseconds, including exponent notation. Never round across a cut boundary.
pub fn nanos(v: &Value) -> Result<i64> {
    let text = v.as_number().context("时间须是非负秒数")?.as_str();
    ensure!(text.len() <= 128 && !text.starts_with('-'), "时间超出范围");
    let (mantissa, exponent) = if let Some((a, b)) = text.split_once(['e', 'E']) {
        (a, b.parse::<i32>()?)
    } else {
        (text, 0)
    };
    ensure!((-128..=128).contains(&exponent), "时间指数超限");
    let (whole, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{frac}");
    let scale = 9 + exponent - frac.len() as i32;
    let trim = if scale < 0 { (-scale) as usize } else { 0 };
    let n = digits.len().saturating_sub(trim);
    ensure!(
        digits[n..].bytes().all(|b| b == b'0'),
        "时间精度不能细于纳秒"
    );
    let mut normalized = digits.into_bytes();
    normalized.truncate(n);
    if normalized.is_empty() {
        normalized.push(b'0');
    }
    normalized.resize(normalized.len() + scale.max(0) as usize, b'0');
    domain::decimal(&normalized).context("时间溢出")
}
pub fn range(pair: &Value, limit: i64) -> Result<(i64, i64)> {
    ensure!(
        pair.as_array().is_some_and(|p| p.len() == 2),
        "每段须为 [起点秒数, 终点秒数]"
    );
    let (a, b) = (nanos(&pair[0])?, nanos(&pair[1])?);
    ensure!(domain::valid(a, b, limit), "剪点超出原片或不足 0.05 秒");
    Ok((a, b))
}
pub fn valid(pair: &Value) -> Result<()> {
    range(pair, i64::MAX).map(|_| ())
}
pub fn validate(clips: &[Value]) -> Result<()> {
    let mut titles = HashSet::new();
    for (i, clip) in clips.iter().enumerate() {
        let title = component(clip["title"].as_str().context("候选缺少标题")?)?;
        ensure!(
            title.trim() == title && !matches!(title, "." | "..") && titles.insert(title),
            "标题无效或重复"
        );
        if let Some(lines) = clip.get("lines") {
            let mut previous = 0;
            for line in lines.as_array().context("lines 应为数组")? {
                let (a, b) = (nanos(&line[0])?, nanos(&line[1])?);
                let text = line[2].as_str().context("字幕缺少正文")?;
                ensure!(
                    domain::caption_range(a, b, previous, i64::MAX) && !text.trim().is_empty(),
                    "第 {} 条字幕为空、乱序、重叠或区间无效",
                    i + 1
                );
                ensure!(line.get(3).is_none_or(|k|k.is_null() || k.as_str().is_some_and(|s|text.contains(s))),"高亮短语不在字幕中");
                previous = b;
            }
        }
        for (part, pair) in clip["parts"]
            .as_array()
            .filter(|a| !a.is_empty())
            .context("parts 须为非空片段列表")?
            .iter()
            .enumerate()
        {
            valid(pair).with_context(|| format!("第 {} 条第 {} 段剪点无效", i + 1, part + 1))?;
        }
    }
    Ok(())
}

fn save(job: Job, b: &Batch, plan: &Value) -> Result<String> {
    let Job {
        db,
        root,
        live,
        member,
    } = job;
    let revision = b.revision.checked_add(1).context("修订号超出范围")?;
    let rel = format!(
        ".tmp/cuts/{}/{live}-{revision}-{}.json",
        b.id,
        Uuid::new_v4().simple()
    );
    let path = safe(root, &rel)?;
    let mut out = fs::File::create_new(&path)?;
    let result = (|| -> Result<()> {
        let mut saved = plan.clone();
        saved["revision"] = json!(revision);
        serde_json::to_writer_pretty(&mut out, &saved)?;
        out.sync_all()?;
        job.track(&b.id, &rel, "plan", "")?;
        ensure!(db.execute("UPDATE batch_jobs SET plan=?,revision=? WHERE batch=? AND member_id=? AND live_id=? AND revision=?",params![rel,revision,b.id,member,live,b.revision])?==1,"修订冲突");
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result?;
    Ok(rel)
}
pub fn prepare(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    plan: &mut Value,
    amend: bool,
) -> Result<Revision> {
    let tx = db.unchecked_transaction()?;
    let rev = update(
        Job {
            db: &tx,
            root,
            member,
            live,
        },
        plan,
        amend,
    )?;
    tx.commit()?;
    Ok(rev)
}
fn update(job: Job, plan: &mut Value, amend: bool) -> Result<Revision> {
    let Job {
        db,
        root,
        member,
        live,
    } = job;
    ensure!(
        plan["member_id"].as_str() == Some(member.to_string().as_str()) && plan["live_id"] == live,
        "方案的成员或场次不符"
    );
    let submitted = plan
        .get("revision")
        .map(|r| r.as_i64().context("修订号无效"))
        .transpose()?;
    let clips = plan["clips"]
        .as_array_mut()
        .filter(|a| amend || !a.is_empty())
        .context("请提供候选列表")?;
    validate(clips)?;
    let progress = cut::get(db, member, live.parse()?)?;
    let ordinal = progress.as_ref().map_or(1, |p| p.ordinal);
    let completed = domain::completed_prefix(ordinal, clips.len()).context("方案缺少已处理条目")?;
    // Historical slots remain subject to candidate_order and retain below.
    if clips.len() > completed {
        let (path, kind): (String, String) = db
            .query_row(
                "SELECT source_path,kind FROM recordings WHERE member_id=? AND live_id=?",
                params![member, live],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("原片不可用")?;
        render::preflight(&safe(root, path)?, kind == "电台", &clips[completed..])?;
    }
    if job.current()?.is_none() {
        ensure!(
            progress.is_none() && !amend,
            "旧任务缺少身份记录，需人工对账"
        );
        ledger::begin(db, root, member, &[live])?;
    }
    let batch = job.batch()?;
    ensure!(
        submitted.is_none_or(|r| r == batch.revision),
        "修订冲突，请重新读取 plan show"
    );
    if submitted.is_none()
        && let Some(ref path) = batch.plan
    {
        let previous: Value = serde_json::from_slice(&fs::read(safe(root, path)?)?)?;
        ensure!(previous.get("revision").is_none(), "需保留方案修订号");
    }
    let key = params![batch.id, member, live];
    let mut stmt=db.prepare("SELECT clip_id,signature,state,position FROM candidates WHERE batch=? AND member_id=? AND live_id=? AND position IS NOT NULL ORDER BY position")?;
    let old = stmt
        .query_map(key, |r| {
            Ok(Candidate {
                id: r.get(0)?,
                hash: r.get(1)?,
                state: r.get(2)?,
                pos: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(
        progress.as_ref().is_none_or(|p| p.phase == "ready"),
        "先处理当前版本，变更待审条目先 revise"
    );
    let repair = progress.is_some()
        && exists(
            db,
            "SELECT 1 FROM rejection_decisions d JOIN candidates c ON c.clip_id=d.replacement WHERE c.batch=? AND member_id=? AND live_id=? AND position=?",
            params![batch.id, member, live, ordinal],
        )?;
    ensure!(!(repair && amend), "返修仅允许修改当前条");
    let finished = amend && clips.len() == completed;
    ensure!(clips.len() >= ordinal || finished, "必须保留全部已处理候选");
    let state: String = db.query_row(
        "SELECT edit_status FROM recordings WHERE member_id=? AND live_id=?",
        params![member, live],
        |r| r.get(0),
    )?;
    ensure!(
        if progress.is_some() {
            state == "editing"
        } else {
            matches!(state.as_str(), "pending" | "review" | "failed")
                || (finished && state == "skipped")
        },
        "场次已结束或状态不符"
    );
    let waiting = |pos| domain::waiting(pos, ordinal, repair);
    ensure!(
        domain::candidate_order(
            &old.iter()
                .map(|c| (
                    c.pos,
                    c.state == "waiting",
                    matches!(c.state.as_str(), "posted" | "skipped")
                ))
                .collect::<Vec<_>>(),
            ordinal,
            repair
        ),
        "已处理前缀与进度不符"
    );
    ensure!(
        if amend {
            !old.is_empty()
        } else {
            old.is_empty() || clips.len() == old.len()
        },
        "候选总数变化，需授权后 plan amend"
    );
    let by_id = old
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect::<std::collections::HashMap<_, _>>();
    let by_hash = old
        .iter()
        .map(|c| (c.hash.as_str(), c.id.as_str()))
        .collect::<std::collections::HashMap<_, _>>();
    let mut ids = HashSet::new();
    let mut hashes = HashSet::new();
    let mut changed = old.is_empty() || amend;
    for (i, clip) in clips.iter_mut().enumerate() {
        let pos = i + 1;
        let hash = signature(clip)?;
        let prev = old.get(i);
        let given = match clip.get("clip_id") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_str().context("候选编号应为字符串")?),
        };
        let id = given
            .or_else(|| prev.filter(|c| c.hash == hash).map(|c| c.id.as_str()))
            .map(str::to_owned)
            .unwrap_or_else(|| Uuid::new_v4().simple().to_string());
        if !old.is_empty() {
            let same_body = prev.is_some_and(|c| c.hash == hash);
            ensure!(
                domain::retain(
                    pos,
                    ordinal,
                    amend,
                    progress.is_some(),
                    prev.is_some_and(|c| c.state == "waiting"),
                    prev.is_some_and(|c| c.id == id),
                    same_body
                ),
                "候选身份、顺序或内容已变化，普通修订只能修改当前候选"
            );
            changed |= !same_body;
        }
        if let Some(c) = by_id.get(id.as_str()) {
            ensure!(
                (c.state == "waiting") == waiting(pos),
                "已处理的候选不能再次制作"
            );
        } else {
            ensure!(
                given.is_none() && (amend || old.is_empty()),
                "新增项请省略 clip_id"
            );
        }
        ensure!(
            by_hash
                .get(hash.as_str())
                .is_none_or(|old_id| *old_id == id),
            "已有内容须保留原编号"
        );
        ensure!(
            ids.insert(id.clone()) && hashes.insert(hash),
            "候选身份或内容重复"
        );
        clip["clip_id"] = json!(id);
    }
    if !changed {
        return Ok(Revision {
            path: batch.plan.context("没有续剪方案")?,
            number: batch.revision,
            ordinal,
            finished,
        });
    }
    db.execute(
        "UPDATE candidates SET position=NULL WHERE batch=? AND member_id=? AND live_id=?",
        key,
    )?;
    for (i, clip) in clips.iter().enumerate() {
        ensure!(db.execute("INSERT INTO candidates(clip_id,batch,member_id,live_id,position,signature) VALUES(?,?,?,?,?,?) ON CONFLICT(clip_id) DO UPDATE SET position=excluded.position,signature=excluded.signature WHERE batch=excluded.batch AND member_id=excluded.member_id AND live_id=excluded.live_id",params![clip["clip_id"].as_str(),batch.id,member,live,i+1,signature(clip)?])?==1,"候选身份冲突");
    }
    db.execute("UPDATE candidates SET state='removed' WHERE batch=? AND member_id=? AND live_id=? AND position IS NULL AND state='waiting'",key)?;
    if finished {
        let state = if old.iter().take(completed).any(|c| c.state == "posted") {
            "done"
        } else {
            "skipped"
        };
        if let Some(p) = progress {
            ensure!(db.execute("DELETE FROM cut_progress WHERE member_id=? AND live_id=? AND phase='ready' AND version=?",params![member,live,p.version()])?==1,"进度已变化");
        }
        db.execute("UPDATE recordings SET edit_status=?,edited_at=datetime('now') WHERE member_id=? AND live_id=?",params![state,member,live])?;
    } else if progress.is_some() {
        db.execute(
            "UPDATE cut_progress SET total=? WHERE member_id=? AND live_id=?",
            params![clips.len(), member, live],
        )?;
    }
    let path = save(job, &batch, plan)?;
    Ok(Revision {
        path,
        number: batch.revision + 1,
        ordinal,
        finished,
    })
}
pub fn skip(job: Job) -> Result<()> {
    let Job {
        db,
        member,
        live,
        root,
    } = job;
    let b = job.batch()?;
    let mut plan: Value =
        serde_json::from_slice(&fs::read(safe(root, b.plan.context("无方案")?)?)?)?;
    let count = if let Some(p) = cut::get(db, member, live.parse()?)? {
        ensure!(
            p.phase == "ready"
                && !exists(
                    db,
                    "SELECT 1 FROM candidates JOIN render_versions USING(clip_id) WHERE batch=? AND member_id=? AND live_id=? AND position=?",
                    params![b.id, member, live, p.ordinal]
                )?,
            "当前条已开始制作，请先用 cut 处理当前版本"
        );
        p.ordinal - 1
    } else {
        0
    };
    plan["clips"]
        .as_array_mut()
        .context("缺少候选")?
        .truncate(count);
    update(job, &mut plan, true)?;
    Ok(())
}
pub fn replacement(job: Job, old: &str, pos: usize, version: &str, count: usize) -> Result<()> {
    let Job {
        db,
        member,
        live,
        root,
    } = job;
    let b = job.batch()?;
    let mut plan: Value = serde_json::from_slice(&fs::read(safe(
        root,
        b.plan.as_ref().context("缺少原方案")?,
    )?)?)?;
    let clips = plan["clips"].as_array_mut().context("缺少候选")?;
    validate(clips)?;
    let total = clips.len();
    let clip = clips
        .get_mut(pos.checked_sub(1).context("位置无效")?)
        .filter(|c| c["clip_id"] == old)
        .context("请核对原方案")?;
    let new = Uuid::new_v4().simple().to_string();
    let hash = signature(clip)?;
    ensure!(db.execute("UPDATE candidates SET position=NULL WHERE clip_id=? AND signature=? AND state='posted' AND position=?",params![old,hash,pos])?==1,"原条目与方案不符");
    clip["clip_id"] = json!(new);
    db.execute("INSERT INTO candidates(clip_id,batch,member_id,live_id,position,signature) VALUES(?,?,?,?,?,?)",params![new,b.id,member,live,pos,hash])?;
    db.execute(
        "UPDATE rejection_decisions SET replacement=? WHERE version=?",
        params![new, version],
    )?;
    ensure!(db.execute("UPDATE recordings SET edit_status='editing',edited_at=NULL WHERE member_id=? AND live_id=? AND edit_status='done' AND output_dir IS NOT NULL",params![member,live])?==1,"请核对原场次进度");
    db.execute("INSERT INTO cut_progress(member_id,live_id,total,ordinal,published,phase,version) VALUES(?,?,?,?,?,'ready',?)",params![member,live,total,pos,count,Uuid::new_v4().to_string()])?;
    println!("只返修第 {pos} 条，须重新复核 {}", save(job, &b, &plan)?);
    Ok(())
}

// A text-only edit is scoped to the reviewed clip and the source interval.
// Commit the revision and revoke approval together. Rendering resumes by live ID.
pub fn line_id(clip: &str, line: &Value) -> Result<String> {
    Ok(format!("{clip}@{}-{}", nanos(&line[0])?, nanos(&line[1])?))
}
pub fn patch(job: Job, version: &str, by_id: bool, which: &str, text: &str) -> Result<Revision> {
    ensure!(!text.trim().is_empty(), "字幕不能为空");
    let tx = job.db.unchecked_transaction()?;
    let job = Job { db: &tx, ..job };
    let b = job.batch()?;
    let id = job.live.parse()?;
    let p = cut::get(&tx, job.member, id)?.context("无待复核版本")?;
    let file = safe(job.root, b.plan.context("无方案")?)?;
    let mut plan: Value = serde_json::from_slice(&fs::read(file)?)?;
    let clip = plan["clips"]
        .get_mut(p.ordinal.checked_sub(1).context("位置无效")?)
        .context("候选不存在")?;
    let identity = clip["clip_id"]
        .as_str()
        .context("候选缺少身份")?
        .to_string();
    let matches = exists(
        &tx,
        "SELECT 1 FROM candidates c JOIN render_versions v USING(clip_id) WHERE c.batch=? AND c.member_id=? AND c.live_id=? AND c.position=? AND c.clip_id=? AND c.signature=? AND v.version=?",
        params![
            b.id,
            job.member,
            job.live,
            p.ordinal,
            identity,
            signature(clip)?,
            version
        ],
    )?;
    let lines = clip["lines"].as_array_mut().context("缺少字幕")?;
    let no: usize = if by_id {
        lines
            .iter()
            .position(|l| line_id(&identity, l).as_deref().ok() == Some(which))
            .context("找不到该字幕")?
            + 1
    } else {
        which.parse()?
    };
    ensure!(
        domain::patch_allowed(
            no,
            lines.len(),
            p.version() == version,
            p.phase == "review",
            matches
        ),
        "行号、候选或待复核版本不匹配"
    );
    let line = &mut lines[no - 1];
    ensure!(line[2] != text, "字幕未变化");
    line[2] = json!(text);
    if line[3].as_str().is_some_and(|k| !text.contains(k)) {
        line[3] = Value::Null;
    }
    cut::transition(&tx, job.member, id, &p, domain::Phase::Ready, false)?;
    let rev = update(job, &mut plan, false)?;
    tx.commit()?;
    Ok(rev)
}

pub fn pending_clip(job: Job, version: &str, ordinal: usize) -> Result<Value> {
    let b = job.batch()?;
    let path = ledger::safe(job.root, b.plan.context("缺少待复核方案")?)?;
    let data: Value = serde_json::from_slice(&fs::read(path)?)?;
    let clip = &data["clips"][ordinal.checked_sub(1).context("候选序号异常")?];
    ensure!(
        data["member_id"] == job.member.to_string()
            && data["live_id"] == job.live
            && data["revision"] == b.revision
            && ledger::exists(
                job.db,
                "SELECT 1 FROM candidates JOIN render_versions USING(clip_id)
                     WHERE batch=? AND member_id=? AND live_id=? AND clip_id=? AND signature=?
                       AND position=? AND state='waiting' AND version=?",
                params![
                    b.id,
                    job.member,
                    job.live,
                    clip["clip_id"].as_str().context("缺少候选身份")?,
                    plan::signature(clip)?,
                    ordinal,
                    version
                ]
            )?,
        "保存的方案与待审条目不符"
    );
    Ok(clip.clone())
}
