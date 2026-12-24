// Local review only. Read existing artifacts without advancing a job.
use super::*;
use std::io::{BufRead, BufReader};

fn timestamp_arg(ns: i64) -> String {
    let (whole, frac) = domain::codec::split_seconds(ns);
    format!("{whole}.{frac:09}")
}

fn transcript(path: &Path, args: &[String]) -> Result<()> {
    let range = match args {
        [] => None,
        [a, b] => Some(
            domain::codec::interval(a.as_bytes(), b.as_bytes())
                .context("请给出非负的起止秒数，结束时间应晚于开始时间")?,
        ),
        _ => bail!("提供起止秒数，或省略以显示全文"),
    };
    for line in BufReader::new(fs::File::open(path)?).lines() {
        let v: Value = serde_json::from_str(&line?)?;
        let start = plan::nanos(&v["start"])?;
        let end = plan::nanos(&v["end"])?;
        if let Some((a, b)) = range {
            if !domain::keyword_overlap(start, end, a, b) {
                continue;
            }
            if let (Some(times), Some(tokens)) = (v["times"].as_array(), v["tokens"].as_array())
                && keywords::aligned_tokens(&v, v["text"].as_str().context("缺少文本")?, start, end)
                    .is_some()
            {
                for (i, (time, word)) in times.iter().zip(tokens).enumerate() {
                    let t = plan::nanos(time)?;
                    let next = times
                        .get(i + 1)
                        .map(plan::nanos)
                        .transpose()?
                        .unwrap_or(end);
                    if domain::keyword_overlap(t, next, a, b) {
                        print!("{:.2}{}", t as f64 / 1e9, word.as_str().context("词异常")?);
                        reply::append("tokens", json!({"start":time,"word":word}));
                    }
                }
                println!();
                continue;
            }
        }
        println!(
            "{:.1} {}",
            start as f64 / 1e9,
            v["text"].as_str().context("缺少文本")?
        );
        reply::append("segments", v);
    }
    Ok(())
}

fn decoder(path: &Path, t: i64) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-protocol_whitelist",
        "file",
    ]);
    if t > 0 {
        cmd.args(["-ss", &timestamp_arg(t)]);
    }
    cmd.arg("-i").arg(path);
    cmd
}

// A separately named study can exercise the full illustrated template
// without changing any saved preferences, the active pin or the real plan.
fn study_layout(meta: &mut Value, art: &Value) -> Result<()> {
    let name = art["creative_name"]
        .as_str()
        .filter(|s| !s.trim().is_empty());
    if !domain::wire::trial(
        art.get("study_layout").map(|v| v == true),
        art["chapters"].is_array(),
        name,
        meta["creative"]["name"].as_str(),
        meta["creative"]["portrait_template"]["name"].as_str(),
    )
    .context("版式试样须有题图并使用独立名称")?
    {
        return Ok(());
    }
    let name = name.context("版式试样须另取创意名")?;
    for key in ["chapter_templates", "motion_templates", "mark_templates"] {
        let slot = &mut meta["design"][key];
        if slot.is_null() {
            *slot = json!([]);
        }
        let names = slot.as_array_mut().context("模板登记格式错误")?;
        if !names.iter().any(|v| v == name) {
            names.push(json!(name));
        }
    }
    Ok(())
}

#[test]
fn layout_trial_requires_a_separate_name_and_preserves_the_pin() -> Result<()> {
    let mut m = json!({"creative":{"name":"固定","portrait_template":{"name":"固定","fingerprint":"old"}},
        "design":{"chapter_templates":["固定"],"motion_templates":["固定"]}});
    let before = m.clone();
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join(".tmp"))?;
    let path = ".tmp/art.json";
    fs::write(root.join(path), r#"{"beats":[],"marks":[],"chapters":[]}"#)?;
    study_layout(&mut m, &story_file(root, path, false)?)?;
    assert_eq!(m, before);
    assert!(
        study_layout(
            &mut m,
            &json!({"study_layout":true,"creative_name":"固定","chapters":[]})
        )
        .is_err()
    );
    assert!(study_layout(&mut m, &json!({"study_layout":true,"creative_name":"试排"})).is_err());
    fs::write(
        root.join(path),
        r#"{"study_layout":true,"creative_name":"试排","chapters":[{"at":1}]}"#,
    )?;
    assert!(story_file(root, path, false).is_err());
    study_layout(&mut m, &story_file(root, path, true)?)?;
    assert_eq!(m["creative"], before["creative"]);
    assert_eq!(m["design"]["chapter_templates"], json!(["固定", "试排"]));
    assert_eq!(m["design"]["mark_templates"], json!(["试排"]));
    Ok(())
}

fn story_file(root: &Path, file: &str, study: bool) -> Result<Value> {
    ensure!(
        file.starts_with(".tmp/") && file.ends_with(".json"),
        "请指定 .tmp 下的题图方案"
    );
    let art: Value = serde_json::from_slice(&fs::read(ledger::safe(root, file)?)?)?;
    let keys = art
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect::<Vec<_>>());
    ensure!(
        domain::wire::story(keys.as_deref(), study),
        "仅允许主题、章节题图、重音和重点词底色。电台角色部件、创意及试排参数仅供 --art 使用"
    );
    Ok(art)
}

struct Origin {
    id: String,
    signature: String,
    version: Option<String>,
}

// Check the stored candidate before any authorized, ephemeral artwork/title edits.
fn origin(job: ledger::Job, batch: &ledger::Batch, plan: &Value, n: usize) -> Result<Origin> {
    plan::check_saved(job, batch, plan)?;
    let clips = plan["clips"].as_array().context("缺少候选")?;
    let clip = clips
        .get(n.checked_sub(1).context("序号从 1 开始")?)
        .context("无此候选")?;
    let row = job
        .db
        .query_row(
            "SELECT c.clip_id,c.signature,CASE WHEN c.state='posted' AND p.state='public'
           AND p.public_ok=1 AND p.error IS NULL THEN v.version END
         FROM candidates c LEFT JOIN posts p USING(member_id,live_id,clip_id)
         LEFT JOIN render_versions v ON v.version=p.version AND v.clip_id=c.clip_id
         WHERE c.batch=? AND c.member_id=? AND c.live_id=? AND c.position=?",
            rusqlite::params![batch.id, job.member, job.live, n],
            |r| {
                Ok(Origin {
                    id: r.get(0)?,
                    signature: r.get(1)?,
                    version: r.get(2)?,
                })
            },
        )
        .context("原候选未登记")?;
    ensure!(
        domain::review_target(
            plan::belongs_to(plan, job.member),
            plan["live_id"] == job.live,
            clip["clip_id"] == row.id,
            plan::signature(clip)? == row.signature,
            n,
            clips.len()
        ),
        "候选编号、位置或原始内容不符，不能用修改后的剪点替代原稿"
    );
    Ok(row)
}

#[test]
fn preview_must_start_from_the_recorded_candidate() -> Result<()> {
    let d = tempfile::tempdir()?;
    let (db, plan) = ledger::sample_post(d.path())?;
    let job = ledger::Job {
        db: &db,
        root: d.path(),
        member: 7,
        live: "42",
    };
    let batch = job.batch()?;
    assert_eq!(origin(job, &batch, &plan, 1)?.version.as_deref(), Some("v"));
    for (key, bad) in [
        ("/member_id", json!(7)),
        ("/live_id", json!("43")),
        ("/revision", json!(1)),
        ("/clips/0/clip_id", json!("b")),
        ("/clips/0/parts/0/0", json!(2)),
        ("/clips/0/lines/0/2", json!("替换")),
    ] {
        let mut changed = plan.clone();
        *changed.pointer_mut(key).unwrap() = bad;
        assert!(origin(job, &batch, &changed, 1).is_err(), "{key}");
    }
    assert!(origin(job, &batch, &plan, 0).is_err());
    db.execute("UPDATE posts SET public_ok=0", [])?;
    assert!(origin(job, &batch, &plan, 1)?.version.is_none());
    db.execute("UPDATE candidates SET position=2", [])?;
    assert!(origin(job, &batch, &plan, 1).is_err());
    Ok(())
}

// Preview material is local. The host supplies source_ref and each cursor.
// These observations never enter the independent watch ledger.
fn native_review(
    root: &Path,
    file: &str,
    task: &str,
    radio: bool,
    range: Option<domain::viewing::Span>,
    file_limit: bool,
) -> Result<()> {
    let source = watch_media::probe(root, file, radio)?;
    let (floor, end) = range.unwrap_or_else(|| source.bounds());
    domain::viewing::relative(source.bounds(), (floor, end)).context("预览超出有效轨道")?;
    let mut limits = watch_media::Limits::default();
    if file_limit {
        // The size of a full source says little about an encoded excerpt.
        let cap = if range.is_some() {
            domain::viewing::smaller(end - floor)
        } else {
            domain::viewing::rejected_span(end - floor, source.bytes)
        };
        limits.fallback_ns = Some(cap.context("被拒收的范围无法继续切分")?);
    }
    let mut edge = floor;
    while edge < end {
        let (piece, guard) =
            watch_media::prepare_range(root, &source, edge, end, limits.fallback_ns)?;
        let (start, stop) = piece.span;
        ensure!(start == edge && edge < stop && stop <= end, "预览未推进");
        if file_limit && stop < end {
            limits.fallback_ns = Some(stop - start);
        }
        let mut windows = vec![];
        let mut pos = 0;
        while pos < stop - start {
            let ask = domain::viewing::window(pos, stop - start, limits.window_ns)
                .context("预览窗口无效")?;
            let sampling = (!radio).then(|| domain::viewing::review_sampling(range.is_some()));
            windows.push(watch::view_parameters(ask, sampling)?);
            pos = ask.1;
        }
        let mut path = ledger::safe(root, &piece.media.path)?;
        if let Some(tmp) = guard {
            ensure!(path.parent() == Some(tmp.path()), "预览分片目录异常");
            let out = ledger::safe(root, format!(".tmp/preview-{}.mp4", Uuid::new_v4()))?;
            ledger::publish_directory(root, &path, &out)?;
            register(root, task, &out)?;
            path = out;
        }
        reply::append(
            "native_review",
            json!({
                "input":file,"original_ns":piece.span,"bytes":piece.media.bytes,"file_limit_fallback":file_limit,
                "get_metadata":{"path":path},"video_view":windows,
                "detail_sampling":(!radio).then(|| {
                    let (fps, resolution) = domain::viewing::review_sampling(true);
                    json!({"fps":fps,"resolution":resolution})
                })
            }),
        );
        edge = stop;
    }
    Ok(())
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if let [mode, task, path] = args
        && mode == "review"
    {
        return approve_replacement(root, task, path);
    }
    if let [mode, id, flag] = args
        && mode == "finish"
        && flag == "--reviewed"
    {
        return finish(root, id);
    }
    let task = Uuid::new_v4().to_string();
    let (args, task) = match args {
        [args @ .., flag, id] if flag == "--task" => {
            ensure!(domain::task_name(id.as_bytes()), "预览任务名异常");
            (args, id.as_str())
        }
        _ => (args, task.as_str()),
    };
    if let [mode, key, kind, rest @ ..] = args
        && matches!(mode.as_str(), "design" | "clip")
    {
        let db = recordings::open(root)?;
        let m = profile::resolve(root, key)?;
        let info = profile::brief(root, &m)?;
        let radio = kind == "radio";
        // Explicit layout studies are local files only. They are never registered
        // as replacements for a posted clip, even if the candidate id is known.
        let (rest, story, approved) = match rest {
            [args @ .., flag, file, check, prior]
                if flag == "--story"
                    && check == "--match-video"
                    && mode == "clip"
                    && kind == "live" =>
            {
                ensure!(domain::task_name(prior.as_bytes()), "预览任务名异常");
                ensure!(prior != task, "复现须用独立任务名");
                (args, Some(story_file(root, file, false)?), Some(prior))
            }
            [args @ .., flag, file] if flag == "--art" && mode == "clip" => {
                (args, Some(story_file(root, file, true)?), None)
            }
            _ => (rest, None, None),
        };
        let study = story.is_some() && approved.is_none();
        let (rest, headline) = match rest {
            [_, _, flag, title] if mode == "clip" && flag == "--headline" => {
                ensure!(!title.trim().is_empty(), "预览标题不能为空");
                (&rest[..2], Some(title))
            }
            _ => (rest, None),
        };
        let clip_args;
        let rest = if mode == "clip" {
            let [live, n] = rest else {
                bail!("preview clip 成员 live或radio 场次 序号")
            };
            clip_args = [live.clone(), "0".into(), "--clip".into(), n.clone()];
            &clip_args[..]
        } else {
            rest
        };
        let (rest, clip_no) = match rest {
            [live, _, flag, n] if (!radio || mode == "clip") && flag == "--clip" => {
                (&rest[..2], Some((live, n.parse::<usize>()?)))
            }
            _ => (rest, None),
        };
        let (path, time, date) = match (kind.as_str(), rest) {
            ("radio", []) => (root.to_owned(), 0, "设计预览".to_string()),
            ("live" | "radio", [live, t]) if !radio || mode == "clip" => {
                let (file,date,recording):(String,String,String)=db.query_row("SELECT source_path,started_at,kind FROM recordings WHERE member_id=? AND live_id=?",rusqlite::params![m.id,live],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
                ensure!(
                    domain::viewing::matches_recording(kind, &recording),
                    "场次类型不匹配，视频用 live，电台用 radio"
                );
                ensure!(file.starts_with("Source/"), "请用登记的原片");
                (
                    ledger::safe(root, file)?,
                    domain::codec::parse_ns(t.as_bytes()).context("预览时间无效")?,
                    date,
                )
            }
            _ => bail!("preview design 成员 radio 或 live 场次 秒数"),
        };
        let mut meta = json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"date":date,"color":info["palette"],"radio":radio,"design":profile::design(&db,m.id,radio)?,"creative":designs::active(&designs::open(root)?,m.id,kind)?});
        if let Some((live, n)) = clip_no {
            let job = ledger::Job {
                db: &db,
                root,
                member: m.id,
                live,
            };
            let batch = job.batch()?;
            let file = batch.plan.as_deref().context("缺少已保存方案")?;
            let mut plan: Value = serde_json::from_slice(&fs::read(ledger::safe(root, file)?)?)?;
            let source = origin(job, &batch, &plan, n)?;
            let clip = plan["clips"]
                .get_mut(n.checked_sub(1).context("序号从 1 开始")?)
                .context("无此候选")?;
            if source.version.is_none() {
                watch::require(job, std::slice::from_ref(clip))?;
            }
            if let Some(title) = headline {
                clip["art"]["headline"] = json!(title);
            } else if source.version.is_some()
                && clip["art"].get("headline").is_none()
                && clip.get("watch").is_none()
            {
                // Legacy covers used the directory label only when no headline existed.
                clip["art"]["headline"] = clip["title"].clone();
            }
            if let Some(art) = &story {
                for (key, value) in art.as_object().unwrap() {
                    if key != "study_layout" {
                        clip["art"][key] = value.clone();
                    }
                }
            }
            plan::check_titles(clip)?;
            let cast = guests::load(root, &m, std::slice::from_ref(clip), n)?;
            meta = pipeline::visual(root, &db, &m, live)?;
            ensure!(meta["radio"] == radio, "场次类型已变更，请核实原片");
            meta["color"] = cast.host;
            meta["speakers"] = cast.speakers;
            let data = if radio {
                Value::Null
            } else {
                render::probe(&path)?
            };
            let format = render::features(&data, &meta, clip)?.0.format;
            let portrait = format == domain::art::Format::Portrait;
            ensure!(
                domain::art::preview_allowed(
                    format,
                    approved.is_some(),
                    story
                        .as_ref()
                        .is_some_and(|s| s.get("study_layout").is_some())
                ),
                "固定版式试排与复现仅适用于竖屏直播"
            );
            if study {
                reply::put(json!({"study_only":true}));
            }
            if let Some(art) = &story
                && study
                && portrait
            {
                study_layout(&mut meta, art)?;
                // A story-only preview still verifies the current pin. Only a
                // separately named candidate gets a temporary reference.
                if let Some(name) = clip["art"]["creative_name"].as_str()
                    && meta["creative"]["portrait_template"]["name"] != name
                {
                    let fingerprint = render::portrait_signature(root, &meta, name)?;
                    meta["creative"] = json!({"name":name,"portrait_template":{"name":name,"fingerprint":fingerprint}});
                }
            }
            let guide = render::features(&data, &meta, clip)?.0.guide();
            reply::put(json!({"authoring":guide}));
            if mode == "clip" {
                let full_title =
                    pipeline::cover_title(meta["prefix"].as_str().context("缺少投稿前缀")?, clip)?;
                ensure!(
                    recordings::verify_source(&db, m.id, live.parse()?, &path)? == meta["digest"],
                    "原片已变更"
                );
                meta["path"] = json!(path.strip_prefix(root)?);
                let temp = tempfile::tempdir_in(ledger::safe(root, ".tmp")?)?;
                let folder = temp.path().join("sample");
                let pinned = render::review_clip(root, &meta, clip, &folder)?;
                let video = integrity::digest(&folder.join("视频.mp4"))?;
                let cover = integrity::digest(&folder.join("封面.jpg"))?;
                let replacement = !study && source.version.is_some();
                let packet = if replacement {
                    let q = quality(&folder)?;
                    let (rate, frames) = output_clock(&q)?;
                    let hashes = json!({"视频.mp4":video,"封面.jpg":cover});
                    Some(creative_packet(
                        task,
                        clip,
                        &hashes,
                        rate,
                        frames,
                        &mut Vec::new(),
                        &guide,
                    )?)
                } else {
                    None
                };
                let rules = if let Some(prior) = approved {
                    let rel = format!(".tmp/preview-{prior}-视频.mp4");
                    let original = ledger::safe(root, &rel)?;
                    let original_video = integrity::digest(&original)?;
                    let registered = ledger::exists(
                        &db,
                        "SELECT 1 FROM review_files f JOIN review_origins o USING(task)
                         WHERE task=? AND path=? AND identity=? AND o.batch=? AND o.revision=?
                         AND o.position=? AND o.clip_id=? AND o.signature=? AND o.version=?
                         AND o.study=1 AND o.video_digest=?",
                        rusqlite::params![
                            prior,
                            rel,
                            ledger::identity(&original)?,
                            batch.id,
                            batch.revision,
                            n,
                            source.id,
                            source.signature,
                            source.version,
                            original_video
                        ],
                    )?;
                    ensure!(
                        domain::matched_render(
                            pinned,
                            !clip["art"]["creative_name"].is_null()
                                || clip["art"].get("study_layout").is_some(),
                            registered,
                            source.version.is_some(),
                            video == original_video
                        ),
                        "须使用固定模板、已公开候选及未变动的已审视频，且重渲染视频摘要必须相同"
                    );
                    reply::put(
                        json!({"video_only":true,"matched_task":prior,"video_digest":video}),
                    );
                    integrity::hash(titles::video_only_rules().as_bytes())
                } else {
                    integrity::hash(titles::PREVIEW_RULES.as_bytes())
                };
                for name in ["视频.mp4", "封面.jpg"] {
                    let out = ledger::safe(root, format!(".tmp/preview-{task}-{name}"))?;
                    ensure!(!out.try_exists()?, "审片文件已存在");
                    ledger::publish_directory(root, &folder.join(name), &out)?;
                    register(root, task, &out)?;
                }
                native_review(
                    root,
                    &format!(".tmp/preview-{task}-视频.mp4"),
                    task,
                    false,
                    None,
                    false,
                )?;
                let tx = db.unchecked_transaction()?;
                tx.execute(
                    "INSERT INTO review_origins VALUES(?,?,?,?,?,?,?,?,?)",
                    rusqlite::params![
                        task,
                        batch.id,
                        batch.revision,
                        n,
                        source.id,
                        source.signature,
                        source.version,
                        study,
                        video
                    ],
                )?;
                let Some(packet) = packet else {
                    tx.commit()?;
                    println!("仅供本地设计比较，未登记为换稿文件");
                    return Ok(());
                };
                let board = json!({"parts":clip["parts"],"storyboard":clip["storyboard"]});
                tx.execute(
                    "INSERT INTO review_directions(task,rules,board) VALUES(?,?,?)",
                    rusqlite::params![task, rules, board.to_string()],
                )?;
                tx.execute(
                    "INSERT INTO review_titles VALUES(?,?,?,?)",
                    rusqlite::params![task, full_title, video, cover],
                )?;
                tx.commit()?;
                println!("{}", serde_json::to_string_pretty(&packet)?);
                reply::append("creative_reviews", packet);
                reply::put(json!({"next":"review_creative","task":task}));
                return Ok(());
            }
            meta["sample_clip"] = clip.clone();
        }
        pipeline::assets(root, &meta["design"])?;
        let temp = tempfile::tempdir_in(ledger::safe(root, ".tmp")?)?;
        render::sample(root, &meta, &path, time, temp.path())?;
        for name in ["封面", "正片"] {
            let out = ledger::safe(root, format!(".tmp/preview-{}-{name}.jpg", Uuid::new_v4()))?;
            ledger::publish_directory(root, &temp.path().join(format!("{name}.jpg")), &out)?;
            register(root, task, &out)?;
        }
        return Ok(());
    }
    let [mode, file, rest @ ..] = args else {
        bail!("preview native|text 文件 参数")
    };
    if matches!(mode.as_str(), "audio" | "frames") {
        bail!(
            "旧审片入口已移除。视频和音频请用 preview native 媒体 [起点秒数 终点秒数]，静态封面用 view_image 直接查看"
        )
    }
    let path = ledger::safe(root, file)?;
    if mode == "report" {
        ensure!(
            file.starts_with("Export/") && path.is_dir(),
            "请指定本地导出目录"
        );
        return report(root, &path, rest, task);
    }
    ensure!(path.is_file(), "找不到文件");
    if mode == "native" {
        let db = recordings::open(root)?;
        let radio = if file.starts_with("Source/") {
            let kind: String = db
                .query_one(
                    "SELECT kind FROM recordings WHERE source_path=? AND status='downloaded'",
                    [file],
                    |r| r.get(0),
                )
                .context("请先登记原片")?;
            domain::viewing::radio(&kind).context("原片类型不明")?
        } else {
            ensure!(
                file.ends_with(".mp4")
                    && (file.starts_with("Export/")
                        || (file.starts_with(".tmp/preview-")
                            && file.ends_with("-视频.mp4")
                            && ledger::exists(
                                &db,
                                "SELECT 1 FROM review_files WHERE path=? AND identity=?",
                                rusqlite::params![file, ledger::identity(&path)?]
                            )?)),
                "请指定登记的原片、导出成片或试剪成片"
            );
            false
        };
        let (rest, file_limit) = match rest {
            [params @ .., flag] if flag == "--file-limit" => (params, true),
            _ => (rest, false),
        };
        let range = match rest {
            [] => None,
            [a, b] => Some(
                domain::codec::interval(a.as_bytes(), b.as_bytes())
                    .context("请提供有效起止秒数")?,
            ),
            _ => bail!("preview native 媒体 [起点 终点] [--file-limit]"),
        };
        native_review(root, file, task, radio, range, file_limit)?;
        reply::put(json!({"task":task,"next":"get_metadata"}));
        return Ok(());
    }
    if mode == "text" {
        ensure!(
            file.starts_with(".tmp/") && file.ends_with(".jsonl"),
            "请使用项目转录文件"
        );
        return transcript(&path, rest);
    }
    bail!("未知预览类型")
}
fn register(root: &Path, task: &str, out: &Path) -> Result<()> {
    let path = out.strip_prefix(root)?.to_str().context("路径无效")?;
    recordings::open(root)?.execute(
        "INSERT INTO review_files VALUES(?,?,?)",
        rusqlite::params![path, task, ledger::identity(out)?],
    )?;
    println!("审片任务 {task}\n{}", out.display());
    reply::append("files", json!({"task":task,"path":path}));
    Ok(())
}
fn finish(root: &Path, task: &str) -> Result<()> {
    let db = recordings::open(root)?;
    let mut stmt = db.prepare("SELECT path,identity,task FROM review_files WHERE task=?")?;
    let rows = stmt
        .query_map([task], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "无此审片任务");
    for (rel, identity, owner) in rows {
        let path = ledger::safe(root, &rel)?;
        let exists = path.try_exists()?;
        ensure!(
            domain::preview_owned(
                !identity.is_empty(),
                task == owner,
                rel.starts_with(".tmp/preview-")
                    && path.parent() == Some(root.join(".tmp").as_path()),
                exists,
                !exists || ledger::identity(&path)? == identity
            ),
            "预览文件变动，停止清理"
        );
        if exists {
            fs::remove_file(path)?;
        }
        db.execute(
            "DELETE FROM review_files WHERE path=? AND task=?",
            [&rel, task],
        )?;
        println!("已清理 {rel}");
        reply::append("removed", json!(rel));
    }
    db.execute("DELETE FROM review_clips WHERE task=?", [task])?;
    db.execute("DELETE FROM review_directions WHERE task=?", [task])?;
    db.execute("DELETE FROM review_titles WHERE task=?", [task])?;
    db.execute("DELETE FROM review_origins WHERE task=?", [task])?;
    Ok(())
}

// The formal folder includes the render version. Local exports have an
// immutable per-revision folder. Never use the title alone as an identity.
fn binding(folder: &str, clip: &Value, files: &Value) -> Result<String> {
    Ok(integrity::hash(&serde_json::to_vec(&(
        folder,
        &clip["parts"],
        &clip["storyboard"],
        files,
    ))?))
}

pub fn read_review(root: &Path, path: &str) -> Result<Value> {
    let path = ledger::safe(root, path)?;
    ensure!(path.is_file(), "请提供项目内的创作复审 JSON 文件");
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn accept_review(folder: &str, clip: &Value, hashes: &Value, review: &Value) -> Result<()> {
    let key = binding(folder, clip, hashes)?;
    let board = plan::project(&clip["storyboard"], |s| s);
    let notes = plan::project(review, |s| s);
    let cuts = domain::cues::ranges(&plan::node(&clip["parts"])).context("复审缺少剪点")?;
    if !domain::director::accept(&board, &cuts, &notes, &key) {
        reply::put(
            json!({"error":"creative_review_required","next":"review_creative",
            "part":domain::director::check(&board,&cuts,&notes,true)}),
        );
        bail!(
            "请按当前 preview report --cuts 的 binding 和原片 at 逐镜填写 observation，复核 story、rhythm、presentation。有问题先返修，仅通过后填写 verdict=pass"
        );
    }
    Ok(())
}

fn approve_replacement(root: &Path, task: &str, path: &str) -> Result<()> {
    ensure!(domain::task_name(task.as_bytes()), "审片任务名异常");
    let notes = read_review(root, path)?;
    let db = recordings::open(root)?;
    let tx = db.unchecked_transaction()?;
    let (board,video,cover):(String,String,String)=tx.query_row(
        "SELECT d.board,t.video_digest,t.cover_digest FROM review_directions d JOIN review_titles t USING(task)
          WHERE d.task=? AND d.notes IS NULL",[task],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
        .context("没有待复审的换片版本")?;
    for (name, expected) in [("视频.mp4", &video), ("封面.jpg", &cover)] {
        let rel = format!(".tmp/preview-{task}-{name}");
        let media = ledger::safe(root, &rel)?;
        ensure!(
            ledger::exists(
                &tx,
                "SELECT 1 FROM review_files WHERE task=? AND path=? AND identity=?",
                rusqlite::params![task, rel, ledger::identity(&media)?]
            )? && integrity::digest(&media)? == *expected,
            "换片预览已变动，请重新制作"
        );
    }
    accept_review(
        task,
        &serde_json::from_str(&board)?,
        &json!({"视频.mp4":video,"封面.jpg":cover}),
        &notes,
    )?;
    ensure!(tx.execute("INSERT INTO review_clips(task,member_id,live_id,clip_id,rules,video_digest,cover_digest)
        SELECT o.task,c.member_id,c.live_id,c.clip_id,d.rules,t.video_digest,t.cover_digest
        FROM review_origins o JOIN review_directions d USING(task) JOIN review_titles t USING(task)
        JOIN candidates c ON c.clip_id=o.clip_id AND c.batch=o.batch AND c.signature=o.signature
        WHERE o.task=? AND o.study=0 AND o.version IS NOT NULL AND o.video_digest=t.video_digest",
        [task])?==1,"换片来源已变化");
    ensure!(
        tx.execute(
            "UPDATE review_directions SET notes=? WHERE task=? AND notes IS NULL",
            rusqlite::params![notes.to_string(), task]
        )? == 1,
        "复审记录冲突"
    );
    tx.commit()?;
    reply::put(
        json!({"task":task,"creative_reviewed":true,"next":"check_replacement_authorization"}),
    );
    println!("已记录换片创作复审，未上传");
    Ok(())
}

fn output_clock(q: &Value) -> Result<(domain::Rate, usize)> {
    let (n, d) = q["rate"]
        .as_str()
        .context("缺少帧率")?
        .split_once('/')
        .context("帧率无效")?;
    let rate = domain::Rate(n.parse()?, d.parse()?);
    ensure!(rate.0 > 0 && rate.1 > 0, "帧率无效");
    let frames = usize::try_from(q["frames"].as_u64().context("缺少成片帧数")?)?;
    Ok((rate, frames))
}
// References point back to the real plan, never to a second set of
// hand-written effect times in the storyboard.
fn review_cues(row: &Value) -> Result<Vec<(String, i64, Option<i64>)>> {
    let mut cues = Vec::new();
    for (name, items) in [
        ("lines", &row["lines"]),
        ("art.reactions", &row["art"]["reactions"]),
    ] {
        for (i, item) in items.as_array().into_iter().flatten().enumerate() {
            cues.push((
                format!("{name}[{i}]"),
                plan::nanos(&item[0])?,
                Some(plan::nanos(&item[1])?),
            ));
        }
    }
    for name in ["chapters", "beats", "marks"] {
        for (i, item) in row["art"][name]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            cues.push((format!("art.{name}[{i}]"), plan::nanos(&item["at"])?, None));
            if name == "chapters" {
                for (k, layer) in item["layers"].as_array().into_iter().flatten().enumerate() {
                    cues.push((
                        format!("art.chapters[{i}].layers[{k}]"),
                        plan::nanos(&layer["at"])?,
                        None,
                    ));
                }
            }
        }
    }
    Ok(cues)
}
fn creative_packet(
    rel: &str,
    row: &Value,
    hashes: &Value,
    rate: domain::Rate,
    frames: usize,
    times: &mut Vec<i64>,
    guide: &Value,
) -> Result<Value> {
    let starts = render::shot_frames(row, rate)?;
    let events = review_cues(row)?;
    let mut shots = Vec::new();
    for (i, group) in starts.iter().enumerate() {
        let mut cues = Vec::new();
        for (j, &first) in group.iter().enumerate() {
            let end = group
                .get(j + 1)
                .copied()
                .or_else(|| starts.get(i + 1).and_then(|g| g.first()).copied())
                .unwrap_or(frames);
            let mid = domain::director::sample(first, end, frames).context("分镜超出成片")?;
            let seek = domain::boundary::seek(mid, rate).context("分镜取帧时间越界")?;
            times.push(seek);
            let shots = &row["storyboard"]["parts"][i];
            let a = plan::nanos(&shots[j]["at"])?;
            let b = plan::nanos(
                shots
                    .get(j + 1)
                    .map(|s| &s["at"])
                    .unwrap_or(&row["parts"][i][1]),
            )?;
            let refs = events
                .iter()
                .filter(|(_, start, end)| domain::director::in_shot(a, b, *start, *end))
                .map(|(key, _, _)| key)
                .collect::<Vec<_>>();
            cues.push(json!({"shot":shots[j],"plan_refs":refs,
                "frames":[first,end],"sample_seconds":timestamp_arg(seek)}));
        }
        shots.push(cues);
    }
    Ok(
        json!({"binding":binding(rel,row,hashes)?,"format":guide["format"],
        "rate":format!("{}/{}",rate.0,rate.1),"intent":row["storyboard"]["intent"],"parts":shots,
        "review":{"story":"起因、语境、铺垫与结尾","rhythm":"节奏、原声与接缝，留意重音慢回落或短句保持",
            "presentation":guide["focus"].as_str().unwrap_or("核实原片类型后分别检查封面、字幕和实际画面，电台原片只听声音"),
            "parts":"按组逐镜回传原片 at 与成片 observation","verdict":"pass 或 revise"}}),
    )
}

fn report(root: &Path, dir: &Path, args: &[String], task: &str) -> Result<()> {
    use rusqlite::OptionalExtension;
    let rel = dir.strip_prefix(root)?.to_str().context("目录名异常")?;
    let db = recordings::open(root)?;
    let raw: Option<String> = db
        .query_row("SELECT state FROM local_tasks WHERE folder=?", [rel], |r| {
            r.get(0)
        })
        .optional()?;
    let saved: Value = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    if let Some(rows) = saved["items"].as_array() {
        for row in rows.iter().filter(|r| r["status"] == "done") {
            local::verify(root, rel, row)?;
        }
    }
    let mut guide = Value::Null;
    let items = match args {
        [] => Value::Null,
        [flag] if flag == "--cuts" => {
            let plan: Value = serde_json::from_slice(&fs::read(
                saved["plan"]
                    .as_str()
                    .context("正式版须在 --cuts 后指定已保存方案")?,
            )?)?;
            ensure!(
                saved["plan_hash"] == integrity::hash(&serde_json::to_vec(&plan)?),
                "本地方案已变，请重新导出"
            );
            let mut items = saved["items"].clone();
            guide = saved["guide"].clone();
            for item in items.as_array_mut().context("缺少本地条目")? {
                let pos = item["ordinal"]
                    .as_u64()
                    .and_then(|n| n.checked_sub(1))
                    .context("无效序号")?;
                let clip = &plan["clips"][usize::try_from(pos)?];
                ensure!(
                    item["parts"] == clip["parts"] && item["storyboard"] == clip["storyboard"],
                    "分镜或剪点已变化"
                );
                item["art"] = clip["art"].clone();
                item["lines"] = clip["lines"].clone();
            }
            items
        }
        [flag, path] if flag == "--cuts" => {
            let plan: Value = serde_json::from_slice(&fs::read(path)?)?;
            let clips = plan["clips"].as_array().context("缺少候选")?;
            let formal: Option<(i64, String, String, String, usize)> = db
                .query_row(
                    "SELECT c.member_id,c.live_id,c.clip_id,c.signature,c.position
                 FROM render_versions v JOIN candidates c USING(clip_id) WHERE v.folder=?",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            if let Some((member, live, id, signature, n)) = formal {
                let mut row = clips
                    .get(n.checked_sub(1).context("无效序号")?)
                    .context("方案缺少待审条目")?
                    .clone();
                ensure!(
                    domain::review_target(
                        plan::belongs_to(&plan, member),
                        plan["live_id"] == live,
                        row["clip_id"] == id,
                        plan::signature(&row)? == signature,
                        n,
                        clips.len()
                    ),
                    "请提供该版本的已保存方案"
                );
                guide = plan::capabilities(
                    ledger::Job {
                        root,
                        db: &db,
                        member,
                        live: &live,
                    },
                    std::slice::from_ref(&row),
                )?
                .remove(0);
                row["dir"] = json!(format!(
                    "{n:02}-{}",
                    row["title"].as_str().context("缺少标题")?
                ));
                json!([row])
            } else {
                plan["clips"].clone()
            }
        }
        _ => bail!("可选 --cuts [方案.json]"),
    };
    ensure!(args.is_empty() || items.is_array(), "缺少剪点");
    let mut entries = fs::read_dir(dir)?
        .map(|x| x.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    let mut seconds = 0.;
    let mut bytes = 0;
    let mut count = 0;
    for entry in entries {
        if !entry.is_dir() {
            continue;
        }
        let folder = ledger::safe(root, entry.strip_prefix(root)?)?;
        let q = quality(&folder)?;
        let t = q["duration"].as_f64().unwrap();
        if let Some(rows) = items.as_array() {
            let name = folder.file_name().unwrap().to_string_lossy();
            let row = rows
                .iter()
                .enumerate()
                .find(|(i, r)| match r["dir"].as_str() {
                    Some(expected) => expected == name,
                    None => format!("{:02}-{}", i + 1, r["title"].as_str().unwrap_or("")) == name,
                })
                .context("目录与方案不匹配")?
                .1;
            let mut times = vec![0i64];
            let (rate, frames) = output_clock(&q)?;
            let step = rate.1 as f64 / rate.0 as f64;
            let mut elapsed = 0usize;
            for pair in row["parts"].as_array().context("缺少剪点")? {
                let (a, b) = plan::range(pair, i64::MAX)?;
                let count = domain::frame_count(b - a, rate).context("无效时长或帧率")?;
                elapsed = domain::extend(elapsed, count).context("帧数溢出")?;
                let (last, next) = domain::cut_frames(elapsed, frames).context("剪点超出成片")?;
                for i in [Some(last), next].into_iter().flatten() {
                    times.push(domain::boundary::seek(i, rate).context("取帧时间越界")?);
                }
            }
            ensure!((elapsed as f64 * step - t).abs() < 0.061, "剪点与时长不符");
            ensure!(elapsed == frames, "实际视频帧数与分镜时钟不符");
            let hashes = ledger::hashes(&ledger::files(&folder)?)?;
            let mut packet = creative_packet(rel, row, &hashes, rate, frames, &mut times, &guide)?;
            packet["dir"] = json!(name);
            times.sort_unstable();
            times.dedup();
            packet["detail_seconds"] =
                json!(times.into_iter().map(timestamp_arg).collect::<Vec<_>>());
            let movie = folder.join("视频.mp4");
            native_review(
                root,
                movie.strip_prefix(root)?.to_str().context("视频路径无效")?,
                task,
                false,
                None,
                false,
            )?;
            println!("{}", serde_json::to_string_pretty(&packet)?);
            reply::append("creative_reviews", packet);
        }
        seconds += t;
        bytes += q["bytes"].as_u64().unwrap();
        count += 1;
    }
    ensure!(count > 0, "没有可检查的成片");
    if let Some(rows) = items.as_array() {
        ensure!(
            count
                == rows
                    .iter()
                    .filter(|r| r["status"].is_null() || r["status"] == "done")
                    .count(),
            "成片目录不完整"
        );
    }
    reply::put(json!({"count":count,"seconds":seconds,"bytes":bytes}));
    println!(
        "共 {count} 条，{seconds:.2} 秒，视频 {:.2} MB",
        bytes as f64 / 1e6
    );
    Ok(())
}
pub fn quality(folder: &Path) -> Result<Value> {
    let video = ledger::safe(folder, "视频.mp4")?;
    let cover = ledger::safe(folder, "封面.jpg")?;
    ensure!(video.is_file() && cover.is_file(), "缺少视频或封面");
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "stream=codec_name,width,height,duration,avg_frame_rate,nb_frames",
            "-of",
            "json",
        ])
        .arg(&video)
        .output()?;
    ensure!(probe.status.success(), "无法读取视频");
    let data: Value = serde_json::from_slice(&probe.stdout)?;
    let (v, a) = (&data["streams"][0], &data["streams"][1]);
    let frames = v["nb_frames"]
        .as_str()
        .context("无法核实成片帧数")?
        .parse::<usize>()?;
    let t = v["duration"].as_str().context("缺少时长")?.parse::<f64>()?;
    let delta = (a["duration"]
        .as_str()
        .context("缺少音频时长")?
        .parse::<f64>()?
        - t)
        .abs();
    ensure!(
        t > 0.
            && t.is_finite()
            && v["codec_name"] == "h264"
            && a["codec_name"] == "aac"
            && v["width"] == 1920
            && v["height"] == 1080
            && delta <= 0.06,
        "成片规格异常"
    );
    let size = video.metadata()?.len();
    println!(
        "{}  {t:.2}s  {:.2}MB  Δ{:.1}ms  {}",
        folder.file_name().unwrap().to_string_lossy(),
        size as f64 / 1e6,
        delta * 1000.,
        v["avg_frame_rate"]
    );
    let check = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "stream=width,height",
            "-of",
            "json",
        ])
        .arg(&cover)
        .output()?;
    let stream = &serde_json::from_slice::<Value>(&check.stdout)?["streams"][0];
    ensure!(
        check.status.success() && stream["width"] == 1920 && stream["height"] == 1080,
        "封面尺寸异常"
    );
    let luma = decoder(&cover, 0)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "crop=960:540,format=gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()?;
    ensure!(
        luma.status.success() && luma.stdout.len() == 960 * 540,
        "封面解码失败"
    );
    let px = &luma.stdout;
    let mut sum = 0.;
    let mut square = 0.;
    for y in 1..539 {
        for x in 1..959 {
            let i = y * 960 + x;
            let v = 4. * px[i] as f64
                - [i - 1, i + 1, i - 960, i + 960]
                    .iter()
                    .map(|&j| px[j] as f64)
                    .sum::<f64>();
            sum += v;
            square += v * v;
        }
    }
    let n = 538. * 958.;
    let sharp = square / n - (sum / n).powi(2);
    println!(
        "H.264 / AAC · 封面 1920×1080 · 中央清晰度 {sharp:.1} {}",
        if sharp < 30. {
            "偏低，请目视检查"
        } else {
            ""
        }
    );
    Ok(
        json!({"duration":t,"bytes":size,"frames":frames,"rate":v["avg_frame_rate"],"delta":delta,"sharpness":sharp,"cover":[1920,1080],"video":"h264","audio":"aac"}),
    )
}
