use super::*;
use ledger::{Job, rows, safe};
use rusqlite::{Connection, OptionalExtension, params};
use std::{fs::File, sync::OnceLock};

static INSTALL: OnceLock<File> = OnceLock::new();
static LOCK: OnceLock<File> = OnceLock::new();
// The CLI processes one command. A retry inspection may neither initialise
// empty databases nor migrate auxiliary stores while reconstructing a seal.
static INSPECT: OnceLock<()> = OnceLock::new();
pub(super) fn inspection(root: &Path, path: &str) -> Result<Option<Connection>> {
    if INSPECT.get().is_none() {
        return Ok(None);
    }
    Ok(Some(Connection::open_with_flags(
        safe(root, path)?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?))
}
fn inspecting(args: &[String]) -> bool {
    domain::delivery::inspection(&args.iter().map(String::as_str).collect::<Vec<_>>()).is_some()
}
impl domain::Next {
    pub fn key(self) -> &'static str {
        use domain::Next::*;
        match self {
            Reconcile => "reconcile_original_account",
            Audit => "verify_receipt",
            Recover => "recover",
            Revise => "revise_and_review",
            Review => "review_locked_version",
            Seal => "review_creative",
            Cleanup => "preview_cleanup",
            Source => "check_source",
            Render => "render_next",
            Analyze => "analyze",
            Inspect => "inspect_export",
            Resolve => "resolve_pending",
            Closed => "none",
        }
    }
}
pub fn lock(root: &Path, args: &[String]) -> Result<()> {
    let checking = env::var_os("IDOLCUT_INSTALL_CHECK").is_some()
        && (args == ["db", "init"] || args == ["account", "--help"]);
    if !checking {
        fs::create_dir_all(safe(root, ".tmp")?)?;
        let guard = File::options()
            .create(true)
            .append(true)
            .open(safe(root, ".tmp/install.lock")?)?;
        guard.try_lock_shared().context("正在升级，稍后重试")?;
        ensure!(
            !safe(root, ".tmp/rollback")?.try_exists()?,
            "安装中断，请先运行升级恢复"
        );
        INSTALL
            .set(guard)
            .map_err(|_| anyhow::anyhow!("重复安装锁"))?;
    }
    if !inspecting(args) {
        fs::create_dir_all(safe(root, "data")?)?;
    }
    for p in [
        "data/recordings.sqlite3",
        "data/support_colors.sqlite3",
        "data/members.sqlite3",
        "data/designs.sqlite3",
        "data/current.js",
        "Source",
        "Export",
        ".tmp",
        "Config",
        ".tools/bin",
        ".tools/speech",
        ".tools/models",
    ] {
        let path = safe(root, p)?;
        if path.is_file() {
            ledger::identity(&path)?;
        }
    }
    if args == ["queue", "--json"] && read_queue_db(root)?.is_some() {
        return Ok(());
    }
    let path = safe(root, "data/workflow.lock")?;
    let file = if inspecting(args) {
        INSPECT.set(()).map_err(|_| anyhow::anyhow!("重复检查"))?;
        File::open(&path)?
    } else {
        File::options().append(true).create(true).open(&path)?
    };
    ledger::identity(&path)?;
    if args.get(2).is_some_and(|s| {
        matches!(
            s.as_str(),
            "unsubmitted" | "restore" | "retry" | "recover-receipt"
        )
    }) || args.iter().any(|s| s == "--resume-version")
    {
        file.try_lock()
            .context("投稿或其他操作仍在进行，禁止恢复或重试")?;
    } else {
        file.lock()?;
    }
    LOCK.set(file)
        .map_err(|_| anyhow::anyhow!("重复的工作流锁"))?;
    Ok(())
}
// Pass the same open file description on stdin so a surviving uploader keeps the lock.
pub fn submission_lock() -> Result<Stdio> {
    Ok(LOCK.get().context("缺少投稿锁")?.try_clone()?.into())
}
pub fn route(root: &Path, args: &[String]) -> Result<bool> {
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    if let Some((live, version)) = domain::delivery::inspection(&words) {
        let db = read_queue_db(root)?.context("缺少已初始化的投稿库")?;
        let tx = db.unchecked_transaction()?;
        let current = members::readonly(root, &profile::current_id(root)?)?;
        posting::check_retry(&tx, root, current.id, live, version)?;
        return Ok(true);
    }
    let args = words.as_slice();
    match args {
        ["audit", id, "--replacement"] => {
            let db = read_queue_db(root)?.context("须先完成本地项目初始化")?;
            audit::replacement_status(&db, root, id)?;
            return Ok(true);
        }
        ["settings", key, rest @ ..] => {
            let db = recordings::open(root)?;
            profile::settings(root, &db, key, rest)?;
            return Ok(true);
        }
        ["submit", rest @ ..] => {
            posting::preview(root, rest)?;
            return Ok(true);
        }
        ["configure", rest @ ..] => {
            configure::run(root, rest)?;
            return Ok(true);
        }
        ["queue", "--json"]
        | [
            "account" | "plan" | "batch" | "cleanup" | "posts" | "audit" | "season" | "rejected"
            | "zone",
            ..,
        ]
        | ["cut", _, "seal", ..] => (),
        _ => return Ok(false),
    }
    let snapshot = if args == ["queue", "--json"] {
        read_queue_db(root)?
    } else {
        None
    };
    let db = match snapshot {
        Some(db) => db,
        None => recordings::open(root)?,
    };
    let member = || profile::current(root).map(|m| m.id);
    match args {
        ["queue", "--json"] => {
            let current = members::readonly(root, &profile::current_id(root)?)?;
            db.execute_batch("BEGIN DEFERRED")?;
            let mut jobs=rows(&db,"SELECT b.batch,b.live_id,b.plan,b.revision,b.keep,r.status,r.edit_status,
                p.phase,p.ordinal,p.total,c.clip_id,CASE WHEN p.phase!='ready' THEN p.version END AS version,
                p.bvid,v.folder,s.uid AS sealed_uid,s.sealed,a.attempt,a.result AS attempt_result,
                a.uid AS original_uid,m.uid AS bound_uid,coalesce(e.epoch,0) AS binding_epoch,
                json_extract(s.snapshot,'$.binding_epoch') AS sealed_epoch,json_extract(s.snapshot,'$.workflow') AS workflow,
                CASE WHEN s.version IS NULL AND p.phase='review' AND json_extract(d.scope,'$.awaiting_review')=p.version
                    THEN json_extract(d.scope,'$.target') END AS direct_review_target
                FROM batch_jobs b JOIN recordings r USING(member_id,live_id)
                LEFT JOIN cut_progress p USING(member_id,live_id)
                LEFT JOIN candidates c ON c.batch=b.batch AND c.member_id=b.member_id AND c.live_id=b.live_id
                    AND c.position=coalesce(p.ordinal,1)
                LEFT JOIN render_versions v ON v.version=p.version AND v.clip_id=c.clip_id AND p.phase!='ready'
                LEFT JOIN review_seals s ON s.version=v.version
                LEFT JOIN direct_scopes d ON d.batch=b.batch AND d.member_id=b.member_id AND d.live_id=b.live_id
                LEFT JOIN submission_attempts a ON a.version=v.version AND a.result!='no_post'
                LEFT JOIN member_accounts m ON m.member_id=b.member_id
                LEFT JOIN binding_epochs e ON e.member_id=b.member_id
                WHERE b.member_id=? AND b.closed=0 ORDER BY b.created,b.live_id",[current.id])?;
            for job in &mut jobs {
                let phase = domain::Phase::parse(job["phase"].as_str().unwrap_or("ready"))?;
                let auto = job["workflow"] == "direct";
                let next = domain::queue_next(
                    phase,
                    !job["sealed"].is_null(),
                    !auto
                        && job["sealed_uid"] == job["bound_uid"]
                        && job["sealed_epoch"] == job["binding_epoch"],
                    matches!(job["edit_status"].as_str(), Some("done" | "skipped")),
                    job["status"] == "downloaded",
                    job["plan"].is_string(),
                );
                job["next"] = json!(next.key());
                if phase == domain::Phase::Review
                    && auto
                    && job["sealed_uid"] == job["bound_uid"]
                    && job["sealed_epoch"] == job["binding_epoch"]
                {
                    job["next"] = json!("resume_direct_version");
                }
                if phase == domain::Phase::Submitting {
                    let evidence =
                        posting::evidence(&db, job["version"].as_str().context("缺少提交版本")?)?;
                    let (stage, _) = domain::delivery::advice(evidence.state());
                    job["delivery"] = json!(stage);
                    job["next"] = json!(domain::delivery::next(evidence.state(), auto));
                    job["failure"] = json!(evidence.reason);
                    job["saved_bvid"] = json!(evidence.bvid);
                }
            }
            let pending = pending_posts(&db, root, current.id)?;
            let standalone = rows(
                &db,
                "SELECT r.live_id,r.started_at,r.kind,r.status,r.edit_status FROM recordings r WHERE member_id=? AND edit_status NOT IN ('done','skipped') AND NOT EXISTS(SELECT 1 FROM batch_jobs b WHERE r.member_id=b.member_id AND r.live_id=b.live_id AND b.closed=0) ORDER BY r.started_at DESC",
                [current.id],
            )?;
            let keywords = keywords::list(&db, current.id)?;
            let awaiting = rows(
                &db,
                "SELECT DISTINCT p.uid,c.batch FROM posts p JOIN candidates c USING(clip_id)
                 JOIN review_seals s USING(version) WHERE p.member_id=? AND p.target IS NULL
                 AND json_extract(s.snapshot,'$.target')='awaiting-season'
                 AND p.state IN ('pending','public') AND p.error IS NULL
                 AND p.zone_ok=1 AND p.statement_ok=1 ORDER BY p.uid,c.batch",
                [current.id],
            )?;
            let mode = profile::mode(&db, current.id)?;
            db.execute_batch("COMMIT")?;
            reply::put(
                json!({"member_id":current.id.to_string(),"name":current.name,"mode":mode,"keywords":keywords,
                    "jobs":jobs,"pending":pending,"unbatched":standalone,"awaiting_seasons":awaiting,
                    "next":if !jobs.is_empty()||!pending.is_empty()||!awaiting.is_empty(){"inspect_queue"}else if !standalone.is_empty(){"select_recording"}else{"none"}}),
            );
        }
        ["account", rest @ ..] => account::run(&db, root, rest)?,
        ["posts"] => {
            for p in rows(
                &db,
                "SELECT p.uid,p.member_id,p.live_id,p.title,p.bvid,p.aid,p.submitted,p.zone_ok,p.statement_ok,p.season_ok,p.state,p.description,p.reason,p.last_check,p.error,p.target,d.action AS rejection_action,d.replacement AS replacement_clip_id,
                 CASE WHEN w.version IS NOT NULL THEN 'waived' WHEN p.target IS NULL THEN 'standalone' WHEN p.season_ok=1 THEN 'verified' ELSE 'pending' END AS season_outcome,
                 w.target AS waived_target,w.prior_status,w.prior_reason,w.decided AS waived_at,k.checked AS absence_checked,k.epoch AS checked_epoch
                 FROM posts p LEFT JOIN rejection_decisions d USING(version) LEFT JOIN season_waivers w USING(version,bvid)
                 LEFT JOIN season_waiver_checks k ON k.version=w.version AND k.bvid=w.bvid AND k.target=w.target ORDER BY p.submitted DESC",
                [],
            )? {
                reply::append("posts", p.clone());
                println!("{p}")
            }
        }
        ["batch", "begin", lives @ ..] => {
            let tx = db.unchecked_transaction()?;
            let b = ledger::begin(&tx, root, member()?, lives)?;
            tx.commit()?;
            reply::put(json!({"batch":b,"next":"register_or_download"}));
            println!("{b}");
        }
        ["batch", "list"] => {
            for b in rows(
                &db,
                "SELECT * FROM batch_jobs WHERE member_id=? AND closed=0 ORDER BY created,live_id",
                [member()?],
            )? {
                reply::append("jobs", b.clone());
                println!("{b}")
            }
        }
        ["batch", mode @ ("keep" | "release"), batch] => {
            ensure!(
                db.execute(
                    "UPDATE batch_jobs SET keep=? WHERE batch=? AND member_id=? AND closed=0",
                    params![*mode == "keep", batch, member()?]
                )? > 0,
                "没有该批次"
            )
        }
        ["plan", "keywords", input] | ["plan", "keywords", input, "--review"] => {
            keywords::plan_review(root, &db, member()?, input, args.len() == 4)?;
        }
        ["plan", "show", live, "--json"] => {
            let job = Job {
                db: &db,
                root,
                member: member()?,
                live,
            };
            let (b, data) = plan::saved(job)?;
            let path = b.plan.context("尚无待恢复方案")?;
            let mut lines = vec![];
            for c in data["clips"].as_array().context("方案异常")? {
                let id = c["clip_id"].as_str().context("缺少候选身份")?;
                for (i, line) in c["lines"].as_array().into_iter().flatten().enumerate() {
                    lines.push(json!({"clip_id":id,"line":i+1,"line_id":plan::line_id(id,line)?,"text":line[2]}));
                }
            }
            reply::put(json!({"path":path,"batch":b.id,"revision":b.revision,"lines":lines,
                "authoring":plan::authoring(job,data["clips"].as_array().context("方案异常")?)}));
        }
        ["plan", "show", live] => {
            let member = member()?;
            let (b, _) = plan::saved(Job {
                db: &db,
                root,
                member,
                live,
            })?;
            println!("{}", b.plan.context("尚无待恢复方案")?);
            for c in rows(
                &db,
                "SELECT position,clip_id,state FROM candidates WHERE batch=? AND member_id=? AND live_id=? AND position IS NOT NULL ORDER BY position",
                params![b.id, member, live],
            )? {
                println!(
                    "{} {} {}",
                    c["position"],
                    c["clip_id"].as_str().unwrap_or_default(),
                    c["state"].as_str().unwrap_or_default()
                );
            }
        }
        ["plan", "supplement", file, "--confirmed"] => {
            let data: Value = serde_json::from_slice(&fs::read(file)?)?;
            let live = data["live_id"].as_str().context("缺少直播 ID")?;
            let current = member()?;
            ensure!(profile::mode(&db, current)? == "serial", "仅支持串行补剪");
            let tx = db.unchecked_transaction()?;
            let rev = plan::supplement(
                Job {
                    db: &tx,
                    root,
                    member: current,
                    live,
                },
                &data,
            )?;
            tx.commit()?;
            reply::put(
                json!({"live_id":live,"path":rev.path,"revision":rev.number,"ordinal":rev.ordinal,"next":"render_next"}),
            );
            println!("已追加第 {} 条，未投稿 {}", rev.ordinal, rev.path);
        }
        ["plan", "save"] | ["plan", "amend", _, "--confirmed"] => {
            let member = member()?;
            let amend = args[1] == "amend";
            let mut data: Value = if amend {
                serde_json::from_slice(&fs::read(args[2])?)?
            } else {
                serde_json::from_reader(std::io::stdin().lock())?
            };
            let live = data["live_id"]
                .as_str()
                .context("请用字符串指定直播 ID")?
                .to_owned();
            if !amend {
                ensure!(
                    Job {
                        db: &db,
                        root,
                        member,
                        live: &live
                    }
                    .current()?
                    .is_none_or(|b| b.plan.is_none()),
                    "已有方案，先查 plan show"
                )
            }
            let rev = plan::prepare(&db, root, member, &live, &mut data, amend)?;
            reply::put(
                json!({"live_id":live,"path":rev.path,"revision":rev.number,"ordinal":rev.ordinal,"next":if rev.finished{"preview_cleanup"}else{"render_next"}}),
            );
            if rev.finished {
                print!("已按确认移除剩余候选，本场结束 ")
            } else if amend {
                print!("已更新，请使用新方案 ")
            }
            println!("{}", rev.path)
        }
        ["cleanup", batch, flags @ ..] => {
            let who = member()?;
            let mut apply = false;
            let mut offline = false;
            let mut supplied = None;
            let mut it = flags.iter().copied();
            while let Some(flag) = it.next() {
                match flag {
                    "--offline" if !offline => offline = true,
                    "--apply" if !apply => apply = true,
                    "--preview-id" if supplied.is_none() => {
                        supplied = Some(it.next().context("缺少预览标识")?)
                    }
                    _ => bail!("清理参数无效"),
                }
            }
            let preview = cleanup::preview_id(&db, root, who, batch)?;
            if apply {
                if !domain::preview_matches(supplied.map(str::as_bytes), preview.as_bytes()) {
                    reply::put(
                        json!({"status":"needs_input","error":"preview_required","next":"preview_cleanup"}),
                    );
                    bail!("先预览当前批次，使用 --apply --preview-id 标识");
                }
                if !offline {
                    audit::pending(&db, root, None, Some(batch), None)?;
                }
                ensure!(
                    domain::preview_matches(
                        Some(preview.as_bytes()),
                        cleanup::preview_id(&db, root, who, batch)?.as_bytes()
                    ),
                    "核验内容已变化，请重新预览"
                );
            } else {
                ensure!(supplied.is_none(), "预览不接受旧标识");
                reply::put(json!({"applied":false}));
            }
            let conflicts = cleanup::run(&db, root, batch, apply)?;
            let remaining: i64 = db.query_row(
                "SELECT count(*) FROM batch_jobs WHERE batch=? AND closed=0",
                [batch],
                |r| r.get(0),
            )?;
            let summary = json!({"schema":1,"batch":batch,"preview_id":preview,"applied":apply,"open_jobs":remaining,"conflicts":conflicts,"next":if conflicts!=0{"inspect_conflicts"}else if !apply{"check_preview"}else if remaining>0{"queue"}else{"none"}});
            println!("{summary}");
            reply::put(summary);
            ensure!(
                !apply || conflicts == 0,
                "清理存在未结错误，请核对文件，保留处理记录"
            );
        }
        ["cut", live, "seal", version, "--review", path] => {
            let owner = member()?;
            let target = audit::default_target(&db, owner)?;
            posting::seal(Job{db:&db,root,member:owner,live},version,&target,None,path)?
        }
        ["cut", live, "seal", version, target,"--review",path] => {
            posting::seal(Job{db:&db,root,member:member()?,live},version,target,None,path)?
        }
        ["cut", _, "seal", ..]=>bail!("请先复审成片，使用 cut 直播ID seal 版本 [去向] --review 复审.json"),
        ["rejected", action @ ("revise" | "abandon"), bv] => {
            let tx = db.unchecked_transaction()?;
            rejection::decide(&tx, root, member()?, bv, action)?;
            tx.commit()?;
        }
        ["audit", "pending"] => audit::pending(&db, root, Some(member()?), None, None)?,
        ["audit", bv, "--aid", aid] => audit::recover(&db, root, bv, aid)?,
        ["audit", bv, "--original-episode", episode] => {
            audit::historical_episode(&db, root, bv, episode.parse()?)?
        }
        ["audit", bv] => audit::pending(&db, root, None, None, Some(bv))?,
        ["zone", bv, rest @ ..] => audit::zone(&db, root, bv, rest)?,
        ["season", "add", bv, target] => audit::add(&db, root, bv, target)?,
        ["season", "resume"] => audit::resume_timers(&db, root, member()?)?,
        ["season", "waive", target, ids @ .., "--confirmed"] => {
            audit::confirm_waiver(&db, root, member()?, target, ids)?;
            reply::put(json!({"standalone":ids,"previous_target":target,"next":"preview_cleanup"}));
            println!("已按单投结束指定稿件的合集待办，未修改线上内容 {ids:?}");
        }
        ["season", "configure", target] => audit::configure(&db, root, member()?, target, None)?,
        ["season", "cached"] => {
            let host = profile::current(root)?;
            audit::cached(&db, host.id)?;
            reply::put(json!({"suggested_title":domain::season::suggested_title(&host.name)}));
        }
        ["season", "fill", batch, target] => audit::fill(&db, root, member()?, batch, target)?,
        ["season", "list"] | ["season", "sections", _] => {
            let owner = account::binding(&db, member()?)?;
            if let Some(id) = args.get(2) {
                account::uid(id)?;
            }
            let items = account::Session::open(&owner)?.season(root, &args[1..])?;
            reply::put(json!({"uid":owner,"items":items}));
            println!("{items}")
        }
        _ => bail!("参数不完整或不支持，见 ./idolcut --help"),
    }
    Ok(true)
}

pub fn can_export(db: &Connection, uid: i64, id: i64) -> Result<()> {
    ensure!(!db.query_row("SELECT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?) OR EXISTS(SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0)",rusqlite::params![uid,uid,id.to_string()],|r|r.get::<_,bool>(0))?,"存在逐条任务，不能切换到本地整批导出");
    Ok(())
}

pub fn exported(db: &Connection, uid: i64, id: i64, dir: &str) -> Result<()> {
    db.execute(
        "INSERT INTO local_exports(member_id,live_id,folder) VALUES(?,?,?)",
        rusqlite::params![uid, id.to_string(), dir],
    )?;
    println!("已本地导出，未投稿 {dir}");
    Ok(())
}

// An older uploader can leave a sidecar without revoking the initial flags.
// Report that discrepancy without changing the read-only queue snapshot.
fn pending_posts(db: &Connection, root: &Path, member: i64) -> Result<Vec<Value>> {
    let mut posts=rows(db,"SELECT p.live_id,p.clip_id,p.version,p.uid,p.bvid,p.aid,p.state,p.reason,p.error,p.target,
        p.zone_ok,p.statement_ok,p.season_ok,p.public_ok,d.action,d.replacement
        FROM posts p LEFT JOIN rejection_decisions d USING(version)
        LEFT JOIN candidates c ON c.clip_id=d.replacement
        WHERE p.member_id=? AND (d.action IS NULL OR (d.action='revise' AND (d.replacement IS NULL OR c.state='waiting')))
        ORDER BY p.submitted,p.bvid",[member])?;
    if ledger::exists(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='season_tasks'",
        [],
    )? {
        for p in &mut posts {
            let task = rows(
                db,
                "SELECT status,reason,target FROM season_tasks WHERE bvid=? AND status!='verified'",
                [p["bvid"].as_str()],
            )?
            .pop();
            if let Some(mut t) = task {
                if db.table_exists(None, "season_wakes")? {
                    t["next_at"] = json!(
                        db.query_row(
                            "SELECT next_at FROM season_wakes WHERE bvid=?",
                            [p["bvid"].as_str()],
                            |r| r.get::<_, i64>(0)
                        )
                        .optional()?
                    );
                }
                p["season_task"] = t;
            }
        }
    }
    posts.retain_mut(|p| {
        if p["state"] == "public" && !audit::edit_state(db, root, p).1 {
            p["public_ok"] = json!(0);
            p["edit_pending"] = json!(true);
        }
        p.as_object_mut().unwrap().remove("aid");
        let public = p["state"] == "public" && p["public_ok"] == 1;
        let valid = p["error"].is_null()
            && p["zone_ok"] == 1
            && p["statement_ok"] == 1
            && (public || p["state"] == "pending");
        p["delivery"] = json!(domain::delivery::outcome(
            valid,
            public,
            p["state"] == "rejected",
            p["season_ok"] == 1
        ));
        p["public_ok"] != 1 || p["season_ok"] != 1 || !p["error"].is_null()
    });
    Ok(posts)
}

#[test]
fn queue_reports_legacy_edits_without_changing_the_initial_post() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let (db, _) = ledger::sample_post(root)?;
    let read = read_queue_db(root)?.unwrap();
    assert!(pending_posts(&read, root, 7)?.is_empty());
    let bv: String = db.query_row("SELECT bvid FROM posts", [], |r| r.get(0))?;
    fs::write(
        root.join(format!("data/replace-{bv}-1-unpaired.status")),
        b"0",
    )?;
    assert!(pending_posts(&read, root, 8)?.is_empty());
    let pending = pending_posts(&read, root, 7)?;
    assert_eq!(pending[0]["edit_pending"], true);
    assert_eq!(pending[0]["public_ok"], 0);
    assert!(ledger::exists(
        &db,
        "SELECT 1 FROM posts WHERE public_ok=1",
        []
    )?);
    Ok(())
}
fn read_queue_db(root: &Path) -> Result<Option<Connection>> {
    let path = safe(root, "data/recordings.sqlite3")?;
    if !path.try_exists()? {
        return Ok(None);
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let v: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok((v == 2
        && ledger::exists(
            &db,
            "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='keyword_rules'",
            [],
        )?)
    .then_some(db))
}
