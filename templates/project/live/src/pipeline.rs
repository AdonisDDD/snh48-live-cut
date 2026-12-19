// 每次只向本地原生渲染器交付选定的候选。
use super::*;
use profile::Member;
use rusqlite::{Connection, params};

fn source(root: &Path, db: &Connection, m: &Member, id: i64, resume: bool) -> Result<Value> {
    let key = id.to_string();
    let state: String = db
        .query_row(
            "SELECT edit_status FROM recordings WHERE live_id=? AND member_id=?",
            params![key, m.id],
            |r| r.get(0),
        )
        .context("当前成员无此文件")?;
    ensure!(
        matches!(state.as_str(), "pending" | "failed" | "review")
            || (resume && state == "editing" && cut::active(db, m.id, id)?),
        "文件已处理或正在处理，停止重复任务"
    );
    ensure!(
        recordings::refresh(db, root, m.id, id)? == "downloaded",
        "原片不可用"
    );
    let (path, kind, date): (String, String, String) = db.query_row(
        "SELECT source_path,kind,started_at FROM recordings WHERE live_id=? AND member_id=?",
        params![key, m.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let digest = recordings::verify_source(db, m.id, id, &ledger::safe(root, &path)?)?;
    Ok(
        json!({"digest":digest,"path":path,"radio":kind=="电台","date":date,"name":m.name,"group":m.group,"state":state}),
    )
}

pub fn analyze(root: &Path, db: &Connection, m: &Member, id: i64) -> Result<()> {
    reply::put(json!({"live_id":id.to_string(),"next":"check_source"}));
    let v = source(root, db, m, id, false)?;
    reply::put(json!({"next":"check_model_or_resume"}));
    use rusqlite::OptionalExtension;
    let worker = ledger::tool(root, ".tools/speech/speech")?;
    let worker_digest = ledger::digest(&worker).context("请用 install --media 准备转录程序")?;
    model::verify(&ledger::safe(root, ".tools/models")?)?;
    let [(_, weights), (_, vocab)] = model::WEIGHTS;
    let fingerprint = json!([
        m.id,
        id.to_string(),
        v["digest"],
        v["radio"],
        v["date"],
        weights,
        vocab,
        worker_digest,
        "zh:16k:itn:v2"
    ]);
    let key = integrity::hash(&serde_json::to_vec(&fingerprint)?);
    let prior:Option<(String,String,i64,bool,String)>=db.query_row("SELECT path,digest,segments,complete,cache_key FROM transcripts WHERE member_id=? AND live_id=? AND cache_key=?",params![m.id,id.to_string(),key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional()?;
    if let Some((path, digest, count, complete, cache_key)) = prior {
        let out = ledger::safe(root, &path)?;
        if out.try_exists()? {
            ledger::identity(&out)?;
            ensure!(
                domain::reusable_transcript(
                    cache_key == key,
                    ledger::digest(&out)? == digest,
                    complete
                ),
                "转录内容变化，保留手工文件，请核实"
            );
            let data = json!({"schema":1,"outcome":"cached","path":path,"segments":count,"complete":true,"next":"review_transcript"});
            println!("{data}");
            reply::put(data);
            return Ok(());
        }
    }
    let rel = format!(".tmp/{}-{id}-{}.jsonl", m.id, Uuid::new_v4().simple());
    let out = ledger::safe(root, &rel)?;
    let checkpoint = ledger::safe(root, format!(".tmp/asr-{key}"))?;
    fs::create_dir_all(&checkpoint)?;
    let staging = tempfile::tempdir_in(ledger::safe(root, ".tmp")?)?;
    let tmp = staging.path().join("transcript");
    let status = Command::new(worker)
        .arg(v["path"].as_str().context("缺少原片")?)
        .arg("--worker-output")
        .arg(&tmp)
        .arg("--checkpoint")
        .arg(&checkpoint)
        .status()?;
    ensure!(
        status.success(),
        "识别中断，保留已完成分段，重跑 analyze 续做"
    );
    let receipt: Value = serde_json::from_slice(
        &fs::read(tmp.with_extension("complete"))
            .context("转录程序版本不匹配，请用 install --media 更新")?,
    )?;
    let samples = receipt["samples"]
        .as_u64()
        .filter(|s| *s > 0)
        .context("音频覆盖不完整")?;
    let text = fs::read_to_string(&tmp)?;
    let mut last = 0.0;
    for line in text.lines() {
        let v: Value = serde_json::from_str(line)?;
        let a = v["start"].as_f64().context("识别区间无效")?;
        let b = v["end"].as_f64().context("识别区间无效")?;
        ensure!(
            last <= a && a < b && v["text"].is_string(),
            "转录区间不完整"
        );
        last = b;
    }
    ensure!(last <= samples as f64 / 16000.0, "转录超出实际音频");
    let path = ledger::safe(root, v["path"].as_str().context("原片路径异常")?)?;
    ensure!(
        recordings::verify_source(db, m.id, id, &path)? == v["digest"],
        "原片发生变化"
    );
    fs::hard_link(&tmp, &out)?;
    fs::remove_file(&tmp)?;
    let count = text.lines().count();
    let tx = db.unchecked_transaction()?;
    db.execute(
        "INSERT OR REPLACE INTO transcripts VALUES(?,?,?,?,?,?,1)",
        params![
            m.id,
            id.to_string(),
            key,
            rel,
            integrity::hash(text.as_bytes()),
            count
        ],
    )?;
    let live = id.to_string();
    let job = ledger::Job {
        db,
        root,
        member: m.id,
        live: &live,
    };
    if let Some(b) = job.current()? {
        job.track(&b.id, &rel, "transcript", "")?;
    }
    tx.commit()?;
    let data = json!({"schema":1,"outcome":"completed","path":rel,"segments":count,"complete":true,"next":"review_transcript"});
    println!("{data}");
    reply::put(data);
    // Only retire this worker's verified checkpoint entries, never foreign files.
    for name in receipt["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some(sha) = name
            .strip_suffix(".part")
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            let file = checkpoint.join(name);
            if ledger::identity(&file).is_ok() && ledger::digest(&file).ok().as_deref() == Some(sha)
            {
                let _ = fs::remove_file(file);
            }
        }
    }
    let _ = fs::remove_dir(checkpoint);
    Ok(())
}

pub fn render(root: &Path, db: &Connection, m: &Member, file: &str, single: bool) -> Result<()> {
    let mut plan: Value = serde_json::from_slice(&fs::read(file)?)?;
    let id: i64 = plan["live_id"]
        .as_str()
        .context("live_id 需为字符串")?
        .parse()?;
    let total = plan["clips"]
        .as_array()
        .filter(|v| !v.is_empty())
        .context("未提供切片")?
        .len();
    ensure!(
        plan["member_id"].as_str() == Some(&m.id.to_string())
            && plan["live_id"].as_str() == Some(&id.to_string()),
        "成员或直播 ID 不匹配"
    );
    let mut src = source(root, db, m, id, single)?;
    let palette = profile::palette_info(root, m)?;
    src["color"] = palette
        .value
        .context(palette.notice.unwrap_or("请先确认该成员的应援色"))?;
    let mut identity = String::new();
    let mut revision = 0;
    let ordinal = if single {
        ensure!(
            plan["member_id"].as_str() == Some(&m.id.to_string()),
            "逐条方案需用字符串 member_id 指定当前成员"
        );
        let no = cut::next(db, m.id, id, total)?;
        let checked = plan::prepare(db, root, m.id, &id.to_string(), &mut plan, false)?;
        ensure!(checked.ordinal == no, "进度变化，重新查看方案");
        revision = checked.number;
        reply::put(
            json!({"plan":checked.path,"revision":checked.number,"ordinal":no,"next":"queue"}),
        );
        println!("续剪方案 {}", checked.path);
        let clip = plan["clips"][no - 1].take();
        identity = clip["clip_id"]
            .as_str()
            .context("缺少候选身份")?
            .to_string();
        plan["clips"] = json!([clip]);
        no
    } else {
        control::can_export(db, m.id, id)?;
        0
    };
    src["member_id"] = json!(m.id.to_string());
    let radio = src["radio"] == true;
    src["design"] = profile::design(root, m.id, radio)?;
    let kind = if radio { "radio" } else { "live" };
    src["creative"] = json!(designs::active(&designs::open(root)?, m.id, kind)?);
    if !single {
        plan::validate(plan["clips"].as_array().context("未提供切片")?)?;
    }
    let progress = if single {
        Some(cut::reserve(
            db,
            m.id,
            id,
            total,
            ordinal,
            (&identity, revision),
        )?)
    } else {
        None
    };
    let dir = progress
        .as_ref()
        .map(cut::Progress::target)
        .unwrap_or_else(|| format!("Export/{}/{id}-{}", m.id, Uuid::new_v4()));
    plan["source"] = src;
    plan["target"] = json!(dir);
    plan["ordinal"] = json!(ordinal);
    let result = render::run(root, &plan, |staging| {
        if let Some(p) = &progress {
            ledger::complete_render(db, m.id, id, p, staging)?;
        }
        Ok(())
    });
    if let Some(ref p) = progress {
        if result.is_ok() {
            ledger::produced(
                db,
                root,
                m.id,
                id,
                ledger::Product::Output {
                    dir: &dir,
                    version: p.version(),
                },
            )?;
        }
        cut::rendered(db, m.id, id, p, result.is_ok())?;
        if result.is_ok() {
            cut::get(db, m.id, id)?.context("进度异常")?.show();
        }
    } else if result.is_ok() {
        control::exported(db, m.id, id, &dir)?;
    }
    if result.is_ok() {
        reply::put(
            json!({"live_id":id.to_string(),"folder":dir,"decoded":true,"next":if single{"inspect_and_seal"}else{"inspect_export"}}),
        );
        if let Some(p) = progress {
            reply::put(json!({"clip_id":identity,"version":p.version(),"phase":"review"}));
        }
    }
    if profile::current(root)?.id == m.id {
        profile::publish(root, m, db)?;
    }
    result
}
