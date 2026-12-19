// 每次只向本地原生渲染器交付选定的候选。
use super::*;
use profile::Member;
use rusqlite::{Connection, OptionalExtension, params};

pub fn assets(root: &Path, style: &Value) -> Result<Value> {
    let mut assets = json!({});
    for path in style["cover_asset"]
        .as_str()
        .into_iter()
        .chain(
            style["assets"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        )
        .chain(scene_assets(style).iter().copied())
    {
        let file = ledger::safe(root, path)?;
        ensure!(file.is_file(), "画面资源缺失，请核对本地设计");
        assets[path] = json!(integrity::digest(&file)?);
    }
    Ok(assets)
}

// The exact same metadata feeds local and formal rendering, topic review and seals.
pub fn visual(root: &Path, db: &Connection, m: &Member, live: &str) -> Result<Value> {
    let (name,date,kind,digest):(String,String,String,String)=db.query_row(
        "SELECT member,started_at,kind,digest FROM recordings JOIN source_revisions USING(member_id,live_id)
         WHERE member_id=? AND live_id=?",params![m.id,live],
        |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    let radio = kind == "电台";
    let design = profile::design(db, m.id, radio)?;
    let creative = designs::active(
        &designs::open(root)?,
        m.id,
        if radio { "radio" } else { "live" },
    )?;
    let asset = assets(root, &design)?;
    let font = env::var_os("IDOLCUT_FONT")
        .map(|path| integrity::digest(Path::new(&path)))
        .transpose()?;
    let prefix = posting::prefix(
        &date.get(..10).context("原片日期异常")?.replace('-', ""),
        &name,
    )?;
    Ok(
        json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"date":date,"radio":radio,
        "prefix":prefix,"design":design,"creative":creative,"asset_digest":asset,"font":font,
        "renderer":option_env!("IDOLCUT_SOURCES"),"digest":digest}),
    )
}
pub fn title(visual: &Value, clip: &Value) -> Result<String> {
    Ok(format!(
        "{}：{}",
        visual["prefix"].as_str().context("缺少投稿前缀")?,
        clip["title"].as_str().context("缺少标题")?
    ))
}
pub fn stamp(visual: &Value, cast: &guests::Cast, clip: &Value) -> Result<String> {
    Ok(integrity::hash(&serde_json::to_vec(&(
        visual,
        &cast.host,
        &cast.speakers,
        plan::signature(clip)?,
    ))?))
}

pub fn source(root: &Path, db: &Connection, m: &Member, id: i64, resume: bool) -> Result<Value> {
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
    let v = source(root, db, m, id, true)?;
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
            let mut data = json!({"schema":1,"outcome":"cached","path":path,"segments":count,"complete":true,"next":"review_transcript"});
            let text = fs::read_to_string(&out)?;
            ensure!(
                integrity::hash(text.as_bytes()) == digest,
                "读取转录时文件发生变化"
            );
            keywords::analyzed(
                db,
                m.id,
                id,
                &v,
                &key,
                &text,
                usize::try_from(count)?,
                &mut data,
            )?;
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
    let mut data = json!({"schema":1,"outcome":"completed","path":rel,"segments":count,"complete":true,"next":"review_transcript"});
    keywords::analyzed(&tx, m.id, id, &v, &key, &text, count, &mut data)?;
    tx.commit()?;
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

pub fn render(root: &Path, db: &Connection, m: &Member, file: &str) -> Result<()> {
    let mut plan: Value = serde_json::from_slice(&fs::read(file)?)?;
    render_plan(root, db, m, &mut plan, None).map(|_| ())
}

fn render_plan(
    root: &Path,
    db: &Connection,
    m: &Member,
    full: &mut Value,
    run: Option<&posting::DirectRun>,
) -> Result<(cut::Progress, Option<keywords::Check>)> {
    let id: i64 = full["live_id"]
        .as_str()
        .context("live_id 需为字符串")?
        .parse()?;
    let total = full["clips"]
        .as_array()
        .filter(|v| !v.is_empty())
        .context("未提供切片")?
        .len();
    ensure!(
        full["member_id"].as_str() == Some(&m.id.to_string())
            && full["live_id"].as_str() == Some(&id.to_string()),
        "成员或直播 ID 不匹配"
    );
    let mut src = source(root, db, m, id, true)?;
    let direct = run.is_some();
    let no = cut::next(db, m.id, id, total)?;
    let clips = full["clips"].as_array().context("缺少切片")?;
    let selected = std::slice::from_ref(clips.get(no - 1).context("候选序号异常")?);
    let cast = guests::load(root, m, selected, no)?;
    profile::import_legacy(root, &members::local(root)?, db)?;
    let visual = visual(root, db, m, &id.to_string())?;
    let stamp = stamp(&visual, &cast, &selected[0])?;
    ensure!(src["digest"] == visual["digest"], "原片已变化");
    let revision = if let Some(run) = run {
        ensure!(
            run.inputs.get(no - 1) == Some(&stamp),
            "直发制作依据发生变化"
        );
        full["revision"].as_i64().context("缺少已核实的方案版本")?
    } else {
        let checked = plan::prepare(db, root, m.id, &id.to_string(), full, false)?;
        ensure!(checked.ordinal == no, "进度变化，重新查看方案");
        full["revision"] = json!(checked.number);
        reply::put(
            json!({"plan":checked.path,"revision":checked.number,"ordinal":no,"next":"queue"}),
        );
        println!("续剪方案 {}", checked.path);
        checked.number
    };
    src.as_object_mut()
        .unwrap()
        .extend(visual.as_object().unwrap().clone());
    src["automatic"] = json!(direct);
    src["color"] = cast.host;
    src["speakers"] = cast.speakers;
    let clip = &full["clips"][no - 1];
    let identity = clip["clip_id"].as_str().context("缺少候选身份")?.to_owned();
    let mut plan = json!({"member_id":full["member_id"],"live_id":full["live_id"],"revision":revision,"clips":[clip]});
    let scan = keywords::Scan::load(db, root, m.id, &id.to_string())?;
    let mut keyword_check = None;
    if scan.enabled() {
        let check = scan.check(&plan["clips"][0], direct)?;
        check.report();
        if direct && check.action == domain::Keyword::Collect {
            check.allow_publish()?;
        }
        keyword_check = Some(check);
    }
    if let Some(run) = run {
        let topics = keyword_check
            .as_ref()
            .map(keywords::Check::fingerprint)
            .transpose()?;
        ensure!(
            json!(topics) == run.topics[no - 1]
                && posting::config(root)? == run.config
                && account::binding(db, m.id)? == run.owner
                && posting::epoch(db, m.id)? == run.epoch,
            "直发前关键词、账号或配置发生变化"
        );
    }
    let progress = cut::reserve(db, m.id, id, total, no, (&identity, revision))?;
    let dir = progress.target();
    plan["source"] = src;
    plan["target"] = json!(dir);
    plan["ordinal"] = json!(no);
    let result = render::run(root, &plan, |staging| {
        ledger::complete_render(db, m.id, id, &progress, staging, &stamp)
    });
    if result.is_ok() {
        ledger::produced(
            db,
            root,
            m.id,
            id,
            ledger::Product::Output {
                dir: &dir,
                version: progress.version(),
            },
        )?;
    }
    cut::rendered(db, m.id, id, &progress, result.is_ok())?;
    if result.is_ok() {
        cut::get(db, m.id, id)?.context("进度异常")?.show();
        reply::put(
            json!({"live_id":id.to_string(),"folder":dir,"decoded":true,"next":"inspect_and_seal"}),
        );
        reply::put(json!({"clip_id":identity,"version":progress.version(),"phase":"review"}));
    }
    if profile::current(root)?.id == m.id {
        profile::publish(root, m, db)?;
    }
    result.map(|_| (progress, keyword_check))
}

// The process holds the workflow lock. Freeze the submitted plan in memory;
// never pick up a different file or an old review during an automatic run.
pub fn workflow(
    root: &Path,
    db: &Connection,
    m: &Member,
    input: &str,
    target: &str,
    requested: bool,
    renewed: bool,
) -> Result<()> {
    let mode = profile::mode(db, m.id)?;

    reply::put(json!({"mode":mode,"next":"queue","receipts":[],"keyword_skips":[]}));
    let Some(task) = domain::task(false, false, mode == "serial", mode == "direct", requested)
    else {
        reply::put(
            json!({"status":"needs_authorization","error":"mode_mismatch","next":"check_member_scope"}),
        );
        bail!("仅直发模式可以授权本场 --publish-all");
    };
    let direct = task == domain::Task::Direct;
    reply::put(json!({"effective_mode":if direct{"direct"}else{"serial"}}));
    if !matches!(target, "standalone" | "awaiting-season") {
        audit::target(target)?;
    }
    let path = if input.parse::<i64>().is_ok() {
        ledger::safe(
            root,
            ledger::Job {
                db,
                root,
                member: m.id,
                live: input,
            }
            .batch()?
            .plan
            .context("缺少方案")?,
        )?
    } else {
        Path::new(input).to_owned()
    };
    let mut plan: Value = serde_json::from_slice(&fs::read(path)?)?;
    let live = plan["live_id"].as_str().context("缺少直播 ID")?.to_owned();
    let id: i64 = live.parse()?;
    ensure!(
        id > 0
            && live == id.to_string()
            && plan["member_id"] == m.id.to_string()
            && (input.parse::<i64>().is_err() || input == live),
        "方案不属于指定成员或场次"
    );
    let total = plan["clips"]
        .as_array()
        .filter(|c| !c.is_empty())
        .context("缺少切片")?
        .len();
    let start = cut::next(db, m.id, id, total)?;
    let scope = if direct {
        // Stop before reserving even the first render if a later guest lacks a color.
        guests::load(
            root,
            m,
            &plan["clips"].as_array().unwrap()[start - 1..],
            start,
        )?;
        let src = source(root, db, m, id, true)?;
        profile::import_legacy(root, &members::local(root)?, db)?;
        let visual = visual(root, db, m, &live)?;
        let probe = render::probe(&ledger::safe(
            root,
            src["path"].as_str().context("缺少原片")?,
        )?)?;
        let mut inputs = vec![String::new(); total];
        let mut topics = vec![Value::Null; total];
        let mut checks = vec![];
        let scan = keywords::Scan::load(db, root, m.id, &live)?;
        for (i, clip) in plan["clips"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .skip(start - 1)
        {
            let cast = guests::load(root, m, std::slice::from_ref(clip), i + 1)?;
            inputs[i] = stamp(&visual, &cast, clip)?;
            let mut meta = visual.clone();
            meta["automatic"] = json!(true);
            meta["color"] = cast.host;
            meta["speakers"] = cast.speakers;
            let design = render::scene_check(&probe, &meta, clip);
            let mut ready = true;
            if scan.enabled() {
                let check = scan.check(clip, true)?;
                ready = check.action != domain::Keyword::Collect;
                if !ready {
                    reply::put(json!({"ordinal":i+1}));
                    check.report();
                    check.allow_publish()?;
                }
                topics[i] = json!(check.fingerprint()?);
            }
            checks.push((i + 1, !inputs[i].is_empty(), design.is_ok(), ready));
            design?;
        }
        ensure!(
            domain::remaining_ready(start, total, &checks),
            "全场预检不完整"
        );
        ensure!(
            !ledger::exists(
                db,
                "SELECT 1 FROM rejection_decisions d JOIN candidates c ON c.clip_id=d.replacement
          WHERE c.member_id=? AND c.live_id=? AND c.position=? AND c.state='waiting'",
                params![m.id, live, start]
            )?,
            "退稿返修需单独复核"
        );
        posting::preview(root, &["--check-config"])?;
        let owner = account::binding(db, m.id)?;
        let epoch = posting::epoch(db, m.id)?;
        let config = posting::config(root)?;
        let job = ledger::Job {
            root,
            db,
            member: m.id,
            live: &live,
        };
        let previous: Option<String> = db
            .query_row(
                "SELECT scope FROM direct_scopes JOIN batch_jobs USING(batch,member_id,live_id)
             WHERE member_id=? AND live_id=? AND closed=0",
                params![m.id, live],
                |r| r.get(0),
            )
            .optional()?;
        let old: Value = previous
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default();
        let signatures = plan["clips"]
            .as_array()
            .unwrap()
            .iter()
            .map(plan::signature)
            .collect::<Result<Vec<_>>>()?;
        let same = (start - 1..total)
            .all(|i| old["inputs"][i] == inputs[i] && old["topics"][i] == topics[i]);
        if !domain::resume_scope(
            requested,
            previous.is_some(),
            renewed,
            old["owner"] == owner,
            old["epoch"] == epoch,
            old["config"] == config,
            old["target"] == target,
            old["plan"] == json!(signatures),
            same,
        ) {
            reply::put(
                json!({"status":"needs_authorization","error":"direct_scope_changed","next":"review_changed_scope"}),
            );
            bail!("直发范围变化，须重新授权后加 --reauthorize");
        }
        let revision = plan::prepare(db, root, m.id, &live, &mut plan, false)?;
        ensure!(revision.ordinal == start, "直发进度变化");
        plan["revision"] = json!(revision.number);
        reply::put(json!({"plan":revision.path,"revision":revision.number}));
        let scope =
            json!({"owner":owner,"epoch":epoch,"config":config,"target":target,"plan":signatures,
            "inputs":inputs,"topics":topics})
            .to_string();
        db.execute(
            "INSERT INTO direct_scopes VALUES(?,?,?,?)
            ON CONFLICT(batch,member_id,live_id) DO UPDATE SET scope=excluded.scope",
            params![job.batch()?.id, m.id, live, scope],
        )?;
        Some(posting::DirectRun {
            owner,
            epoch,
            config,
            requested,
            target: target.to_owned(),
            inputs,
            scope,
            topics,
        })
    } else {
        None
    };
    for ordinal in start..=total {
        reply::put(
            json!({"ordinal":ordinal,"total":total,"next":"queue","phase":"ready",
            "version":null,"attempt":null,"bvid":null,"verified":false,"folder":null,"title":null,"clip_id":null,"decoded":false}),
        );
        ensure!(
            profile::current(root)?.id == m.id && profile::mode(db, m.id)? == mode,
            "成员或模式发生变化"
        );
        let (rendered, check) = render_plan(root, db, m, &mut plan, scope.as_ref())?;
        let p = cut::get(db, m.id, id)?.context("渲染后缺少进度")?;
        ensure!(
            p.ordinal == ordinal && p.phase == "review" && p.version() == rendered.version(),
            "新版本进度不符"
        );
        if direct
            && let Some(check) = check
            && check.action == domain::Keyword::Skip
        {
            ensure!(
                profile::mode(db, m.id)? == "direct"
                    && !ledger::exists(
                        db,
                        "SELECT 1 FROM rejection_decisions d JOIN render_versions v ON v.clip_id=d.replacement WHERE v.version=?",
                        [p.version()]
                    )?,
                "模式变化或返修，禁止自动跳过"
            );
            cut::run(root, db, m, id, "skip", Some(p.version()))?;
            reply::append(
                "keyword_skips",
                json!({"ordinal":ordinal,"title":plan["clips"][ordinal-1]["title"],
                "version":p.version(),"verdict":check.result["verdict"],"topics":check.result["topics"],"reason":check.result["reason"],"signals":check.result["signals"]}),
            );
            println!("第 {ordinal} 条涉及关注主题或语境存疑，已跳过，未投稿");
            let next = cut::get(db, m.id, id)?;
            ensure!(
                domain::continue_run(
                    ordinal,
                    total,
                    next.as_ref().map(|p| p.ordinal),
                    next.as_ref()
                        .is_some_and(|p| p.phase == "ready" && p.total == total),
                    true,
                    false,
                    false,
                    false
                ),
                "关键词跳过后进度异常"
            );
            if next.is_none() {
                reply::put(json!({"phase":"done","next":"queue","completed":true}));
                return profile::publish(root, m, db);
            }
            continue;
        }
        posting::seal(db, root, m.id, &live, p.version(), target, direct)?;
        let Some(ref run) = scope else { return Ok(()) };
        cut::submit(root, db, m.id, id, &p, true, Some(run))?;
        let (mut item,verified,rejected)=db.query_row("SELECT bvid,title,state,uid,error,zone_ok,season_ok,statement_ok,public_ok,
            state AS moderation,error IS NOT NULL AS failed FROM posts WHERE version=? AND member_id=? AND live_id=?",
            params![p.version(),m.id,live],|r| {
                let flags=domain::Publication::read(r,true)?;
                let data=json!({"ordinal":ordinal,"version":p.version(),"bvid":r.get::<_,String>(0)?,
                    "title":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,"uid":r.get::<_,String>(3)?});
                let rejected=data["state"]=="rejected" && !flags.error;
                Ok((data,domain::checked(&flags),rejected))
            }).context("缺少当前回执")?;
        item["verified"] = json!(verified);
        let receipt = item["bvid"].is_string();
        reply::append("receipts", item);
        let next = cut::get(db, m.id, id)?;
        ensure!(
            domain::continue_run(
                ordinal,
                total,
                next.as_ref().map(|p| p.ordinal),
                next.as_ref()
                    .is_some_and(|p| p.phase == "ready" && p.total == total),
                false,
                receipt,
                verified,
                rejected
            ),
            "回执或进度不符，停止直发"
        );
        if next.is_none() {
            reply::put(json!({"phase":"done","next":"queue","completed":true}));
            return profile::publish(root, m, db);
        }
    }
    bail!("进度未结束，请核对队列")
}
