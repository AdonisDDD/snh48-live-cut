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
        let (key, digest) = domain::files::asset(
            path,
            |name| ledger::safe(root, name),
            |file| {
                ensure!(file.is_file(), "画面资源缺失，请核对本地设计");
                Ok(())
            },
            |file| Ok(integrity::digest(file)?),
        )?;
        assets[key] = json!(digest);
    }
    Ok(assets)
}

// Keep source builds out of review evidence. Local caches opt into them separately.
pub fn visual(root: &Path, db: &Connection, m: &Member, live: &str) -> Result<Value> {
    let read = domain::source::visual(m.id, live);
    let (name, date, kind, digest): (String, String, String, String) =
        db.query_row(read.sql, ticket::params(read.args), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
    let radio = kind == "电台";
    let clock = domain::source::timing(m.id, live, &digest);
    let timing: Option<(String, String)> = db
        .query_row(clock.sql, ticket::params(clock.args), |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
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
        "renderer":domain::delivery::renderer(false,option_env!("IDOLCUT_SOURCES"),None),"digest":digest,"timing":timing}),
    )
}
pub fn recording_prefix(db: &Connection, member: i64, live: &str) -> Result<String> {
    let (date, name): (String, String) = db.query_one(
        "SELECT substr(started_at,1,10),member FROM recordings WHERE member_id=? AND live_id=?",
        params![member, live],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    posting::prefix(&date.replace('-', ""), &name)
}
pub fn cover_title(prefix: &str, clip: &Value) -> Result<String> {
    let display = plan::headline(clip)?;
    let title = domain::headline::compose(prefix, display)
        .context("完整投稿标题无效或超过 80 字，须调整封面主标题")?;
    plan::title_field("投稿标题", &title)?;
    Ok(title)
}
pub fn title(visual: &Value, clip: &Value) -> Result<String> {
    let prefix = visual["prefix"].as_str().context("缺少投稿前缀")?;
    if clip.get("watch").is_some() {
        return cover_title(prefix, clip);
    }
    // Only the old, already sealed review path may submit a directory-based title.
    let topic = clip["title"].as_str().context("旧版缺少标题")?;
    domain::headline::compose(prefix, topic).context("旧版标题无效，保留原记录")
}
pub fn stamp(visual: &Value, cast: &guests::Cast, clip: &Value) -> Result<String> {
    Ok(integrity::hash(&serde_json::to_vec(&(
        visual,
        &cast.host,
        &cast.speakers,
        plan::signature(clip)?,
    ))?))
}

// Old installations hashed the launcher key into both the render receipt and
// topic evidence. A candidate key is untrusted data, never an authorization.
pub(super) fn approved_visual(
    job: ledger::Job<'_>,
    version: &str,
    visual: &mut Value,
    cast: &guests::Cast,
    clip: &Value,
    run: Option<&posting::DirectRun>,
) -> Result<(String, Option<String>)> {
    let row: Option<(String, String, Option<String>)> = job
        .db
        .query_row(
            "SELECT json_extract(s.snapshot,'$.cast_digest') AS approved,c.digest AS rendered,
                json_extract(s.snapshot,'$.scope_renderer') AS scope_renderer
         FROM review_seals s JOIN render_cast c USING(version) WHERE s.version=?",
            [version],
            |r| {
                Ok((
                    r.get("approved")?,
                    r.get("rendered")?,
                    r.get("scope_renderer")?,
                ))
            },
        )
        .optional()?;
    let carried = domain::delivery::scope_renderer(
        row.is_some(),
        row.as_ref().and_then(|r| r.2.as_deref()),
        run.is_some(),
        run.and_then(|r| r.scope_renderer.as_deref()),
    )
    .map(str::to_owned);
    visual["renderer"] = json!(carried);
    let current = stamp(visual, cast, clip)?;
    let Some((approved, rendered, _)) = row else {
        return Ok((current, carried));
    };
    if domain::delivery::witness(&approved, &rendered, &current) {
        return Ok((current, carried));
    }
    ensure!(carried.is_none(), "原直发依据已变化，保留记录");
    let mut candidate = visual.clone();
    for build in legacy_builds(job.root, version)? {
        candidate["renderer"] = json!(domain::delivery::renderer(
            false,
            option_env!("IDOLCUT_SOURCES"),
            Some(&build)
        ));
        let computed = stamp(&candidate, cast, clip)?;
        if domain::delivery::witness(&approved, &rendered, &computed) {
            *visual = candidate;
            return Ok((computed, None));
        }
    }
    reply::put(
        json!({"error":"cast_changed","reason":"review_inputs_unconfirmed","next":"check_review_inputs"}),
    );
    bail!("制作依据变化或缺少旧版构建标识，保留原审核及尝试，先核对原始依据")
}

fn legacy_builds(root: &Path, version: &str) -> Result<std::collections::BTreeSet<String>> {
    let mut builds = std::collections::BTreeSet::<String>::new();
    let mut add = |key: &str| {
        if key.len() <= 32
            && key.split_once(' ').is_some_and(|(sum, size)| {
                (sum == "0" || domain::codec::positive(sum.as_bytes()).is_some())
                    && domain::codec::positive(size.as_bytes()).is_some()
            })
        {
            builds.insert(key.to_owned());
        }
    };
    if let Some(build) = option_env!("IDOLCUT_SOURCES") {
        add(build);
    }
    if let Ok(key) = env::var("IDOLCUT_REVIEW_BUILD") {
        add(&key);
    }
    let path = ledger::safe(
        root,
        format!(".tmp/review-builds/{}", integrity::hash(version.as_bytes())),
    )?;
    if path.try_exists()? {
        ledger::identity(&path)?;
        ensure!(path.metadata()?.len() <= 34, "旧版构建标识过长");
        add(fs::read_to_string(path)?.trim_end());
    }
    Ok(builds)
}

pub fn source(root: &Path, db: &Connection, m: &Member, id: i64, resume: bool) -> Result<Value> {
    checked_source(root, db, m, id, resume, false)
}

pub(super) fn checked_source(
    root: &Path,
    db: &Connection,
    m: &Member,
    id: i64,
    resume: bool,
    supplement: bool,
) -> Result<Value> {
    let key = id.to_string();
    let state: String = db
        .query_row(
            "SELECT edit_status FROM recordings WHERE live_id=? AND member_id=?",
            params![key, m.id],
            |r| r.get(0),
        )
        .context("当前成员无此文件")?;
    ensure!(
        if supplement {
            state == "done"
        } else {
            matches!(state.as_str(), "pending" | "failed" | "review")
                || (resume && state == "editing" && cut::active(db, m.id, id)?)
        },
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
    let live = domain::graph::integer(id);
    reply::put(json!({"live_id":live,"next":"check_source"}));
    let job = ledger::Job {
        root,
        db,
        member: m.id,
        live: &live,
    };
    let original = watch::original(job)?;
    analyze_source(job, &original)
}
pub(super) fn analyze_source(job: ledger::Job, original: &watch::Original) -> Result<()> {
    use domain::source::{self, Transcript};
    let ledger::Job {
        root,
        db,
        member,
        live,
    } = job;
    let v = json!({"digest":original.media.digest,"path":original.media.path,"radio":original.kind=="电台","date":original.date});
    reply::put(json!({"next":"check_model_or_resume"}));
    use rusqlite::OptionalExtension;
    let worker = ledger::tool(root, ".tools/speech/speech")?;
    let worker_digest = ledger::digest(&worker).context("请用 install --media 准备转录程序")?;
    model::verify(&ledger::safe(root, ".tools/models")?)?;
    let [(_, weights), (_, vocab)] = model::WEIGHTS;
    let fingerprint = json!([
        member,
        live,
        v["digest"],
        v["radio"],
        v["date"],
        weights,
        vocab,
        worker_digest,
        "zh:16k:itn:v2"
    ]);
    let key = integrity::hash(&serde_json::to_vec(&fingerprint)?);
    let query = source::prior(job.member, job.live, &key);
    let prior: Option<(String, String, i64, bool, String)> = db
        .query_row(query.sql, ticket::params(query.args), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .optional()?;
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
            keywords::analyzed(job, &v, &key, &text, usize::try_from(count)?, &mut data)?;
            println!("{data}");
            reply::put(data);
            return Ok(());
        }
    }
    let rel = format!(".tmp/{member}-{live}-{}.jsonl", Uuid::new_v4().simple());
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
    original.media.verify(root)?;
    let count = text.lines().count();
    let tx = db.unchecked_transaction()?;
    let digest = integrity::hash(text.as_bytes());
    if let Some(meter) = receipt.get("acoustic") {
        watchaudio::store(&tx, &original.media, meter)?;
    }
    watch::own(
        ledger::Job { db: &tx, ..job },
        &key,
        "transcript",
        &rel,
        &tmp,
        &digest,
    )?;
    let data = source::store(
        tx,
        Transcript {
            member: job.member,
            live: job.live,
            key: &key,
            path: &rel,
            digest: &digest,
            segments: count,
            text: &text,
        },
        |tx, sql, args| Ok(tx.execute(sql, args)?),
        |tx, row| -> Result<Value> {
            let mut data = json!({"schema":1,"outcome":"completed","path":row.path,"segments":row.segments,"complete":true,"next":"review_transcript"});
            keywords::analyzed(
                ledger::Job {
                    db: tx,
                    root,
                    member: row.member,
                    live: row.live,
                },
                &v,
                row.key,
                row.text,
                row.segments,
                &mut data,
            )?;
            Ok(data)
        },
        |tx| {
            ledger::publish_directory(root, &tmp, &out)?;
            ensure!(
                ledger::digest(&out)? == digest,
                "转录发布后内容变化，保留现场"
            );
            fs::File::open(&out)?.sync_all()?;
            fs::File::open(out.parent().context("缺少转录目录")?)?.sync_all()?;
            Ok(tx.commit()?)
        },
    )?;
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

pub(super) fn render_plan(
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
    let direct = run.is_some();
    let no = cut::next(db, m.id, id, total)?;
    let authorized = run.map(|r| r.clip(m.id, id, no, total)).transpose()?;
    let clips = full["clips"].as_array().context("缺少切片")?;
    let index = no.checked_sub(1).context("候选序号异常")?;
    let selected = std::slice::from_ref(clips.get(index).context("候选序号异常")?);
    let live = id.to_string();
    watch::require(
        ledger::Job {
            db,
            root,
            member: m.id,
            live: &live,
        },
        selected,
    )?;
    let mut src = source(root, db, m, id, true)?;
    keywords::activate(db, m.id, &live)?;
    let cast = guests::load(root, m, selected, no)?;
    profile::import_legacy(root, &members::local(root)?, db)?;
    let mut visual = visual(root, db, m, &id.to_string())?;
    visual["renderer"] = json!(domain::delivery::scope_renderer(
        false,
        None,
        direct,
        run.and_then(|r| r.scope_renderer.as_deref())
    ));
    let stamp = stamp(&visual, &cast, &selected[0])?;
    ensure!(src["digest"] == visual["digest"], "原片已变化");
    let revision = if let Some((input, _)) = authorized {
        ensure!(input == stamp, "直发制作依据发生变化");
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
    let clip = &full["clips"][index];
    let identity = clip["clip_id"].as_str().context("缺少候选身份")?.to_owned();
    let mut plan = json!({"member_id":full["member_id"],"live_id":full["live_id"],"revision":revision,"clips":[clip]});
    let mut scan = keywords::Scan::load(db, root, m.id, &id.to_string())?;
    scan.approved_visual(&visual)?;
    let mut keyword_check = None;
    if scan.enabled() {
        let check = scan.check(&plan["clips"][0], direct)?;
        check.report();
        if direct && check.action == domain::Keyword::Collect {
            check.allow_publish()?;
        }
        keyword_check = Some(check);
    }
    if let (Some(run), Some((_, expected))) = (run, authorized) {
        let topics = keyword_check
            .as_ref()
            .map(keywords::Check::fingerprint)
            .transpose()?;
        ensure!(
            &json!(topics) == expected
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
    let pending_scope = run
        .filter(|_| {
            !keyword_check
                .as_ref()
                .is_some_and(|c| c.action == domain::Keyword::Skip)
        })
        .map(|r| r.scope.as_str());
    let result = render::run(root, &plan, |staging| {
        ledger::complete_render(db, m.id, id, &progress, staging, &stamp, pending_scope)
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
            json!({"live_id":id.to_string(),"folder":dir,"decoded":true,"next":"review_creative"}),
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
    flags: &[String],
) -> Result<()> {
    let requested = !flags.is_empty();
    let renewed = flags.get(1).is_some_and(|f| f == "--reauthorize");
    let resume = flags.get(2).map(String::as_str);
    let mut creative = flags.get(4).map(String::as_str);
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
    let mut plan = plan::input(root, db, m.id, input)?;
    let live = plan["live_id"].as_str().context("缺少直播 ID")?.to_owned();
    let id = domain::codec::positive(live.as_bytes()).context("方案不属于指定成员或场次")?;
    let total = plan["clips"]
        .as_array()
        .filter(|c| !c.is_empty())
        .context("缺少切片")?
        .len();
    let mut resumed = if let Some(version) = resume {
        let p = cut::get(db, m.id, id)?.context("没有可恢复的原版")?;
        ensure!(
            direct
                && input == live
                && matches!(p.phase.as_str(), "review" | "submitting")
                && p.version() == version
                && p.total == total
                && (1..=total).contains(&p.ordinal),
            "只能按原直发场次和版本恢复"
        );
        Some(p)
    } else {
        None
    };
    let start = match &resumed {
        Some(p) => p.ordinal,
        None => cut::next(db, m.id, id, total)?,
    };
    let job = ledger::Job {
        root,
        db,
        member: m.id,
        live: &live,
    };
    let (_, repair) = plan::work_window(job, start, plan["clips"].as_array().unwrap())?;
    ensure!(!direct || !repair, "退稿返修需单独复核");
    let locked_resume = resumed.is_some() && creative.is_none();
    // Only the sealed item may use its historical review format. Never
    // advance into another unreviewed item under an old authorization.
    let legacy_resume = locked_resume
        && (plan["clips"][start - 1].get("watch").is_none()
            || plan["clips"][start - 1].get("storyboard").is_none());
    let scope = if direct {
        let remaining = &plan["clips"].as_array().unwrap()[start - 1..];
        let unsealed = if legacy_resume {
            &remaining[0..0]
        } else {
            &remaining[usize::from(locked_resume)..]
        };
        watch::require(job, unsealed)?;
        watch::distinct(job, unsealed)?;
        let prefix = recording_prefix(db, m.id, &live)?;
        for clip in unsealed {
            cover_title(&prefix, clip)?;
        }
        // Stop before reserving even the first render if a later guest lacks a color.
        guests::load(
            root,
            m,
            &plan["clips"].as_array().unwrap()[start - 1..],
            start,
        )?;
        let src = source(root, db, m, id, true)?;
        if resumed.is_none() {
            keywords::activate(db, m.id, &live)?;
        }
        profile::import_legacy(root, &members::local(root)?, db)?;
        let mut visual = visual(root, db, m, &live)?;
        let probe = render::probe(&ledger::safe(
            root,
            src["path"].as_str().context("缺少原片")?,
        )?)?;
        plan::check_art(
            &probe,
            &visual,
            unsealed,
            start + usize::from(locked_resume),
        )?;
        let mut inputs = vec![String::new(); total];
        let mut topics = vec![Value::Null; total];
        let mut checks = vec![];
        let mut scan = keywords::Scan::load(db, root, m.id, &live)?;
        for (i, clip) in plan["clips"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .skip(start - 1)
        {
            let cast = guests::load(root, m, std::slice::from_ref(clip), i + 1)?;
            inputs[i] = if let Some(p) = resumed
                .as_ref()
                .filter(|p| locked_resume && p.ordinal == i + 1)
            {
                // The *whole* stored scope used one build. Only reuse its
                // format after reproducing the pending item's sealed digest.
                approved_visual(job, p.version(), &mut visual, &cast, clip, None)?.0
            } else {
                stamp(&visual, &cast, clip)?
            };
            scan.approved_visual(&visual)?;
            let mut meta = visual.clone();
            meta["automatic"] = json!(true);
            meta["color"] = cast.host;
            meta["speakers"] = cast.speakers;
            let design = render::scene_check(root, &probe, &meta, clip);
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
        posting::preview(root, &["--check-config"])?;
        let owner = account::binding(db, m.id)?;
        let epoch = posting::epoch(db, m.id)?;
        let config = posting::config(root)?;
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
            domain::ScopeMatch {
                owner: old["owner"] == owner,
                epoch: old["epoch"] == epoch,
                config: old["config"] == config,
                target: old["target"] == target,
                plan: old["plan"] == json!(signatures),
                inputs: same,
            },
        ) {
            reply::put(
                json!({"status":"needs_authorization","error":"direct_scope_changed","next":"review_changed_scope"}),
            );
            bail!("直发范围变化，须重新授权后加 --reauthorize");
        }
        let scope = if let Some(p) = &resumed {
            let sealed = ledger::exists(
                db,
                "SELECT 1 FROM review_seals WHERE version=? AND uid=? AND json_extract(snapshot,'$.workflow')='direct'",
                params![p.version(), owner],
            )?;
            let posted = ledger::exists(db, "SELECT 1 FROM posts WHERE version=?", [p.version()])?;
            let attempt = ledger::exists(
                db,
                "SELECT 1 FROM submission_attempts WHERE version=? AND result!='no_post'",
                [p.version()],
            )?;
            if creative.is_some() {
                let any_seal = ledger::exists(
                    db,
                    "SELECT 1 FROM review_seals WHERE version=?",
                    [p.version()],
                )?;
                ensure!(
                    domain::director::pending_review(
                        old["awaiting_review"].as_str(),
                        p.version(),
                        &p.phase,
                        previous.is_some() && same && !renewed,
                        any_seal,
                        attempt,
                        posted
                    ),
                    "仅本场直发新生成且未锁定的版本可提交创作复审"
                );
            } else {
                let retry = if p.phase == "submitting" {
                    posting::validate_retry(db, root, m.id, &live, p.version())?
                } else {
                    false
                };
                ensure!(
                    domain::delivery::resume_direct(
                        direct,
                        sealed,
                        resume == Some(p.version()) && input == live,
                        previous.is_some() && same,
                        renewed,
                        domain::delivery::resumable(&p.phase, attempt, posted, retry),
                        posted
                    ),
                    "直发范围、版本或尝试不符"
                );
            }
            previous.context("缺少原场授权范围")?
        } else {
            let session = account::Session::open(&owner)?;
            if !matches!(target, "standalone" | "awaiting-season") {
                audit::route(db, root, m.id, &session, target, false, None)?;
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
            scope
        };
        Some(posting::DirectRun {
            scope_renderer: visual["renderer"].as_str().map(str::to_owned),
            member: m.id,
            live: id,
            first: start,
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
            "version":null,"attempt":null,"bvid":null,"verified":false,"archive_verified":false,"delivery":null,"error":null,
            "folder":null,"title":null,"clip_id":null,"decoded":false}),
        );
        ensure!(
            profile::current(root)?.id == m.id && profile::mode(db, m.id)? == mode,
            "成员或模式发生变化"
        );
        let reuse = resumed.is_some();
        let (rendered, check) = match resumed.take() {
            Some(p) => (p, None),
            None => render_plan(root, db, m, &mut plan, scope.as_ref())?,
        };
        let p = cut::get(db, m.id, id)?.context("渲染后缺少进度")?;
        ensure!(
            domain::delivery::handoff(
                reuse,
                direct,
                &rendered.phase,
                &p.phase,
                p.ordinal == ordinal,
                p.version() == rendered.version()
            ),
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
            let tx = db.unchecked_transaction()?;
            ensure!(
                tx.execute(
                    "INSERT INTO keyword_skips VALUES(?,?)",
                    params![p.version(), check.result.to_string()]
                )? == 1,
                "关键词跳过记录冲突"
            );
            cut::finish(&tx, m.id, id, &p, None)?;
            tx.commit()?;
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
                    domain::ClipOutcome {
                        skipped: true,
                        receipt: false,
                        verified: false,
                        rejected: false,
                    }
                ),
                "关键词跳过后进度异常"
            );
            if next.is_none() {
                reply::put(json!({"phase":"done","next":"queue","completed":true}));
                return profile::publish(root, m, db);
            }
            continue;
        }
        if !reuse {
            reply::put(
                json!({"next":"review_creative","completed":false,"target":target,
                "version":p.version(),"folder":p.target(),"direct_pending":direct}),
            );
            println!(
                "请先查看成片并完成创作复审，当前版本 {} 尚未锁定或投稿",
                p.version()
            );
            return Ok(());
        }
        if let Some(path) = creative.take() {
            posting::seal(job, p.version(), target, scope.as_ref(), path)?;
        }
        let Some(ref run) = scope else { return Ok(()) };
        cut::submit(root, db, m.id, id, &p, true, Some(run))?;
        let (item,verified,rejected)=db.query_row("SELECT bvid,title,state,uid,error,zone_ok,season_ok,statement_ok,public_ok,
            EXISTS(SELECT 1 FROM season_tasks t WHERE t.bvid=posts.bvid AND t.target=posts.target AND t.status!='verified') AS deferred,
            state AS moderation,error IS NOT NULL AS failed FROM posts WHERE version=? AND member_id=? AND live_id=?",
            params![p.version(),m.id,live],|r| {
                let flags=domain::Publication::read(r,true)?;
                let mut data=json!({"ordinal":ordinal,"version":p.version(),"bvid":r.get::<_,String>(0)?,
                    "title":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,"uid":r.get::<_,String>(3)?});
                let rejected=data["state"]=="rejected" && !flags.error;
                let verified=domain::delivery::progress(&flags,r.get("deferred")?);
                data["verified"]=json!(domain::checked(&flags));
                data["archive_verified"]=json!(verified);
                data["delivery"]=json!(domain::delivery::outcome(verified,flags.public,rejected,flags.collection));
                Ok((data,verified,rejected))
            }).context("缺少当前回执")?;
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
                domain::ClipOutcome {
                    skipped: false,
                    receipt,
                    verified,
                    rejected,
                }
            ),
            "回执或进度不符，停止直发"
        );
        if legacy_resume && next.is_some() {
            reply::put(json!({"phase":"ready","next":"inspect_watch","completed":false}));
            return Ok(());
        }
        if next.is_none() {
            reply::put(json!({"phase":"done","next":"queue","completed":true}));
            return profile::publish(root, m, db);
        }
    }
    bail!("进度未结束，请核对队列")
}
