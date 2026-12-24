//! Local exports never reserve a posting slot or change recording status.
use super::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeSet;
use std::io::Write;

pub fn verify(root: &Path, folder: &str, row: &Value) -> Result<()> {
    let path = ledger::safe(
        root,
        format!("{folder}/{}", row["dir"].as_str().context("缺少目录")?),
    )?;
    ensure!(
        row["files"] == ledger::files(&path)?,
        "第 {} 条文件有变动，请保留现场核查",
        row["ordinal"]
    );
    Ok(())
}
fn save(db: &Connection, state: &Value) -> Result<()> {
    ensure!(
        db.execute(
            "UPDATE local_tasks SET state=? WHERE folder=?",
            params![state.to_string(), state["folder"].as_str()]
        )? == 1,
        "导出记录异常"
    );
    Ok(())
}
fn summary(state: &mut Value) -> Result<()> {
    let mut done = vec![];
    let mut pending = vec![];
    for row in state["items"].as_array().context("缺少条目")? {
        let group = if row["status"] == "done" {
            &mut done
        } else {
            &mut pending
        };
        group.push(row["ordinal"].clone());
    }
    state["completed"] = json!(done);
    state["next"] = json!(domain::local_next(state["closed"] == true, pending.len()).key());
    state["pending"] = json!(pending);
    Ok(())
}

fn report(root: &Path, db: &Connection, state: &mut Value) -> Result<()> {
    let folder = state["folder"].as_str().context("缺少目录")?.to_owned();
    let mut md = format!(
        "# 本地剪辑 · {}\n\n方案版本 `{}`\n\n",
        state["live_id"],
        state["revision"].as_str().unwrap()
    );
    summary(state)?;
    let done = &state["completed"];
    let pending = &state["pending"];
    let complete = pending == &json!([]);
    for row in state["items"].as_array().context("缺少条目")? {
        let dir = row["dir"].as_str().context("缺少目录")?;
        md.push_str(&format!("## {}\n\n", dir.replace('<', "&lt;")));
        if row["status"] == "done" {
            let url = dir
                .replace('%', "%25")
                .replace('#', "%23")
                .replace('?', "%3F")
                .replace(' ', "%20")
                .replace('<', "%3C")
                .replace('>', "%3E");
            md.push_str(&format!("{:.2} 秒 · {:.2} MB · [视频](<{url}/视频.mp4>) · [封面](<{url}/封面.jpg>) · {}\n\n",row["quality"]["duration"].as_f64().unwrap(),row["quality"]["bytes"].as_u64().unwrap() as f64/1e6,if row["reviewed"]==true{"已复核"}else{"待复核"}));
        } else {
            let missing = row["issue"]["missing_colors"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|person| person["name"].as_str())
                .collect::<Vec<_>>()
                .join("、");
            let reason = if !row["issue"]["guest_issues"]
                .as_array()
                .is_none_or(Vec::is_empty)
            {
                "连麦身份待核实"
            } else {
                "尚未完成"
            };
            md.push_str(&format!("待处理 · {reason}"));
            if !missing.is_empty() {
                md.push_str(&format!(" · 待补配色 {missing}"));
            }
            md.push_str("\n\n");
        }
        let k = &row["keywords"];
        if !k.is_null() && k["verdict"] != "unrelated" {
            let terms = k["topics"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .chain(
                    k["signals"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|s| s["term"].as_str()),
                )
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join("、");
            let verdict = match k["verdict"].as_str() {
                Some("related") => "相关",
                Some("uncertain") => "存疑",
                _ => "语境待核实",
            };
            md.push_str(&format!(
                "**关键词提醒** · {verdict} {}\n\n",
                terms.replace('<', "&lt;")
            ));
        }
    }
    let path = ledger::safe(root, format!("{folder}/清单.md"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(ledger::safe(root, ".tmp")?)?;
    tmp.write_all(md.as_bytes())?;
    if path.try_exists()? {
        ensure!(
            state["index_hash"] == integrity::digest(&path)? || fs::read(&path)? == md.as_bytes(),
            "清单已被修改，保留用户文件"
        );
    }
    tmp.persist(path)?;
    println!("{folder}/清单.md 已完成 {done}，待处理 {pending}");
    state["index_hash"] = json!(integrity::hash(md.as_bytes()));
    save(db, state)?;
    reply::put(state.clone());
    reply::put(json!({"status":if complete{"ok"}else{"needs_input"},"decoded":complete}));
    Ok(())
}
fn current(root: &Path, db: &Connection, m: &profile::Member, state: &Value) -> Result<()> {
    let live = state["live_id"].as_str().context("缺少场次")?;
    let plan: Value =
        serde_json::from_slice(&fs::read(state["plan"].as_str().context("缺少方案路径")?)?)?;
    let mut visual = pipeline::visual(root, db, m, live)?;
    visual["renderer"] = json!(domain::delivery::renderer(
        true,
        option_env!("IDOLCUT_SOURCES"),
        None
    ));
    let path: String = db.query_row(
        "SELECT source_path FROM recordings WHERE member_id=? AND live_id=?",
        params![m.id, live],
        |r| r.get(0),
    )?;
    let source = ledger::digest(&ledger::safe(root, path)?)?;
    let scan = keywords::Scan::load(db, root, m.id, live)?;
    for row in state["items"].as_array().context("缺少条目")? {
        if row["status"] != "done" {
            continue;
        }
        let n = usize::try_from(
            row["ordinal"]
                .as_u64()
                .filter(|n| *n > 0)
                .context("序号错误")?,
        )?;
        let clip = &plan["clips"][n - 1];
        watch::eligible(
            ledger::Job {
                db,
                root,
                member: m.id,
                live,
            },
            std::slice::from_ref(clip),
            false,
        )?;
        let cast = guests::load(root, m, std::slice::from_ref(clip), n)?;
        let topics = if scan.enabled() {
            scan.check(clip, false)?.result
        } else {
            Value::Null
        };
        ensure!(
            domain::local_review(
                state["closed"] == true,
                verify(root, state["folder"].as_str().unwrap(), row).is_ok(),
                source == visual["digest"],
                state["plan_hash"] == integrity::hash(&serde_json::to_vec(&plan)?),
                row["stamp"] == pipeline::stamp(&visual, &cast, clip)?
                    && row["storyboard"] == clip["storyboard"]
                    && row["parts"] == clip["parts"],
                row["keywords"] == topics
            ),
            "第 {n} 条成片、方案或制作依据已变化，请重新导出"
        );
        if row["reviewed"] == true {
            preview::accept_review(
                state["folder"].as_str().context("缺少目录")?,
                clip,
                &ledger::hashes(&row["files"])?,
                &row["creative_review"],
            )?;
        }
    }
    Ok(())
}
pub fn status(
    root: &Path,
    db: &Connection,
    m: &profile::Member,
    action: &str,
    folder: &str,
    args: &[String],
) -> Result<()> {
    let raw: String = db.query_row(
        "SELECT state FROM local_tasks WHERE member_id=? AND folder=?",
        params![m.id, folder],
        |r| r.get(0),
    )?;
    let mut state: Value = serde_json::from_str(&raw)?;
    ensure!(state["folder"] == folder, "任务目录不符");
    if action == "close" && args == ["--confirmed"] {
        state["closed"] = json!(true);
        save(db, &state)?;
        reply::put(json!({"closed":true,"folder":folder,"next":"none"}));
        println!("已关闭本地任务，保留所有文件 {folder}");
        return Ok(());
    }
    let closed = state["closed"] == true;
    ensure!(!closed || action == "status", "任务已关闭");
    let validation = if closed {
        Ok(())
    } else {
        current(root, db, m, &state)
    };
    summary(&mut state)?;
    match (action, args) {
        ("status", []) => {
            for row in state["items"].as_array_mut().context("缺少条目")? {
                let (reviewed, reusable) = domain::viewing::export_review(
                    row["reviewed"] == true,
                    closed,
                    validation.is_ok() && row["status"] == "done",
                );
                row["historically_reviewed"] = json!(reviewed);
                row["review_reusable"] = json!(reusable);
            }
            if validation.is_err() {
                state["status"] = json!("needs_input");
                state["error"] = json!("stale_export");
                state["next"] = json!("inspect_export");
            }
            println!("{}", serde_json::to_string_pretty(&state)?);
            reply::put(state);
            Ok(())
        }
        ("review", [n, path]) => {
            validation?;
            let no = n.parse::<usize>()?;
            let row = state["items"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|r| r["ordinal"] == no && r["status"] == "done")
                .context("没有对应成片")?;
            verify(root, folder, row)?;
            let review = preview::read_review(root, path)?;
            preview::accept_review(folder, row, &ledger::hashes(&row["files"])?, &review)?;
            row["creative_review"] = review;
            row["reviewed"] = json!(true);
            report(root, db, &mut state)
        }
        _ => bail!("export status 目录 或 export review 目录 序号 复审.json"),
    }
}
pub(super) fn check_supplement(
    db: &Connection,
    member: i64,
    live: &str,
    clips: &[Value],
) -> Result<()> {
    use domain::signature::{self, Supplement};
    let result = signature::supplement(
        db,
        member,
        live,
        clips,
        |db, p, col| Ok(db.query_row(p.sql, ticket::params(p.args), |row| row.get(col))?),
        plan::signature,
    )?;
    match result {
        Supplement::Unavailable => bail!("仅限已完成且无待剪进度的场次补剪"),
        Supplement::Duplicate => bail!("补剪方案重复已投稿候选"),
        Supplement::Allowed => Ok(()),
    }
}

pub fn run(
    root: &Path,
    db: &Connection,
    m: &profile::Member,
    file: &str,
    args: &[String],
) -> Result<()> {
    let plan: Value = serde_json::from_slice(&fs::read(file)?)?;
    let live = plan["live_id"].as_str().context("缺少直播 ID")?;
    let id = live.parse::<i64>()?;
    ensure!(
        live == id.to_string() && plan::belongs_to(&plan, m.id),
        "成员或直播 ID 不匹配"
    );
    let supplement = args.first().is_some_and(|s| s == "--supplement");
    if supplement {
        check_supplement(
            db,
            m.id,
            live,
            plan["clips"].as_array().context("缺少切片")?,
        )?;
    } else {
        control::can_export(db, m.id, id)?;
    }
    let args = &args[usize::from(supplement)..];
    let all = plan["clips"]
        .as_array()
        .filter(|a| !a.is_empty())
        .context("缺少切片")?;
    let task = domain::task(true, !args.is_empty(), false, false, false);
    let (first, clips) = match (task, args) {
        (Some(domain::Task::Local), []) => (1, all.as_slice()),
        (Some(domain::Task::Single), [flag, n]) if flag == "--clip" => {
            let no = n.parse::<usize>()?;
            ensure!((1..=all.len()).contains(&no), "序号超出范围");
            (no, &all[no - 1..no])
        }
        _ => bail!("可选 --clip 序号"),
    };
    plan::validate(clips)?;
    let job = ledger::Job {
        db,
        root,
        member: m.id,
        live,
    };
    if supplement {
        watch::supplement(job, clips)?
    } else {
        watch::require(job, clips)?
    }
    let mut src = pipeline::checked_source(root, db, m, id, false, supplement)?;
    keywords::activate(db, m.id, live)?;
    let radio = src["radio"] == true;
    profile::import_legacy(root, &members::local(root)?, db)?;
    let mut visual = pipeline::visual(root, db, m, live)?;
    visual["renderer"] = json!(domain::delivery::renderer(
        true,
        option_env!("IDOLCUT_SOURCES"),
        None
    ));
    src.as_object_mut()
        .unwrap()
        .extend(visual.as_object().unwrap().clone());
    for clip in clips {
        pipeline::title(&visual, clip)?;
    }
    let data = render::preflight(
        &ledger::safe(root, src["path"].as_str().unwrap())?,
        radio,
        clips,
    )?;
    plan::check_art(&data, &visual, clips, first)?;
    let base = integrity::hash(&serde_json::to_vec(&json!([visual, plan, args]))?);
    let existing:Option<String>=db.query_row(
        "SELECT state FROM local_tasks WHERE member_id=? AND live_id=? AND json_extract(state,'$.base')=?
         AND json_extract(state,'$.closed') IS NOT 1 ORDER BY rowid DESC LIMIT 1",
         params![m.id,live,base],|r|r.get(0)).optional()?;
    let mut prior: Option<Value> = existing.as_deref().map(serde_json::from_str).transpose()?;
    let mut prepared = vec![];
    for (i, c) in clips.iter().enumerate() {
        let mut issue = Value::Null;
        let resolved =
            match guests::inspect(root, m, std::slice::from_ref(c), first + i, &mut issue) {
                Ok(cast) => Some((pipeline::stamp(&visual, &cast, c)?, cast)),
                Err(_) if !issue.is_null() => None,
                Err(e) => return Err(e),
            };
        if let Some(old) = &prior {
            let row = &old["items"][i];
            if !domain::resume_item(
                row["status"] == "done" || row["status"] == "staged",
                resolved.as_ref().is_some_and(|(s, _)| row["stamp"] == *s),
            ) {
                prior = None;
            }
        }
        prepared.push((resolved, issue));
    }
    let mut state: Value = if let Some(mut old) = prior {
        old["plan"] = json!(file);
        old
    } else {
        let revision = integrity::hash(&serde_json::to_vec(&json!([
            base,
            prepared
                .iter()
                .map(|(v, _)| v.as_ref().map(|(s, _)| s))
                .collect::<Vec<_>>(),
            Uuid::new_v4().to_string()
        ]))?);
        let folder = format!("Export/{}/{id}-{}", m.id, Uuid::new_v4());
        let items=clips.iter().enumerate().map(|(i,c)|{
            let n=first+i;
            json!({"ordinal":n,"dir":format!("{n:02}-{}",c["title"].as_str().unwrap()),"watch":c["watch"],"headline":c["art"]["headline"],"cover_at":c["cover_at"],"parts":c["parts"],"storyboard":c["storyboard"],"status":"waiting","reviewed":false})
        }).collect::<Vec<_>>();
        // One original determines orientation. Per-clip artwork can differ.
        let guide = render::features(&data, &visual, clips.first().context("缺少选段")?)?
            .0
            .guide();
        let state = json!({"folder":folder,"base":base,"plan_hash":integrity::hash(&serde_json::to_vec(&plan)?),"revision":revision,"live_id":live,"items":items,"plan":file,"scope":args,
            "guide":{"format":guide["format"],"focus":guide["focus"]}});
        db.execute(
            "INSERT INTO local_tasks VALUES(?,?,?,?,?)",
            params![folder, m.id, live, revision, state.to_string()],
        )?;
        state
    };
    let folder = state["folder"].as_str().unwrap().to_owned();
    fs::create_dir_all(ledger::safe(root, &folder)?)?;
    println!("本地任务 {folder}");
    reply::put(json!({"folder":folder}));
    let scan = keywords::Scan::load(db, root, m.id, live)?;
    for (i, (clip, (resolved, issue))) in clips.iter().zip(prepared).enumerate() {
        let n = first + i;
        let row = &mut state["items"][i];
        let old = row["keywords"].clone();
        row["keywords"] = if scan.enabled() {
            let k = scan.check(clip, false)?;
            k.print();
            reply::append("keyword_checks", json!({"ordinal":n,"check":k.result}));
            k.result
        } else {
            Value::Null
        };
        if old != row["keywords"] {
            row["reviewed"] = json!(false);
            row["creative_review"] = Value::Null;
        }
        let Some((stamp, cast)) = resolved else {
            row["status"] = json!("pending");
            row["issue"] = issue;
            row["reviewed"] = json!(false);
            row["creative_review"] = Value::Null;
            save(db, &state)?;
            continue;
        };
        src["color"] = cast.host;
        src["speakers"] = cast.speakers;
        let target = format!("{folder}/{}", row["dir"].as_str().unwrap());
        row["issue"] = Value::Null;
        if ledger::safe(root, &target)?.try_exists()? {
            verify(root, &folder, row)?;
            ensure!(row["stamp"] == stamp, "第 {n} 条配色已变，请另存新版方案");
        } else {
            let task = json!({"target":target,"ordinal":n,"source":src,"clips":[clip]});
            render::local_clip(root, &task, |staging| {
                let r = &mut state["items"][i];
                r["files"] = ledger::files(staging)?;
                r["quality"] = preview::quality(staging)?;
                r["creative_review"] = Value::Null;
                r["stamp"] = json!(stamp);
                r["reviewed"] = json!(false);
                r["status"] = json!("staged");
                save(db, &state)
            })?;
        }
        state["items"][i]["status"] = json!("done");
        save(db, &state)?;
    }
    if state["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["status"] == "done")
        && !ledger::exists(db, "SELECT 1 FROM local_exports WHERE folder=?", [&folder])?
    {
        control::exported(db, m.id, id, &folder)?;
    }
    report(root, db, &mut state)
}
