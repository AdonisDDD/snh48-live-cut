use super::*;
use account::{Session, number};
use domain::delivery;
use ledger::{digest, exists, identity, now, safe};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;

pub(super) fn uploader(root: &Path) -> Result<PathBuf> {
    let program = ledger::tool(root, ".tools/upload")?;
    let probe = Command::new(&program)
        .arg("--permit-version")
        .stdin(std::process::Stdio::null())
        .output()?;
    ensure!(
        probe.status.success() && probe.stdout == b"upload-v3+nav+stages\n",
        "投稿工具与当前授权协议不兼容，请运行 sh uploader/build.sh 重建"
    );
    Ok(program)
}

pub fn statement(text: &str) -> Option<i32> {
    match text {
        "含AI生成内容" => Some(1),
        "无需标注" => Some(-1),
        _ => None,
    }
}
pub(crate) fn config(root: &Path) -> Result<Value> {
    let mut cfg: Value = serde_json::from_slice(
        &fs::read(safe(root, "biliup.json")?).context("请核对 biliup.json")?,
    )?;
    public(&cfg)?;
    ensure!(
        cfg.as_object().is_some_and(|m| m.keys().all(|k| matches!(
            k.as_str(),
            "tid"
                | "human_type2"
                | "copyright"
                | "statement"
                | "source"
                | "dynamic"
                | "no_reprint"
                | "only_self"
                | "close_reply"
                | "close_danmu"
        ))),
        "投稿配置含未支持字段，请核对本机设置"
    );
    // Missing keys are normal for new installations. Null, non-integers and
    // conflicting legacy values must never be silently replaced.
    let legacy = |key: &str| {
        cfg.get(key)
            .map(|v| v.as_i64().context("旧版投稿分区格式异常，保留原设置"))
            .transpose()
    };
    let (zone, human) = domain::submission_zone(legacy("tid")?, legacy("human_type2")?)
        .context("旧版投稿分区与程序不符，保留原设置")?;
    cfg["tid"] = json!(zone);
    cfg["human_type2"] = json!(human);
    if let Some(choice) = cfg["copyright"].as_str() {
        cfg["copyright"] = json!(domain::copyright_choice(choice).context("版权请选择自制或转载")?);
    }
    Ok(cfg)
}
fn visible(cfg: &Value) -> bool {
    cfg.get("only_self").is_none_or(|v| v == false) && cfg.get("is_only_self").is_none()
}
fn public(cfg: &Value) -> Result<()> {
    ensure!(
        visible(cfg),
        "仅支持公开投稿，不支持「仅自己可见」。已保留原设置。"
    );
    Ok(())
}
fn options(cfg: &Value, args: &mut Vec<String>) -> Result<Vec<&'static str>> {
    public(cfg)?;
    let mut issues = vec![];
    let code = statement(cfg["statement"].as_str().unwrap_or_default());
    let (zone, human) = domain::submission_zone(
        Some(cfg["tid"].as_i64().context("缺少投稿分区")?),
        Some(cfg["human_type2"].as_i64().context("缺少投稿类别")?),
    )
    .context("投稿分区与程序不符")?;
    args.push(format!("--tid={zone}"));
    if let Some(code) = code {
        args.push(format!(
            r#"--extra-fields={{"human_type2": {human}, "creation_statement": {{"id": {code}}}}}"#
        ));
    } else {
        issues.push("创作声明待确认或暂不支持")
    }
    let mut source = false;
    for key in ["dynamic", "source"] {
        let v = cfg[key].as_str().context("动态及来源需为字符串")?.trim();
        if !v.is_empty() {
            ensure!(!v.contains('\0'), "投稿参数含空字符");
            args.push(format!("--{key}={v}"));
            source |= key == "source";
        }
    }
    match cfg["copyright"].as_i64() {
        Some(n @ (1 | 2)) => {
            args.push(format!("--copyright={n}"));
            if n == 1 && source {
                issues.push("自制请清空转载来源 source")
            }
            if n == 2 && !source {
                issues.push("转载需要填写 source")
            }
        }
        _ => issues.push("copyright 需要选择自制或转载"),
    }
    let no = cfg["no_reprint"]
        .as_bool()
        .context("no_reprint 必须是布尔值")?;
    args.push(format!("--no-reprint={}", u8::from(no)));
    args.push("--is-only-self=0".into());
    for key in ["close_reply", "close_danmu"] {
        if cfg[key].as_bool().context("互动设置须为布尔值")? {
            args.push(format!("--up-{}", key.replace('_', "-")))
        }
    }
    if issues.is_empty() {
        ensure!(
            domain::settings(visible(cfg), zone, human, code.unwrap_or_default()),
            "投稿设置不符"
        )
    }
    Ok(issues)
}
fn contents(path: &Path) -> Result<Vec<PathBuf>> {
    ensure!(
        path.is_dir() && path.canonicalize()? == path,
        "成片包路径不能经过链接"
    );
    let entries = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
    Ok(entries
        .iter()
        .filter(|p| p.file_name() != ".DS_Store")
        .map(|p| p.path())
        .collect())
}
pub fn folder(dir: &Path) -> Result<PathBuf> {
    let entries = contents(dir)?;
    ensure!(
        entries.len() == 1 && entries[0].is_dir() && !entries[0].is_symlink(),
        "待审目录应有唯一成片包"
    );
    Ok(entries[0].clone())
}
fn package(path: &Path) -> Result<(usize, &str)> {
    let (n, title) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|s| s.split_once('-'))
        .context("成片目录须为 序号-短标题")?;
    ensure!(
        n.len() >= 2
            && n.bytes().all(|c| c.is_ascii_digit())
            && n.parse::<usize>()? > 0
            && component(title)?.trim() == title,
        "序号或标题无效"
    );
    ensure!(
        contents(path)?.len() == 2,
        "成片目录只允许 视频.mp4 和 封面.jpg"
    );
    for name in ["视频.mp4", "封面.jpg"] {
        let f = path.join(name);
        identity(&f)?;
        ensure!(f.metadata()?.len() > 0, "视频或封面为空");
    }
    Ok((n.parse()?, title))
}
fn metadata(root: &Path, rec: &Path, kind: &str) -> Result<(String, String, String)> {
    ensure!(
        rec.is_file() && matches!(kind, "直播" | "电台"),
        "原片不存在或类型无效"
    );
    let file = rec
        .file_name()
        .and_then(|n| n.to_str())
        .context("原片名异常")?;
    if rec.canonicalize()?.parent() == Some(&root.join("Source"))
        && root.join("data/recordings.sqlite3").exists()
    {
        let db = Connection::open_with_flags(
            root.join("data/recordings.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let mut stmt=db.prepare("SELECT member_id,member,substr(started_at,1,10),kind FROM recordings WHERE source_path=? AND status='downloaded'")?;
        let mut rows = stmt.query([format!("Source/{file}")])?;
        if let Some(row) = rows.next()? {
            let (id, name, date, stored): (i64, String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            ensure!(
                rows.next()?.is_none() && (stored == "电台") == (kind == "电台"),
                "原片归属或类型不符"
            );
            let group = members::local(root)?.query_row(
                "SELECT group_name FROM members WHERE id=?",
                [id],
                |r| r.get(0),
            )?;
            return Ok((group, name, date.replace('-', "")));
        }
    }
    let (prefix, stamp) = file
        .strip_prefix('【')
        .and_then(|s| s.split_once('】'))
        .context("请先登记原片或使用【团体-姓名】YYYYMMDD 格式")?;
    let (group, name) = prefix.split_once('-').context("请核对团体和姓名")?;
    ensure!(
        !group.is_empty()
            && !name.is_empty()
            && !prefix
                .chars()
                .any(|c| c.is_whitespace() || "，,".contains(c))
            && stamp.starts_with("20")
            && stamp.bytes().take_while(u8::is_ascii_digit).count() == 8,
        "原片信息无效"
    );
    Ok((group.into(), name.into(), stamp[..8].into()))
}
pub fn prefix(day: &str, name: &str) -> Result<String> {
    domain::headline::prefix(day.as_bytes(), name).context("登记日期或成员名不合法")
}
fn prepare(
    root: &Path,
    path: &Path,
    cfg: &Value,
    rec: &Path,
    kind: &str,
    time: Option<u64>,
    review: Option<(&str, bool)>,
) -> Result<(Vec<String>, Vec<&'static str>)> {
    package(path)?;
    let (group, name, day) = metadata(root, rec, kind)?;
    let prefix = prefix(&day, &name)?;
    let full_title = match review {
        Some((original, true)) => original.to_owned(),
        _ => {
            let media = render::probe(&path.join("视频.mp4"))?;
            let tags = &media["format"]["tags"];
            let title = tags["title"].as_str().context("成片缺少封面主标题元数据")?;
            let body = title
                .strip_prefix(&prefix)
                .and_then(|v| v.strip_prefix('：'))
                .context("成片标题前缀不符")?;
            let expected =
                domain::headline::published(day.as_bytes(), &name, body).context("成片标题无效")?;
            ensure!(
                domain::headline::matches(&observe::fields(tags), expected.as_bytes())
                    && review.is_none_or(|(v, _)| v == expected),
                "成片元数据与封面主标题不一致"
            );
            expected
        }
    };
    plan::title_field("投稿标题", &full_title)?;
    let mut args = vec![
        titles::argument(&full_title).context("投稿标题无效")?,
        format!("--desc={prefix} {kind}"),
        format!("--tag={group},{name},直播,切片,AI剪辑"),
        format!("--cover={}", path.join("封面.jpg").display()),
    ];
    let mut issues = options(cfg, &mut args)?;
    if let Some(t) = time {
        if t <= now() as u64 + 14400 || t > u32::MAX as u64 {
            issues.push("定时需要距提交超过 4 小时的 Unix 秒时间戳")
        }
        let idx = args
            .iter()
            .position(|s| s.starts_with("--up-"))
            .unwrap_or(args.len());
        args.insert(idx, format!("--dtime={t}"));
    }
    args.push(path.join("视频.mp4").display().to_string());
    Ok((args, issues))
}
pub fn preview(root: &Path, words: &[&str]) -> Result<()> {
    let mut cfg = config(root)?;
    if words == ["--check-config"] {
        let issues = options(&cfg, &mut vec![])?;
        ensure!(issues.is_empty(), "{}", issues.join("\n"));
        println!("投稿默认配置检查通过，发布前按成员模式核对授权");
        return Ok(());
    }
    let (folder, mut rest) = words.split_first().context("缺少成片目录")?;
    let (mut check, mut rec, mut kind, mut time) = (false, None, None, None);
    while let Some((&key, tail)) = rest.split_first() {
        if key == "--check" {
            check = true;
            rest = tail;
            continue;
        }
        let (&value, tail) = tail.split_first().context("缺少参数值")?;
        match key {
            "--recording" => rec = Some(root.join(value)),
            "--kind" => kind = Some(value),
            "--source" | "--statement" | "--dynamic" => cfg[&key[2..]] = json!(value),
            "--dtime" => time = Some(value.parse()?),
            _ => bail!("不支持的预览参数"),
        }
        rest = tail;
    }
    let (args, issues) = prepare(
        root,
        &root.join(folder),
        &cfg,
        &rec.context("需要 --recording")?,
        kind.context("需要 --kind")?,
        time,
        None,
    )?;
    println!(
        "本地投稿预览\n创作声明 {}\n{}\n{}",
        cfg["statement"],
        args.join("\n"),
        issues.join("\n")
    );
    if check {
        ensure!(issues.is_empty(), "请先补齐或修正投稿参数");
        uploader(root)?;
        println!("本地参数检查通过，实际投稿需核实复核快照和绑定账号");
    }
    Ok(())
}

struct Review<'a> {
    db: &'a Connection,
    root: &'a Path,
    member: i64,
    live: &'a str,
    version: &'a str,
}
fn unchanged(saved: &Value, actual: &Value) -> Result<bool> {
    Ok(delivery::unchanged(
        &serde_json::to_vec(saved)?,
        &serde_json::to_vec(actual)?,
        saved == actual,
    ))
}
pub(super) struct Evidence {
    attempt: String,
    owner: String,
    spent: Option<i64>,
    stage: Option<i64>,
    pub reason: Option<String>,
    pub bvid: Option<String>,
    aid: Option<String>,
}
impl Evidence {
    pub fn state(&self) -> delivery::Recovery {
        delivery::recovery(
            self.spent,
            self.stage,
            self.bvid.is_some() || self.aid.is_some(),
        )
    }
}
pub(super) fn evidence(db: &Connection, version: &str) -> Result<Evidence> {
    // The read-only queue must also work before the first post-upgrade migration.
    let has = exists(
        db,
        "SELECT 1 FROM sqlite_schema WHERE type='table' AND name='submission_delivery'",
        [],
    )?;
    let (columns, join) = if has {
        (
            "d.stage,d.reason,d.bvid,d.aid",
            "LEFT JOIN submission_delivery d USING(attempt)",
        )
    } else {
        ("NULL AS stage,NULL AS reason,NULL AS bvid,NULL AS aid", "")
    };
    let (spent, permits) = if db.table_exists(None, "uploader_permits")? {
        ("u.consumed", "LEFT JOIN uploader_permits u USING(attempt)")
    } else {
        ("NULL AS consumed", "")
    };
    Ok(db.query_one(
        &format!(
            "SELECT a.attempt,a.uid AS owner,{spent},{columns} FROM submission_attempts a
        {permits} {join} WHERE a.version=? AND a.result='unknown'"
        ),
        [version],
        |r| {
            Ok(Evidence {
                attempt: r.get("attempt")?,
                owner: r.get("owner")?,
                spent: r.get("consumed")?,
                stage: r.get("stage")?,
                reason: r.get("reason")?,
                bvid: r.get("bvid")?,
                aid: r.get("aid")?,
            })
        },
    )?)
}
impl Review<'_> {
    fn row(&self, phase: &str) -> Result<Value> {
        ledger::rows(self.db,
            "SELECT r.status,r.source_path,r.kind,c.clip_id,p.ordinal,v.folder
             FROM cut_progress p JOIN recordings r USING(member_id,live_id)
             JOIN render_versions v USING(version)
             JOIN candidates c ON c.clip_id=v.clip_id AND c.member_id=p.member_id AND c.live_id=p.live_id
             JOIN batch_jobs b ON b.batch=c.batch AND b.live_id=p.live_id AND b.member_id=p.member_id
             WHERE p.member_id=? AND p.live_id=? AND p.version=? AND p.phase=?
             AND c.position=p.ordinal AND c.state='waiting' AND b.closed=0",
             params![self.member,self.live,self.version,phase])?
             .pop().context("成员、候选、版本或阶段不匹配，禁止重复投稿")
    }
    fn retry<'a>(
        &self,
        observed: &'a Evidence,
        expected: &'a str,
        saved: &Value,
    ) -> Result<delivery::Retry<'a>> {
        let (stage, _) = delivery::advice(observed.state());
        let next = delivery::next(observed.state(), saved["workflow"] == "direct");
        reply::put(
            json!({"phase":"submitting","version":self.version,"delivery":stage,"next":next}),
        );
        let row = self.row("submitting")?;
        let e = delivery::Retry {
            expected,
            observed: &observed.attempt,
            stage: observed.stage,
            spent: observed.spent,
            journal: observed.bvid.is_some() || observed.aid.is_some(),
            posted: exists(
                self.db,
                "SELECT 1 FROM posts WHERE version=?1 OR clip_id=?2",
                params![self.version, row["clip_id"].as_str()],
            )?,
            bound: delivery::prior_owner(
                &observe::fields(saved),
                observed.owner.as_bytes(),
                row["clip_id"].as_str().context("候选身份缺失")?.as_bytes(),
            ),
        };
        let state = ticket::observe(
            self.db,
            domain::transaction::Scope {
                member: self.member,
                live: self.live,
                version: self.version,
            },
        )?;
        if !delivery::retryable(state, e) {
            reply::put(
                json!({"error":"retry_not_safe","next":if e.journal{"recover_receipt"}else{"reconcile_original_account"}}),
            );
            bail!("无法确认上次未提交，先核对原账号和已有回执，禁止重投")
        }
        Ok(e)
    }
    fn snapshot(
        &self,
        target: &str,
        direct: bool,
        notify: bool,
        phase: &str,
        run: Option<&DirectRun>,
        creative: Option<&Value>,
    ) -> Result<Value> {
        let row = self.row(phase)?;
        let owner = account::binding(self.db, self.member)?;
        ensure!(
            profile::current(self.root)?.id == self.member && row["status"] == "downloaded",
            "当前成员已切换或原片不可用"
        );
        let dir = folder(&safe(
            self.root,
            row["folder"].as_str().context("缺少输出目录")?,
        )?)?;
        let (n, topic) = package(&dir)?;
        ensure!(row["ordinal"] == n, "目录序号与候选不符");
        let cfg = config(self.root)?;
        let rec = safe(self.root, row["source_path"].as_str().context("缺少原片")?)?;
        let stamp = identity(&rec)?;
        let source_digest: String = self
            .db
            .query_row(
                "SELECT digest FROM source_revisions WHERE member_id=? AND live_id=? AND stamp=?",
                params![self.member, self.live, stamp],
                |r| r.get(0),
            )
            .context("原片身份已变或版本过旧，先重新核实并制作")?;
        let job = ledger::Job {
            db: self.db,
            root: self.root,
            member: self.member,
            live: self.live,
        };
        let clip = plan::pending_clip(job, self.version, n)?;
        plan::check_titles(&clip)?;
        let prior: Option<String> = self
            .db
            .query_row(
                "SELECT snapshot FROM review_seals WHERE version=?",
                [self.version],
                |r| r.get(0),
            )
            .optional()?;
        let seal: Option<Value> = prior.as_deref().map(serde_json::from_str).transpose()?;
        let selected = clip.get("watch").is_some();
        let legacy = creative.is_none()
            && clip.get("storyboard").is_none()
            && seal.as_ref().is_some_and(|s| {
                s.get("creative_review").is_none() && s.get("watch") == clip.get("watch")
            });
        let marker = seal.as_ref().and_then(|v| v.get("title_format"));
        ensure!(
            domain::headline::format_allowed(
                selected,
                seal.is_some(),
                marker.is_none(),
                marker.and_then(Value::as_i64)
            ),
            "未绑定观看候选或封存格式不匹配，保留历史版本"
        );
        let host = profile::current(self.root)?;
        let cast = guests::load(self.root, &host, std::slice::from_ref(&clip), n)?;
        let mut visual = pipeline::visual(self.root, self.db, &host, self.live)?;
        let full = pipeline::title(&visual, &clip)?;
        if selected {
            watch::bound(
                job,
                &clip,
                row["clip_id"].as_str().context("缺少候选身份")?,
                seal.is_some(),
                legacy,
            )?;
        } else {
            ensure!(
                clip["art"]["headline"]
                    .as_str()
                    .is_none_or(|s| domain::headline::plain(s) == topic),
                "旧封面与已审标题有冲突，保留原版并停止提交"
            );
        }
        ensure!(
            seal.as_ref()
                .is_none_or(|s| domain::headline::matches(&observe::fields(s), full.as_bytes())),
            "原封存标题冲突，禁止改名重签"
        );
        let (args, issues) = prepare(
            self.root,
            &dir,
            &cfg,
            &rec,
            if row["kind"] == "电台" {
                "电台"
            } else {
                "直播"
            },
            None,
            Some((&full, !selected)),
        )?;
        ensure!(issues.is_empty(), "{}", issues.join(" / "));
        let epoch = epoch(self.db, self.member)?;
        let mut data = json!({"source_digest":source_digest,"binding_epoch":epoch,"uid":owner,"member_id":self.member,"live_id":self.live,"clip_id":row["clip_id"],"version":self.version,"target":target,"kind":row["kind"],"config":cfg,"topic":topic,"title":&args[0][8..],"args":args});
        let mut scan = keywords::Scan::load(self.db, self.root, self.member, self.live)?;
        if selected {
            data["title_format"] = json!(1);
            if !matches!(target, "standalone" | "awaiting-season") {
                data["season_delay"] = json!(600);
                ensure!(
                    domain::season::timed(&observe::fields(&data), target.as_bytes()),
                    "合集目标或等待时间无效"
                );
            }
            data["headline"] = json!(domain::headline::plain(plan::headline(&clip)?));
            data["title_prefix"] = visual["prefix"].clone();
            data["watch"] = clip["watch"].clone();
            ensure!(
                domain::headline::locked(
                    data["title_format"].as_i64(),
                    data["title_prefix"].as_str().context("缺少日期和成员")?,
                    data["headline"].as_str().context("缺少封面标题")?,
                    data["title"].as_str().context("缺少投稿标题")?
                ),
                "封存标题与封面正文不符"
            );
        }
        let (stamp, carried) =
            pipeline::approved_visual(job, self.version, &mut visual, &cast, &clip, run)?;
        if let Some(key) = carried {
            ensure!(direct, "串行版本不允许携带整场依据");
            data["scope_renderer"] = json!(key);
        }
        scan.approved_visual(&visual)?;
        data["files"] = ledger::verify_package(
            job,
            self.version,
            row["folder"].as_str().context("缺少成片目录")?,
            &dir,
            &stamp,
            clip["title"] == topic && data["title"] == pipeline::title(&visual, &clip)?,
        )?;
        data["cast_digest"] = json!(stamp);
        if !legacy {
            let notes = creative
                .or_else(|| seal.as_ref()?.get("creative_review"))
                .context("尚未完成当前版本的创作复审")?;
            preview::accept_review(
                row["folder"].as_str().context("缺少目录")?,
                &clip,
                &data["files"],
                notes,
            )?;
            data["creative_review"] = notes.clone();
        }
        if let Some(stamp) = scan.snapshot(&clip, direct, notify)? {
            data["keyword_review"] = json!(stamp);
        }
        if direct {
            data["workflow"] = json!("direct");
        }
        let original:Option<String>=self.db.query_row("SELECT p.bvid FROM rejection_decisions d JOIN posts p USING(version) WHERE d.replacement=?",[row["clip_id"].as_str()],|r|r.get(0)).optional()?;
        if let Some(bv) = original {
            data["revision_of"] = json!(bv)
        }
        Ok(data)
    }
    fn sealed(&self) -> Result<Value> {
        let (snapshot, uid): (String, String) = self
            .db
            .query_row(
                "SELECT snapshot,uid FROM review_seals WHERE version=?",
                [self.version],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("请先用 cut seal 锁定并完成本条复核")?;
        let v: Value = serde_json::from_str(&snapshot)?;
        ensure!(
            v["uid"] == uid
                && v["member_id"] == self.member
                && v["live_id"] == self.live
                && v["version"] == self.version,
            "复核身份不符"
        );
        Ok(v)
    }
    fn receipt(&self, bv: &str, aid: Option<&str>) -> Result<()> {
        audit::bv(bv)?;
        if let Some(id) = aid {
            account::uid(id)?;
        }
        let tx = self.db.unchecked_transaction()?;
        let locked = Review { db: &tx, ..*self };
        let row = locked.row("submitting")?;
        let data = locked.sealed()?;
        let observed = evidence(&tx, self.version)?;
        ensure!(
            delivery::receipt(
                observed.state(),
                observed.bvid.as_deref(),
                observed.aid.as_deref(),
                bv,
                aid
            ),
            "未到提交阶段或回执与上传器持久记录不符"
        );
        let p = cut::get(&tx, self.member, self.live.parse()?)?.context("缺少进度")?;
        let attempt: String = tx
            .query_row(
                "SELECT uid FROM submission_attempts WHERE version=? AND result='unknown'",
                [self.version],
                |r| r.get(0),
            )
            .context("缺少当前版本的提交记录")?;
        let snapshot = ticket::read(&tx, self.member, self.live, self.version)?;
        let next = domain::protocol::record(
            snapshot.state,
            &observe::fields(&data),
            p.stage()?,
            domain::boundary::ReceiptKeys {
                member: self.member,
                live: self.live.as_bytes(),
                clip: row["clip_id"].as_str().context("回执候选缺失")?.as_bytes(),
                version: p.version().as_bytes(),
                owner: attempt.as_bytes(),
            },
            self.version.as_bytes(),
            exists(
                &tx,
                "SELECT 1 FROM posts WHERE bvid=? OR version=?",
                params![bv, self.version],
            )?,
        )
        .context("回执重复或候选、进度、账号、版本异常")?;
        let target = data["target"]
            .as_str()
            .filter(|t| !matches!(*t, "standalone" | "awaiting-season"));
        let at = now();
        let (post, resolve) = domain::sql::record(
            snapshot.scope(),
            domain::sql::Post {
                uid: data["uid"].as_str().context("缺少回执账号")?,
                clip: row["clip_id"].as_str().context("回执候选缺失")?,
                bvid: bv,
                aid,
                title: data["title"].as_str().context("缺少回执标题")?,
                at,
                target,
            },
        );
        let posts = snapshot.execute(post)?;
        let resolved = snapshot.execute(resolve)?;
        snapshot
            .apply(
                next,
                ticket::Change::Posted {
                    bvid: bv,
                    posts,
                    resolved,
                },
            )
            .context("提交期间进度或记录变化")?;
        let mut wake = None;
        if let Some(t) = target
            && data.get("title_format").is_some()
        {
            let (due, todo, timer) =
                domain::season::enqueue(&observe::fields(&data), bv, t, t.as_bytes(), at)
                    .context("合集复核快照缺失、目标冲突或回执时间异常")?;
            let tasks = tx.execute(todo.sql, ticket::params(todo.args))?;
            let timers = tx.execute(timer.sql, ticket::params(timer.args))?;
            let read = tx.query_one(
                "SELECT next_at FROM season_wakes WHERE bvid=? AND version=?",
                params![bv, self.version],
                |r| r.get::<_, i64>(0),
            )?;
            ensure!(
                domain::season::registered(tasks, timers, read, due),
                "合集待办保存失败"
            );
            wake = Some(due);
        }
        tx.commit()?;
        if let Some(due) = wake {
            audit::arm(self.root, bv, due);
        }
        println!("已记录回执 {bv} AV {}", aid.unwrap_or("待查"));
        Ok(())
    }
}
pub fn seal(
    job: ledger::Job,
    version: &str,
    target: &str,
    run: Option<&DirectRun>,
    path: &str,
) -> Result<()> {
    let ledger::Job {
        db,
        root,
        member,
        live,
    } = job;
    let notes = preview::read_review(root, path)?;
    let direct = run.is_some();
    if !matches!(target, "standalone" | "awaiting-season") {
        audit::target(target)?;
    }
    let tx = db.unchecked_transaction()?;
    let review = Review {
        db: &tx,
        root,
        member,
        live,
        version,
    };
    let mut data = review.snapshot(target, direct, true, "review", run, Some(&notes))?;
    if exists(&tx, "SELECT 1 FROM review_seals WHERE version=?", [version])? {
        ensure!(
            review.sealed()? == data,
            "该版本已锁定，变化需 revise 后重新复核"
        )
    } else {
        tx.execute(
            "INSERT INTO review_seals VALUES(?,?,?,?)",
            params![version, data["uid"].as_str(), data.to_string(), now()],
        )?;
    }
    tx.commit()?;
    data.as_object_mut().unwrap().remove("files");
    reply::put(
        json!({"version":version,"live_id":live,"uid":data["uid"],"clip_id":data["clip_id"],"target":target,"title":data["title"],"next":if direct{"submit_locked_version"}else{"obtain_version_approval"},"authorization_required":!direct}),
    );
    println!("{}", serde_json::to_string_pretty(&data)?);
    Ok(())
}
pub fn recover(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
    bv: &str,
    aid: Option<&str>,
) -> Result<()> {
    let r = Review {
        db,
        root,
        member,
        live,
        version,
    };
    r.row("submitting")?;
    audit::bv(bv)?;
    ensure!(
        evidence(db, version)?.state() == delivery::Recovery::Unknown,
        "已有本地证据，按 queue 恢复原版本或回执"
    );
    ensure!(
        !exists(db, "SELECT 1 FROM posts WHERE bvid=?", [bv])?,
        "该 BV 已有回执"
    );
    let aid = audit::confirm(&r.sealed()?, bv, aid)?;
    r.receipt(bv, Some(&aid))
}
pub struct DirectRun {
    pub scope_renderer: Option<String>,
    pub member: i64,
    pub live: i64,
    pub first: usize,
    pub owner: String,
    pub epoch: i64,
    pub config: Value,
    pub requested: bool,
    pub target: String,
    pub inputs: Vec<String>,
    pub topics: Vec<Value>,
    pub scope: String,
}

impl DirectRun {
    pub fn clip(&self, member: i64, live: i64, pos: usize, total: usize) -> Result<(&str, &Value)> {
        let index = domain::direct_index(
            domain::DirectScope {
                member: self.member,
                live: self.live,
                first: self.first,
                inputs: self.inputs.len(),
                topics: self.topics.len(),
            },
            member,
            live,
            pos,
            total,
        )
        .context("直发成员、场次或候选范围不符")?;
        Ok((&self.inputs[index], &self.topics[index]))
    }
}

pub fn epoch(db: &Connection, member: i64) -> Result<i64> {
    Ok(db.query_row(
        "SELECT coalesce((SELECT epoch FROM binding_epochs WHERE member_id=?),0)",
        [member],
        |r| r.get(0),
    )?)
}

pub(super) fn check_retry(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
) -> Result<()> {
    reply::put(
        json!({"read_only":true,"eligible":false,"version":version,"live_id":live,"session_checked":false}),
    );
    let direct = validate_retry(db, root, member, live, version)?;
    reply::put(
        json!({"eligible":true,"scope":"local_seal","workflow":if direct{"direct"}else{"serial"},
        "next":if direct{"resume_direct_version"}else{"retry_approved_version"}}),
    );
    println!("本地原版核对通过。未签发许可，未投稿。执行时仍须核对在线账号及授权范围。");
    Ok(())
}
pub(super) fn validate_retry(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
) -> Result<bool> {
    domain::codec::positive(live.as_bytes()).context("场次格式无效")?;
    let r = Review {
        db,
        root,
        member,
        live,
        version,
    };
    let saved = r.sealed()?;
    let observed = evidence(db, version)?;
    r.retry(&observed, &observed.attempt, &saved)?;
    let target = saved["target"].as_str().context("原去向缺失")?;
    if !matches!(target, "standalone" | "awaiting-season") {
        audit::target(target)?;
    }
    let direct = saved["workflow"] == "direct";
    ensure!(
        !direct || profile::mode(db, member)? == "direct",
        "原直发模式已变化"
    );
    reply::put(json!({"next":"check_review_inputs"}));
    let current = r.snapshot(target, direct, false, "submitting", None, None)?;
    if !unchanged(&saved, &current)? {
        reply::put(json!({"error":"review_changed"}));
        bail!("已审核内容、参数或绑定变化，请核对原始依据")
    }
    Ok(direct)
}

pub fn publish(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
    run: Option<&DirectRun>,
    retry: bool,
) -> Result<Option<String>> {
    let r = Review {
        db,
        root,
        member,
        live,
        version,
    };
    let phase = if retry { "submitting" } else { "review" };
    reply::put(json!({"phase":phase,"version":version,"archive_verified":false}));
    let before = |code: &str, step: &str| {
        reply::put(json!({"error":code,"next":step,"version":version}));
    };
    if !exists(db, "SELECT 1 FROM review_seals WHERE version=?", [version])? {
        reply::put(
            json!({"status":"needs_authorization","error":"review_required","next":"inspect_and_seal"}),
        );
        bail!("缺少已锁定的复核版本");
    }
    let saved = r.sealed()?;
    let previous = if retry {
        let old = evidence(db, version)?;
        r.retry(&old, &old.attempt, &saved)?;
        Some(old.attempt)
    } else {
        reply::put(json!({"delivery":"not_started"}));
        None
    };
    let direct = saved["workflow"] == "direct";
    ensure!(
        direct == run.is_some(),
        "投稿模式不符。直发原版请按原范围使用 --publish-all --resume-version"
    );
    public(&saved["config"])?;
    let target = saved["target"].as_str().context("缺少去向")?;
    let current = r.snapshot(target, direct, true, phase, None, None)?;
    if current["keyword_review"] != saved["keyword_review"] {
        reply::put(json!({"error":"keyword_review_changed","next":"revise_and_review"}));
        bail!("关键词或核查依据变化，请重新制作并复核");
    }
    if !unchanged(&saved, &current)? {
        before("review_changed", "check_review_inputs");
        bail!("复核后发生变化，需重新复核")
    }
    let cli =
        uploader(root).inspect_err(|_| before("uploader_incompatible", "rebuild_uploader"))?;
    if saved.get("title_format").is_some() {
        let contract = Command::new(&cli)
            .arg("--posting-contract")
            .stdin(std::process::Stdio::null())
            .output()?;
        ensure!(
            contract.status.success()
                && contract.stdout == format!("{}\n", delivery::POSTING_CONTRACT).as_bytes(),
            "当前上传器不支持已审封面标题与去向校验，停止签发许可"
        );
    }
    let session = Session::open(saved["uid"].as_str().context("缺少账号")?)
        .inspect_err(|_| before("identity_unconfirmed", "check_original_account"))?;
    if !matches!(target, "standalone" | "awaiting-season") {
        audit::route(db, root, member, &session, target, false, None)
            .inspect_err(|_| before("season_unconfirmed", "configure_season"))?;
    }
    let login = session
        .for_upload(root)
        .inspect_err(|_| before("login_copy_failed", "check_login"))?;
    let tmp = tempfile::tempdir_in(safe(root, ".tmp")?)?;
    let mut args: Vec<String> = serde_json::from_value(saved["args"].clone())?;
    let video = PathBuf::from(args.pop().context("缺少视频")?);
    for name in ["视频.mp4", "封面.jpg"] {
        let copy = tmp.path().join(name);
        fs::copy(video.with_file_name(name), &copy)
            .inspect_err(|_| before("media_unreadable", "check_review_inputs"))?;
        if saved["files"][name] != digest(&copy)? {
            before("review_changed", "check_review_inputs");
            bail!("文件在复核后发生变化")
        }
    }
    for a in &mut args {
        if a.starts_with("--cover=") {
            *a = format!("--cover={}", tmp.path().join("封面.jpg").display())
        }
    }
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    let live_id = live.parse()?;
    let p = cut::get(&tx, member, live_id)?.context("缺少当前任务")?;
    let epoch = epoch(&tx, member)?;
    let locked = Review { db: &tx, ..r };
    let account = account::binding(&tx, member)?;
    let snapshot = ticket::read(&tx, member, live, version)?;
    let observed;
    let renewal = if let Some(expected) = previous.as_deref() {
        observed = self::evidence(&tx, version)?;
        let e = locked.retry(&observed, expected, &saved)?;
        let count = snapshot.execute(domain::sql::withdraw(
            now(),
            expected,
            version,
            &account,
            false,
        ))?;
        Some((e, count))
    } else {
        None
    };
    let submission = domain::authorization::Attempt {
        phase: p.stage()?,
        member,
        active: profile::current(root)?.id,
        live: live_id,
        pos: p.ordinal,
        total: p.total,
        version: p.version().as_bytes(),
        requested: version.as_bytes(),
        snapshot: unchanged(
            &saved,
            &locked.snapshot(target, direct, false, phase, None, None)?,
        )?,
        account: account.as_bytes(),
        sealed: unchanged(&saved, &locked.sealed()?)?,
        epoch,
        consumed: exists(
            &tx,
            "SELECT 1 FROM submission_attempts WHERE version=? AND result!='no_post'",
            [version],
        )?,
        receipt: exists(&tx, "SELECT 1 FROM posts WHERE version=?", [version])?,
    };
    let persisted: String;
    let evidence = if let Some(scope) = run {
        persisted = tx.query_row(
            "SELECT scope FROM direct_scopes JOIN batch_jobs USING(batch,member_id,live_id)
            WHERE member_id=? AND live_id=? AND closed=0",
            params![member, live],
            |r| r.get(0),
        )?;
        Some(domain::authorization::Run {
            member: scope.member,
            live: scope.live,
            first: scope.first,
            mode: profile::mode(&tx, member)?,
            requested: scope.requested,
            epoch: scope.epoch,
            owner: scope.owner.as_bytes(),
            config: saved["config"] == scope.config,
            target: scope.target.as_bytes(),
            scope: scope.scope.as_bytes(),
            persisted: persisted.as_bytes(),
            files: current["files"] == saved["files"],
            inputs: scope.inputs.iter().map(String::as_bytes).collect(),
            topics: scope.topics.iter().map(observe::atom).collect(),
        })
    } else {
        None
    };
    let fields = observe::fields(&saved);
    let next = if let Some((e, count)) = renewal {
        delivery::reissue(
            &session.checked,
            snapshot.state,
            e,
            count,
            &fields,
            submission,
            evidence,
        )
    } else {
        domain::session::issue(
            &session.checked,
            snapshot.state,
            &fields,
            submission,
            evidence,
        )
    }
    .context("复核依据、账号或直发范围变化，或授权已消耗，先对账或重新复核")
    .inspect_err(|_| before("permit_rejected", "inspect_queue"))?;
    let attempt = Uuid::new_v4().to_string();
    if !session.intact(&login) {
        before("login_changed", "check_login");
        bail!("临时登录文件已变化，拒绝签发许可")
    }
    let request_hash = account::login_data::request(&args, &session.login_digest());
    let (issue, permit) = domain::sql::grant(
        &attempt,
        snapshot.scope().version,
        saved["uid"].as_str().context("缺少封存账号")?,
        now(),
        &request_hash,
    );
    let attempts = snapshot.execute(issue)?;
    let permits = snapshot.execute(permit)?;
    let stages = tx.execute(
        "INSERT INTO submission_delivery(attempt,stage) VALUES(?,?)",
        params![attempt, delivery::ISSUED],
    )?;
    if let Some(old) = previous.as_deref() {
        let actual = self::evidence(&tx, version)?;
        ensure!(
            delivery::renewed(
                old,
                &attempt,
                &actual.attempt,
                (attempts, permits, stages),
                (next, ticket::observe(&tx, snapshot.scope())?),
                actual.stage,
                actual.bvid.is_some() || actual.aid.is_some()
            ),
            "许可重签回读不符，保留原尝试"
        );
    } else {
        snapshot
            .apply(next, ticket::Change::Grant { attempts, permits })
            .context("进度已变化")?;
    }
    tx.commit()?;
    reply::put(
        json!({"phase":"submitting","status":"unknown","delivery":"submission_unknown","attempt":attempt,"version":version,"uid":saved["uid"],"next":"reconcile_original_account"}),
    );
    let launched = control::submission_lock().and_then(|lock| {
        Ok(Command::new(cli)
            .current_dir(tmp.path())
            .arg("--user-cookie")
            .arg(&login.file)
            .arg("--submit")
            .env("IDOLCUT_ATTEMPT", &attempt)
            .args(args)
            .arg(tmp.path().join("视频.mp4"))
            .stdin(lock)
            .output()?)
    });
    let mut observed = self::evidence(db, version)?;
    ensure!(observed.attempt == attempt, "尝试编号变化，停止投稿");
    if observed.stage == Some(delivery::SENDING)
        && let Ok(out) = &launched
        && std::str::from_utf8(&out.stderr).is_ok_and(|s| {
            s.lines()
                .any(|l| l == "IDOLCUT_FAILURE=receipt_storage_failed")
        })
        && let Some(line) = std::str::from_utf8(&out.stdout)
            .ok()
            .and_then(|s| s.lines().find_map(|l| l.strip_prefix("投稿成功 ")))
        && let Ok(data) = serde_json::from_str::<Value>(line)
        && let Some(bv) = data["bvid"].as_str().filter(|b| audit::bv(b).is_ok())
    {
        let aid = number(&data["aid"]);
        reply::put(json!({"reported_bvid":bv,"error":"receipt_storage_failed"}));
        let tx = db.unchecked_transaction()?;
        ticket::advance(
            &tx,
            &attempt,
            delivery::SENDING,
            delivery::ACCEPTED,
            Some(bv),
            account::uid(&aid).ok(),
        )?;
        tx.commit()?;
        observed = self::evidence(db, version)?;
        reply::put(json!({"warning":"receipt_storage_recovered","error":null}));
    }
    let result = if let Some(bv) = observed.bvid.as_deref() {
        reply::put(
            json!({"delivery":"receipt_saved","bvid":bv,"status":"receipt_recorded","next":"recover_receipt"}),
        );
        r.receipt(bv, observed.aid.as_deref())
            .inspect_err(|_| reply::put(json!({"error":"receipt_storage_failed"})))?;
        bv.to_owned()
    } else {
        let code = match &launched {
            Err(_) => "worker_launch_failed",
            Ok(out) => std::str::from_utf8(&out.stderr)
                .ok()
                .and_then(|s| s.lines().find_map(|l| l.strip_prefix("IDOLCUT_FAILURE=")))
                .unwrap_or_default(),
        };
        let reason = delivery::reason(code, !session.intact(&login));
        let (stage, _) = delivery::advice(observed.state());
        let next = delivery::next(observed.state(), direct);
        reply::put(
            json!({"status":if observed.state()==delivery::Recovery::Unknown{"unknown"}else{"blocked"},
            "error":reason,"delivery":stage,"next":next,"version":version,"attempt":attempt}),
        );
        // Only a syntactically valid public BV is reported as a reconciliation
        // hint if persistence failed. Never echo raw subprocess output.
        if observed.stage == Some(delivery::SENDING)
            && let Ok(out) = launched
            && let Some(line) = std::str::from_utf8(&out.stdout)
                .ok()
                .and_then(|s| s.lines().find_map(|l| l.strip_prefix("投稿成功 ")))
            && let Ok(data) = serde_json::from_str::<Value>(line)
            && let Some(bv) = data["bvid"].as_str().filter(|b| audit::bv(b).is_ok())
        {
            reply::put(json!({"reported_bvid":bv}));
            println!("上传器报告 {bv}，按原账号核对后补登记");
        }
        db.execute("UPDATE submission_delivery SET reason=?1 WHERE attempt=?2 AND stage=?3 AND bvid IS NULL",
            params![reason,attempt,observed.stage])?;
        bail!("投稿中断，阶段 {stage}，原因 {reason}，下一步 {next}。保留已审核成片，不自动重投")
    };
    drop(tmp);
    reply::put(
        json!({"phase":"posted","bvid":result,"status":"receipt_recorded","next":"verify_receipt"}),
    );
    let rejected = audit::after_submit(db, root, &session, &result)
        .inspect_err(|_|reply::put(json!({"error":"archive_check_failed","delivery":"receipt_saved","next":"verify_receipt"})))?;
    let (posted, collection): (bool, bool) = db.query_one(
        "SELECT public_ok,season_ok IS 1 FROM posts WHERE bvid=?",
        [&result],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    reply::put(
        json!({"status":"ok","phase":if rejected{"rejected"}else{"posted"},"delivery":delivery::outcome(!rejected,posted,rejected,collection),
        "archive_verified":!rejected,"verified":!rejected && collection,
        "next":if rejected{"rejection_decision"}else if !collection{"check_season"}else{"advance_verified"}}),
    );
    Ok((!rejected).then_some(result))
}

// An empty recent list alone never proves non-submission. Only accept an explicit
// human reconciliation on the original account. The old permit stays spent.
pub fn reconcile(root: &Path, db: &Connection, member: i64, id: i64, version: &str) -> Result<()> {
    use std::io::IsTerminal;
    ensure!(
        std::io::stdin().is_terminal(),
        "需在本机终端核对原账号，禁止自动回退"
    );
    let live = id.to_string();
    let r = Review {
        root,
        db,
        member,
        live: &live,
        version,
    };
    r.row("submitting")?;
    let saved = r.sealed()?;
    let owner = saved["uid"].as_str().context("缺少原账号")?;
    let session = Session::open(owner)?;
    let recent = audit::recent(&session)?;
    ensure!(
        !recent.values().any(|a| a["title"] == saved["title"]),
        "存在同名稿件，保持提交中，先核实回执"
    );
    ensure!(
        evidence(db, version)?.state() != delivery::Recovery::Receipt,
        "已有回执，禁止撤回尝试"
    );
    let (attempt,started):(String,i64)=db.query_one("SELECT attempt,started FROM submission_attempts WHERE version=? AND uid=? AND result='unknown'",params![version,owner],|r|Ok((r.get(0)?,r.get(1)?)))?;
    println!(
        "原账号 {owner}，版本 {version}，提交时间 {started}。列表并非完整证据，请独立核实创作中心、内容及时间。"
    );
    let decision = account::prompt("仅确认未产生稿件时输入版本号，否则退出 ")?;
    finish_attempt(&r, &attempt, &saved, Some(&decision))
}

pub fn restore(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
    receipt: bool,
) -> Result<()> {
    let r = Review {
        db,
        root,
        member,
        live,
        version,
    };
    r.row("submitting")?;
    let observed = evidence(db, version)?;
    if receipt {
        let bv = observed
            .bvid
            .as_deref()
            .context("没有上传器保存的回执，禁止猜测稿号")?;
        r.receipt(bv, observed.aid.as_deref())?;
        reply::put(
            json!({"phase":"posted","bvid":bv,"delivery":"receipt_saved","next":"verify_receipt"}),
        );
        return Ok(());
    }
    let (stage, next) = delivery::advice(observed.state());
    reply::put(json!({"delivery":stage,"next":next,"version":version}));
    ensure!(
        !matches!(
            observed.state(),
            delivery::Recovery::Unknown | delivery::Recovery::Receipt
        ),
        "无法确认未产生稿件，先按原账号对账"
    );
    finish_attempt(&r, &observed.attempt, &r.sealed()?, None)
}

fn finish_attempt(r: &Review, attempt: &str, saved: &Value, decision: Option<&str>) -> Result<()> {
    let (member, live, version) = (r.member, r.live, r.version);
    let owner = saved["uid"].as_str().context("缺少封存账号")?;
    let tx = rusqlite::Transaction::new_unchecked(r.db, rusqlite::TransactionBehavior::Immediate)?;
    let recorded = exists(&tx, "SELECT 1 FROM posts WHERE version=?", [version])?;
    let locked = Review { db: &tx, ..*r };
    let row = locked.row("submitting")?;
    let snapshot = ticket::read(&tx, member, live, version)?;
    let observed = evidence(&tx, version)?;
    ensure!(
        observed.attempt == attempt
            && locked.sealed()? == *saved
            && observed.bvid.is_none()
            && observed.aid.is_none(),
        "尝试或回执变化"
    );
    let next = if let Some(answer) = decision {
        domain::protocol::retire(
            snapshot.state,
            recorded,
            observed.attempt == attempt,
            locked.sealed()? == *saved,
            attempt,
            answer,
            version,
        )
    } else {
        let safe = delivery::restorable(
            snapshot.state,
            observed.stage,
            recorded,
            observed.bvid.is_some() || observed.aid.is_some(),
            row["clip_id"] == saved["clip_id"] && row["clip_id"].is_string(),
            observed.attempt == attempt,
            observed.state() != delivery::Recovery::Unknown,
        );
        domain::protocol::step(snapshot.state, domain::protocol::Event::Reconcile, safe)
    }
    .context("对账尚未确认，禁止重投")?;
    let resolved = snapshot.execute(domain::sql::withdraw(
        now(),
        attempt,
        version,
        owner,
        decision.is_some(),
    ))?;
    snapshot
        .apply(next, ticket::Change::Withdraw { resolved })
        .context("提交状态或阶段变化")?;
    let plan = delivery::restore(member, live, version, attempt);
    ensure!(
        tx.execute(plan.sql, ticket::params(plan.args))? == 1,
        "恢复范围变化"
    );
    let direct = saved["workflow"] == "direct";
    let same = locked
        .snapshot(
            saved["target"].as_str().context("去向缺失")?,
            direct,
            false,
            "review",
            None,
            None,
        )
        .and_then(|v| unchanged(saved, &v))
        .unwrap_or(false);
    let want = delivery::reopen(
        next,
        resolved == 1,
        recorded,
        same,
        locked.sealed()? == *saved,
    );
    // Temporary input errors must not discard the sealed version.
    if want.is_none() {
        if decision.is_some() {
            ensure!(tx.execute("UPDATE cut_progress SET phase='ready' WHERE member_id=? AND live_id=? AND version=? AND phase='review'",params![member,live,version])?==1,"进度变化");
            ensure!(
                ticket::read(&tx, member, live, version)?.state == next,
                "撤回进度不一致"
            );
            tx.commit()?;
            reply::put(json!({"phase":"ready","review_reused":false,"next":"revise_and_review"}));
            println!(
                "人工对账确认未投稿。审核依据变化或无法核实，保留原件及历史，须重新制作和审核。"
            );
            return Ok(());
        }
        reply::put(
            json!({"status":"needs_authorization","phase":"submitting","error":"review_changed","next":"check_review_inputs"}),
        );
        bail!("审核依据已变化或无法核实，未修改旧尝试。恢复原始依据后重试，明确放弃复用才退回修改")
    }
    ensure!(
        Some(ticket::read(&tx, member, live, version)?.state) == want,
        "复核进度不一致"
    );
    tx.commit()?;
    reply::put(
        json!({"phase":"review","delivery":"not_started","version":version,"review_reused":true,
        "next":if direct{"resume_direct_version"}else{"publish_approved_version"}}),
    );
    println!("旧许可已终结，原成片和复核依据一致。恢复命令未投稿。");
    Ok(())
}
