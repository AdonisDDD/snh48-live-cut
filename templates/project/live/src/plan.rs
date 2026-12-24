use super::*;
use ledger::{Batch, Job, exists, safe};
use rusqlite::{Connection, params};

// Selection is independent of account, mode, artwork files and publication.
// Read the same creative and preference fields as pipeline::visual.
fn design_meta(job: Job, radio: bool) -> Result<Value> {
    let path = safe(job.root, "data/designs.sqlite3")?;
    let creative = if path.try_exists()? {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        designs::active(&db, job.member, if radio { "radio" } else { "live" })?
    } else {
        None
    };
    Ok(
        json!({"radio":radio,"creative":creative,"design":profile::design(job.db,job.member,radio)?}),
    )
}

pub(super) fn capabilities(job: Job, clips: &[Value]) -> Result<Vec<Value>> {
    let read = domain::viewing::original(job.member, job.live);
    let (path, kind): (String, String) =
        job.db.query_one(read.sql, ticket::params(read.args), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let radio = domain::viewing::radio(&kind).context("原片类型不明")?;
    let meta = design_meta(job, radio)?;
    let data = if radio {
        Value::Null
    } else {
        render::probe(&safe(job.root, path)?)?
    };
    clips
        .iter()
        .enumerate()
        .map(|(i, clip)| {
            let mut guide = render::features(&data, &meta, clip)?.0.guide();
            guide["ordinal"] = json!(i + 1);
            Ok(guide)
        })
        .collect()
}

pub fn authoring(job: Job, clips: &[Value]) -> Value {
    let guide = domain::story::art_guide();
    let mut out = json!({
        "drawing":{"width":guide.width, "height":guide.height, "label_chars":guide.label_chars},
        "beat_levels":{"light":guide.light, "medium":guide.medium, "strong":guide.strong}
    });
    // Historical plans may have no media. Never block inspection or infer a
    // portrait layout from a missing probe. Production always resolves anew.
    match capabilities(job, clips) {
        Ok(list) => out["clips"] = Value::Array(list),
        Err(e) => out["unavailable"] = json!(format!("{e:#}")),
    }
    out
}

pub(super) fn check_art(data: &Value, meta: &Value, clips: &[Value], first: usize) -> Result<()> {
    for (i, clip) in clips.iter().enumerate() {
        let ordinal = first + i;
        let (spec, rate) = render::features(data, meta, clip)?;
        if let Err(e) = spec.check(clip, rate) {
            reply::put(
                json!({"ordinal":ordinal,"art_requirements":spec.guide(),"next":"prepare_production"}),
            );
            return Err(e.context(format!("第 {ordinal} 条画面标注")));
        }
    }
    Ok(())
}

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
    let input = clip
        .as_object()
        .context("候选须为对象")?
        .iter()
        .map(|(key, v)| (key.as_str(), v))
        .collect::<Vec<_>>();
    Ok(domain::signature::sign(
        &input,
        canonical_bytes,
        crate::integrity::hash,
    )?)
}
fn canonical_bytes(rows: &[domain::signature::Field<'_, Value>]) -> serde_json::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    serde::Serializer::collect_map(
        &mut serde_json::Serializer::with_formatter(&mut bytes, Canonical),
        rows.iter().copied(),
    )?;
    Ok(bytes)
}

// arbitrary_precision preserves decimal digits. Serde normalizes E to e
// and supplies '+' for an unsigned exponent. No source clock uses f64.
pub(crate) fn node(v: &Value) -> domain::tree::Node<'_> {
    project(v, str::as_bytes)
}
pub(crate) fn project<'a, T>(
    v: &'a Value,
    text: impl Fn(&'a str) -> T + Copy,
) -> domain::tree::Node<'a, T> {
    use domain::tree::Node;
    match v {
        Value::Null => Node::Null,
        Value::Bool(b) => Node::Flag(*b),
        Value::Number(n) => Node::Num(n.as_str().as_bytes()),
        Value::String(s) => Node::Text(text(s)),
        Value::Array(a) => Node::Array(a.iter().map(|v| project(v, text)).collect()),
        Value::Object(o) => Node::Object(
            o.iter()
                .map(|(k, v)| (k.as_str(), project(v, text)))
                .collect(),
        ),
    }
}
pub fn nanos(v: &Value) -> Result<i64> {
    domain::json::timestamp(&node(v)).context("时间须为非负秒数，不能溢出或精度细于纳秒")
}
pub fn range(pair: &Value, limit: i64) -> Result<(i64, i64)> {
    pair.as_array().context("剪点须为数组")?;
    domain::json::range(&node(pair), limit)
        .context("每段须为 [起点秒数, 终点秒数]，精确到纳秒且不得超出原片或不足 0.05 秒")
}
pub fn valid(pair: &Value) -> Result<()> {
    range(pair, i64::MAX).map(|_| ())
}
fn plan_keys(plan: &Value) -> domain::PlanKeys<'_> {
    domain::fields::plan(&observe::fields(plan))
}
pub fn belongs_to(plan: &Value, member: i64) -> bool {
    domain::fields::belongs(&observe::fields(plan), member)
}
pub fn check_saved(job: Job, batch: &Batch, plan: &Value) -> Result<()> {
    ensure!(
        domain::fields::saved(
            &observe::fields(plan),
            job.member,
            job.live.as_bytes(),
            batch.revision,
        ),
        "保存方案的成员、场次或修订号不符"
    );
    Ok(())
}

pub fn saved(job: Job) -> Result<(Batch, Value)> {
    let batch = job.batch()?;
    let path = safe(job.root, batch.plan.as_deref().context("尚无保存的方案")?)?;
    let data: Value = serde_json::from_slice(&fs::read(path)?)?;
    check_saved(job, &batch, &data)?;
    Ok((batch, data))
}

pub fn input(root: &Path, db: &Connection, member: i64, input: &str) -> Result<Value> {
    if input.parse::<i64>().is_ok() {
        return Ok(saved(Job {
            root,
            db,
            member,
            live: input,
        })?
        .1);
    }
    let data: Value = serde_json::from_slice(&fs::read(input)?)?;
    ensure!(belongs_to(&data, member), "方案归属错误");
    Ok(data)
}

pub fn work_window(
    job: Job,
    ordinal: usize,
    clips: &[Value],
) -> Result<(std::ops::Range<usize>, bool)> {
    let repair = exists(
        job.db,
        "SELECT 1 FROM rejection_decisions d JOIN candidates c ON c.clip_id=d.replacement
         JOIN batch_jobs j USING(batch,member_id,live_id)
         WHERE j.closed=0 AND c.member_id=? AND c.live_id=? AND c.position=?",
        params![job.member, job.live, ordinal],
    )?;
    let (lo, hi) =
        domain::work_bounds(ordinal, clips.len(), repair).context("已处理前缀或返修位置不完整")?;
    check_remaining(&clips[..hi], lo)?;
    Ok((lo..hi, repair))
}
pub fn title_field(field: &str, text: &str) -> Result<()> {
    if titles::forbidden(text) {
        return denied_title(field);
    }
    Ok(())
}
pub(crate) fn denied_title(field: &str) -> Result<()> {
    reply::put(json!({"error":"kpop_name_in_title","field":field,"next":"revise_title"}));
    bail!("{field} {}", titles::MESSAGE);
}

// The original dialogue is intentionally not part of the title policy.
pub fn check_titles(c: &Value) -> Result<()> {
    title_field("title", c["title"].as_str().context("候选缺少标题")?)?;
    for (field, value) in [
        ("art.headline", &c["art"]["headline"]),
        ("art.topic", &c["art"]["topic"]),
    ] {
        if !value.is_null() {
            title_field(
                field,
                value
                    .as_str()
                    .with_context(|| format!("{field} 须为文字"))?,
            )?;
        }
    }
    if c.get("watch").is_some() {
        headline(c)?;
    }
    crate::render::validate_chapters(c)
}

// One cover field. An old directory label may only be displayed when
// reconstructing a legacy preview which never had a separate headline.
pub fn headline(c: &Value) -> Result<&str> {
    let display = c["art"]["headline"]
        .as_str()
        .context("缺少 art.headline 封面主标题")?;
    let copy = domain::headline::plain(display);
    ensure!(
        domain::headline::legal_text(&copy)
            && display.split('\n').all(|line| !line.trim().is_empty()),
        "封面主标题无效，检查空行、首尾空白、控制字符和长度"
    );
    title_field("art.headline", &copy)?;
    Ok(display)
}

pub fn check_remaining(clips: &[Value], completed: usize) -> Result<()> {
    for (i, c) in clips.iter().enumerate().skip(completed) {
        if let Err(e) = check_titles(c) {
            reply::put(json!({"ordinal":i+1}));
            return Err(e.context(format!("第 {} 条", i + 1)));
        }
    }
    Ok(())
}

pub fn validate(clips: &[Value]) -> Result<()> {
    structure(clips)?;
    check_remaining(clips, 0)
}

pub(super) fn structure(clips: &[Value]) -> Result<()> {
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
// Called in the caller's transaction. Only append to the verified, frozen prefix.
pub(super) fn supplement(job: Job, extra: &Value) -> Result<Revision> {
    let Job {
        db, member, live, ..
    } = job;
    ensure!(
        !db.is_autocommit() && domain::plan_scope(plan_keys(extra), member, live.as_bytes()),
        "补剪范围不符"
    );
    let clips = extra["clips"].as_array().context("缺少补剪候选")?;
    ensure!(
        clips.len() == 1 && clips[0].get("clip_id").is_none(),
        "只能追加一条新候选"
    );
    local::check_supplement(db, member, live, clips)?;
    watch::supplement(job, clips)?;
    let (batch, mut full) = saved(job)?;
    let old = full["clips"].as_array_mut().context("缺少原方案")?;
    let (count,posted):(usize,usize)=db.query_row(
        "SELECT count(*),count(CASE WHEN state='posted' THEN 1 END) FROM candidates WHERE batch=? AND member_id=? AND live_id=? AND position IS NOT NULL",
        params![batch.id,member,live],|r|Ok((r.get(0)?,r.get(1)?)))?;
    ensure!(
        count == old.len() && posted > 0 && old.iter().all(|c| c["parts"] != clips[0]["parts"]),
        "原方案不完整或剪点重复"
    );
    old.push(clips[0].clone());
    ensure!(db.execute("UPDATE recordings SET edit_status='editing',edited_at=NULL WHERE member_id=? AND live_id=? AND edit_status='done' AND output_dir IS NOT NULL AND status='downloaded'",params![member,live])?==1,"原场次进度变化");
    db.execute("INSERT INTO cut_progress(member_id,live_id,total,ordinal,published,phase,version) VALUES(?,?,?,?,?,'ready',?)",params![member,live,count+1,count+1,posted,Uuid::new_v4().to_string()])?;
    update(job, &mut full, true)
}

fn update(job: Job, plan: &mut Value, amend: bool) -> Result<Revision> {
    let Job {
        db,
        root,
        member,
        live,
    } = job;
    ensure!(
        domain::plan_scope(plan_keys(plan), member, live.as_bytes()),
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
    structure(clips)?;
    let progress = cut::get(db, member, live.parse()?)?;
    let ordinal = progress.as_ref().map_or(1, |p| p.ordinal);
    // Still verify identity/order for every frozen slot below.
    let (work, repair) = work_window(job, ordinal, clips)?;
    let completed = work.start;
    ensure!(!(repair && amend), "返修仅允许修改当前条");
    if !work.is_empty() {
        watch::require(job, &clips[work.clone()])?;
        keywords::activate(db, member, live)?;
        if !repair {
            watch::distinct(job, &clips[work.clone()])?;
        }
        for old in &clips[..completed] {
            let prior = watch::ranges_for(old)?;
            for item in &clips[work.clone()] {
                ensure!(
                    !watch::same_cut(&prior, &watch::ranges_for(item)?)?,
                    "不得重复制作已处理的剪点"
                );
            }
        }
        let (path, kind): (String, String) = db
            .query_row(
                "SELECT source_path,kind FROM recordings WHERE member_id=? AND live_id=?",
                params![member, live],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("原片不可用")?;
        let prefix = pipeline::recording_prefix(db, member, live)?;
        for clip in &clips[work.clone()] {
            pipeline::cover_title(&prefix, clip)?;
        }
        let radio = domain::viewing::radio(&kind).context("原片类型不明")?;
        let data = render::preflight(&safe(root, path)?, radio, &clips[work.clone()])?;
        check_art(
            &data,
            &design_meta(job, radio)?,
            &clips[work.clone()],
            ordinal,
        )?;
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
        if work.contains(&i) {
            watch::bind(db, clip)?;
        }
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
        db, member, live, ..
    } = job;
    let (b, mut plan) = saved(job)?;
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
        db, member, live, ..
    } = job;
    let (b, mut plan) = saved(job)?;
    let clips = plan["clips"].as_array_mut().context("缺少候选")?;
    // Retain the rejected snapshot verbatim until a corrected plan is supplied.
    structure(clips)?;
    let total = clips.len();
    let known: usize = db.query_row(
        "SELECT COUNT(*) FROM candidates WHERE batch=? AND member_id=? AND live_id=? AND position IS NOT NULL",
        params![b.id,member,live], |r| r.get(0))?;
    ensure!(known == total, "返修方案条数不符");
    for (i, item) in clips.iter().enumerate() {
        ensure!(
            exists(
                db,
                "SELECT 1 FROM candidates WHERE batch=? AND member_id=? AND live_id=? AND position=? AND clip_id=? AND signature=? AND state IN ('posted','skipped')",
                params![
                    b.id,
                    member,
                    live,
                    i + 1,
                    item["clip_id"].as_str(),
                    signature(item)?
                ]
            )?,
            "原方案第 {} 条与已处理记录不符",
            i + 1
        );
    }
    let clip = clips
        .get_mut(pos.checked_sub(1).context("位置无效")?)
        .filter(|c| c["clip_id"] == old)
        .context("请核对原方案")?;
    let new = Uuid::new_v4().simple().to_string();
    let hash = signature(clip)?;
    ensure!(db.execute("UPDATE candidates SET position=NULL WHERE clip_id=? AND signature=? AND state='posted' AND position=?",params![old,hash,pos])?==1,"原条目与方案不符");
    clip["clip_id"] = json!(new);
    db.execute("INSERT INTO candidates(clip_id,batch,member_id,live_id,position,signature) VALUES(?,?,?,?,?,?)",params![new,b.id,member,live,pos,hash])?;
    if clip.get("watch").is_some() {
        watch::require(job, std::slice::from_ref(clip))?;
        watch::bind(db, clip)?;
    }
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
    let (b, mut plan) = saved(job)?;
    let id = job.live.parse()?;
    let p = cut::get(&tx, job.member, id)?.context("无待复核版本")?;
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
    let old = std::mem::replace(&mut line[2], json!(text));
    if line[3].as_str().is_some_and(|k| !text.contains(k)) {
        line[3] = Value::Null;
    }
    crate::render::revise_marks(clip, no - 1, old.as_str().context("原字幕缺少正文")?)?;
    cut::transition(&tx, job.member, id, &p, domain::Phase::Ready, false)?;
    let rev = update(job, &mut plan, false)?;
    tx.commit()?;
    Ok(rev)
}

pub fn pending_clip(job: Job, version: &str, ordinal: usize) -> Result<Value> {
    let (b, data) = saved(job)?;
    let clip = &data["clips"][ordinal.checked_sub(1).context("候选序号异常")?];
    ensure!(
        ledger::exists(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repair_checks_the_saved_owner_and_seals_but_only_rechecks_one_title() -> Result<()> {
        let d = tempfile::tempdir()?;
        let (db, mut plan) = ledger::sample_post(d.path())?;
        let job = Job {
            db: &db,
            root: d.path(),
            member: 7,
            live: "42",
        };
        let old = json!({"clip_id":"b","title":"张元英仿妆","parts":[[4,6]]});
        db.execute(
            "INSERT INTO candidates VALUES('b','B',7,'42',2,?,'skipped')",
            [signature(&old)?],
        )?;
        plan["clips"].as_array_mut().unwrap().push(old);
        let clips = plan["clips"].as_array().unwrap();
        assert!(work_window(job, 1, clips).is_err());
        assert_eq!(work_window(job, 3, clips)?, (2..2, false));
        db.execute_batch(
            "UPDATE posts SET state='rejected';
            INSERT INTO rejection_decisions VALUES('v','revise',NULL);",
        )?;
        for (path, bad) in [
            ("/member_id", json!(7)),
            ("/member_id", json!(null)),
            ("/member_id", json!("07")),
            ("/live_id", json!(42)),
            ("/live_id", json!("43")),
            ("/revision", json!(1)),
            ("/clips/1/parts/0/0", json!(5)),
        ] {
            let mut changed = plan.clone();
            *changed.pointer_mut(path).unwrap() = bad;
            fs::write(d.path().join("plan.json"), serde_json::to_vec(&changed)?)?;
            assert!(replacement(job, "a", 1, "v", 1).is_err(), "{path}");
            assert!(exists(
                &db,
                "SELECT 1 FROM candidates WHERE clip_id='a' AND position=1",
                []
            )?);
        }
        db.execute_batch(
            "UPDATE candidates SET position=NULL WHERE clip_id='a';
            INSERT INTO candidates VALUES('repair','B',7,'42',1,'sig','waiting');
            UPDATE rejection_decisions SET replacement='repair';",
        )?;
        assert_eq!(work_window(job, 1, clips)?, (0..1, true));
        assert!(work_window(job, 1, &clips[1..]).is_err());
        Ok(())
    }
}
