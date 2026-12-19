use super::*;
use account::{Session, number};
use chrono::NaiveDate as Date;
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
        probe.status.success() && probe.stdout == b"upload-v2\n",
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
    let cfg: Value = serde_json::from_slice(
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
        "投稿配置含未支持字段，请按示例核对"
    );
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
    if cfg["tid"] != 137 {
        issues.push("需要 tid=137")
    } else {
        args.push("--tid=137".into())
    }
    if cfg["human_type2"] != 1002 {
        issues.push("需要 human_type2=1002")
    }
    if let Some(code) = code {
        args.push(format!(
            r#"--extra-fields={{"human_type2": 1002, "creation_statement": {{"id": {code}}}}}"#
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
        _ => issues.push("copyright 需要选择 1 自制或 2 转载"),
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
            domain::settings(
                visible(cfg),
                cfg["tid"].as_i64().unwrap_or_default(),
                cfg["human_type2"].as_i64().unwrap_or_default(),
                code.unwrap_or_default()
            ),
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
    let stamp = Date::parse_from_str(day, "%Y%m%d")?;
    Ok(format!("{} {name}", stamp.format("%y%m%d")))
}
fn prepare(
    root: &Path,
    path: &Path,
    cfg: &Value,
    rec: &Path,
    kind: &str,
    time: Option<u64>,
) -> Result<(Vec<String>, Vec<&'static str>)> {
    let (_, topic) = package(path)?;
    let (group, name, day) = metadata(root, rec, kind)?;
    let prefix = prefix(&day, &name)?;
    let mut args = vec![
        format!("--title={prefix}：{topic}"),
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
    fn snapshot(&self, target: &str, direct: bool, notify: bool) -> Result<Value> {
        let row = self.row("review")?;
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
        )?;
        ensure!(issues.is_empty(), "{}", issues.join(" / "));
        let epoch = epoch(self.db, self.member)?;
        let mut data = json!({"source_digest":source_digest,"binding_epoch":epoch,"uid":owner,"member_id":self.member,"live_id":self.live,"clip_id":row["clip_id"],"version":self.version,"target":target,"kind":row["kind"],"config":cfg,"topic":topic,"title":&args[0][8..],"args":args});
        let scan = keywords::Scan::load(self.db, self.root, self.member, self.live)?;
        let job = ledger::Job {
            db: self.db,
            root: self.root,
            member: self.member,
            live: self.live,
        };
        let clip = plan::pending_clip(job, self.version, n)?;
        let host = profile::current(self.root)?;
        let cast = guests::load(self.root, &host, std::slice::from_ref(&clip), n)?;
        let visual = pipeline::visual(self.root, self.db, &host, self.live)?;
        let stamp = pipeline::stamp(&visual, &cast, &clip)?;
        data["files"] = ledger::verify_package(
            self.db,
            self.member,
            self.live,
            self.version,
            row["folder"].as_str().context("缺少成片目录")?,
            &dir,
            &stamp,
            clip["title"] == topic && data["title"] == pipeline::title(&visual, &clip)?,
        )?;
        data["cast_digest"] = json!(stamp);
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
        let row = self.row("submitting")?;
        let data = self.sealed()?;
        ensure!(
            domain::identity(
                data["member_id"].as_i64().unwrap_or_default(),
                self.member,
                data["live_id"] == self.live,
                data["clip_id"] == row["clip_id"],
                data["version"] == self.version
            ),
            "回执候选不符"
        );
        let p = cut::get(&tx, self.member, self.live.parse()?)?.context("缺少进度")?;
        let attempt: String = tx
            .query_row(
                "SELECT uid FROM submission_attempts WHERE version=? AND result='unknown'",
                [self.version],
                |r| r.get(0),
            )
            .context("缺少当前版本的提交记录")?;
        ensure!(
            domain::record_receipt(
                p.stage()?,
                exists(
                    &tx,
                    "SELECT 1 FROM posts WHERE bvid=? OR version=?",
                    params![bv, self.version]
                )?,
                !attempt.is_empty(),
                data["uid"] == attempt,
                p.version() == self.version
            ),
            "回执重复或账号、版本异常"
        );
        ensure!(
            domain::transition(p.stage()?, domain::Phase::Posted, false, false, false),
            "未处于提交阶段"
        );
        let target = data["target"]
            .as_str()
            .filter(|t| !matches!(*t, "standalone" | "awaiting-season"));
        tx.execute("INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,aid,title,submitted,season_ok,target) VALUES(?,?,?,?,?,?,?,?,?,?,?)",params![self.version,data["uid"].as_str(),self.member,self.live,row["clip_id"].as_str(),bv,aid,data["title"].as_str(),now(),target.is_none(),target])?;
        ensure!(tx.execute("UPDATE cut_progress SET phase='posted',bvid=? WHERE member_id=? AND live_id=? AND phase='submitting' AND version=?",params![bv,self.member,self.live,self.version])?==1,"提交期间进度变化");
        tx.execute("UPDATE submission_attempts SET result='recorded',resolved=? WHERE version=? AND result='unknown'",params![now(),self.version])?;
        tx.commit()?;
        println!("已记录回执 {bv} AV {}", aid.unwrap_or("待查"));
        Ok(())
    }
}
pub fn seal(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
    target: &str,
    direct: bool,
) -> Result<()> {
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
    let mut data = review.snapshot(target, direct, true)?;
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
        !exists(db, "SELECT 1 FROM posts WHERE bvid=?", [bv])?,
        "该 BV 已有回执"
    );
    let aid = audit::confirm(&r.sealed()?, bv, aid)?;
    r.receipt(bv, Some(&aid))
}
pub struct DirectRun {
    pub owner: String,
    pub epoch: i64,
    pub config: Value,
    pub requested: bool,
    pub target: String,
    pub inputs: Vec<String>,
    pub topics: Vec<Value>,
    pub scope: String,
}

pub fn epoch(db: &Connection, member: i64) -> Result<i64> {
    Ok(db.query_row(
        "SELECT coalesce((SELECT epoch FROM binding_epochs WHERE member_id=?),0)",
        [member],
        |r| r.get(0),
    )?)
}

pub fn publish(
    db: &Connection,
    root: &Path,
    member: i64,
    live: &str,
    version: &str,
    run: Option<&DirectRun>,
) -> Result<Option<String>> {
    let r = Review {
        db,
        root,
        member,
        live,
        version,
    };
    if !exists(db, "SELECT 1 FROM review_seals WHERE version=?", [version])? {
        reply::put(
            json!({"status":"needs_authorization","error":"review_required","next":"inspect_and_seal"}),
        );
        bail!("缺少已锁定的复核版本");
    }
    let saved = r.sealed()?;
    let direct = saved["workflow"] == "direct";
    ensure!(
        direct == run.is_some(),
        "自动版本不得沿用旧授权，请 revise 后逐条复核或重新直发"
    );
    public(&saved["config"])?;
    let target = saved["target"].as_str().context("缺少去向")?;
    let current = r.snapshot(target, direct, true)?;
    if current["keyword_review"] != saved["keyword_review"] {
        reply::put(json!({"error":"keyword_review_changed","next":"revise_and_review"}));
        bail!("关键词或核查依据变化，请重新制作并复核");
    }
    ensure!(current == saved, "复核后发生变化，需重新复核");
    let cli = uploader(root)?;
    let session = Session::open(saved["uid"].as_str().context("缺少账号")?)?;
    if !matches!(target, "standalone" | "awaiting-season") {
        audit::section(root, &session, target)?;
    }
    let tmp = tempfile::tempdir_in(safe(root, ".tmp")?)?;
    let mut args: Vec<String> = serde_json::from_value(saved["args"].clone())?;
    let video = PathBuf::from(args.pop().context("缺少视频")?);
    for name in ["视频.mp4", "封面.jpg"] {
        let copy = tmp.path().join(name);
        fs::copy(video.with_file_name(name), &copy)?;
        ensure!(
            saved["files"][name] == digest(&copy)?,
            "文件在复核后发生变化"
        );
    }
    for a in &mut args {
        if a.starts_with("--cover=") {
            *a = format!("--cover={}", tmp.path().join("封面.jpg").display())
        }
    }
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    let p = cut::get(&tx, member, live.parse()?)?.context("缺少当前任务")?;
    ensure!(
        domain::authorize(
            domain::transition(p.stage()?, domain::Phase::Submitting, false, false, false),
            profile::current(root)?.id == member,
            p.version() == version,
            r.snapshot(target, direct, false)? == saved,
            account::binding(db, member)? == saved["uid"],
            r.sealed()? == saved
        ),
        "版本或账号发生变化，请重新复核"
    );
    let epoch = epoch(&tx, member)?;
    ensure!(
        domain::authorize_attempt(
            r.sealed()? == saved,
            epoch,
            saved["binding_epoch"].as_i64().unwrap_or(-1),
            exists(
                &tx,
                "SELECT 1 FROM submission_attempts WHERE version=?",
                [version]
            )?,
            exists(&tx, "SELECT 1 FROM posts WHERE version=?", [version])?
        ),
        "此授权已消耗或绑定发生变化，先对账或重新复核"
    );
    if let Some(scope) = run {
        let persisted: String = tx.query_row(
            "SELECT scope FROM direct_scopes JOIN batch_jobs USING(batch,member_id,live_id)
            WHERE member_id=? AND live_id=? AND closed=0",
            params![member, live],
            |r| r.get(0),
        )?;
        ensure!(
            domain::direct_allowed(
                profile::mode(&tx, member)? == "direct",
                scope.requested,
                p.stage()?,
                direct && p.version() == version,
                saved.get("revision_of").is_some(),
                saved["uid"] == scope.owner && epoch == scope.epoch,
                saved["config"] == scope.config
                    && target == scope.target
                    && persisted == scope.scope,
                current["files"] == saved["files"]
                    && current["cast_digest"] == scope.inputs[p.ordinal - 1]
                    && current["keyword_review"] == scope.topics[p.ordinal - 1]
            ),
            "直发范围、生成物或成员设置变化，已停止"
        );
    }
    let attempt = Uuid::new_v4().to_string();
    tx.execute("INSERT INTO submission_attempts(attempt,version,uid,started,result) VALUES(?,?,?,?,'unknown')",params![attempt,version,saved["uid"].as_str(),now()])?;
    let request_hash = account::login_data::request(&args, &session.login_digest)?;
    tx.execute(
        "INSERT INTO uploader_permits(attempt,request_hash) VALUES(?,?)",
        params![attempt, request_hash],
    )?;
    ensure!(tx.execute("UPDATE cut_progress SET phase='submitting' WHERE member_id=? AND live_id=? AND phase='review' AND version=?",params![member,live,version])?==1,"进度已变化");
    tx.commit()?;
    reply::put(
        json!({"phase":"submitting","status":"unknown","attempt":attempt,"version":version,"uid":saved["uid"],"next":"reconcile_original_account"}),
    );
    let result = (|| -> Result<String> {
        let out = Command::new(cli)
            .current_dir(tmp.path())
            .arg("--user-cookie")
            .arg(&session.cookie)
            .arg("--submit")
            .env("IDOLCUT_ATTEMPT", &attempt)
            .args(args)
            .arg(tmp.path().join("视频.mp4"))
            .stdin(control::submission_lock()?)
            .output()?;
        ensure!(out.status.success(), "提交未确认");
        let response: Value = serde_json::from_str(
            std::str::from_utf8(&out.stdout)?
                .rsplit_once("投稿成功 ")
                .and_then(|(_, s)| s.lines().next())
                .context("缺少回执")?,
        )?;
        let bv = response["bvid"].as_str().context("缺少 BV")?;
        let aid = (!response["aid"].is_null()).then(|| number(&response["aid"]));
        r.receipt(bv, aid.as_deref())?;
        Ok(bv.to_owned())
    })()
    .map_err(|_| anyhow::anyhow!("投稿结果不明，先回查创作中心，禁止重投"))?;
    drop(tmp);
    reply::put(
        json!({"phase":"posted","bvid":result,"status":"receipt_recorded","next":"verify_receipt"}),
    );
    let rejected = audit::after_submit(db, root, &session, &result)?;
    reply::put(
        json!({"status":"ok","phase":if rejected{"rejected"}else{"posted"},"next":if rejected{"rejection_decision"}else{"advance_verified"}}),
    );
    Ok((!rejected).then_some(result))
}

// An empty recent list alone never proves non-submission. Only accept an explicit
// human reconciliation on the original account. The consumed version stays spent.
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
    let (attempt,started):(String,i64)=db.query_row("SELECT attempt,started FROM submission_attempts WHERE version=? AND uid=? AND result='unknown'",params![version,owner],|r|Ok((r.get(0)?,r.get(1)?)))?;
    println!(
        "原账号 {owner}，版本 {version}，提交时间 {started}。列表并非完整证据，请独立核实创作中心、内容及时间。"
    );
    let decision = account::prompt("仅确认未产生稿件时输入版本号，否则退出 ")?;
    let tx = db.unchecked_transaction()?;
    let recorded = exists(&tx, "SELECT 1 FROM posts WHERE version=?", [version])?;
    let ok = domain::reconcile_attempt(
        r.row("submitting").is_ok(),
        recorded,
        saved["uid"] == owner,
        !attempt.is_empty(),
        decision == version,
    );
    ensure!(
        domain::transition(
            domain::Phase::Submitting,
            domain::Phase::Ready,
            ok,
            recorded,
            false
        ),
        "对账尚未确认，禁止重投"
    );
    ensure!(tx.execute("UPDATE submission_attempts SET result='no_post',evidence='original_uid_session_and_operator_review',resolved=? WHERE attempt=? AND result='unknown'",params![now(),attempt])?==1,"提交状态变化");
    ensure!(tx.execute("UPDATE cut_progress SET phase='ready' WHERE member_id=? AND live_id=? AND phase='submitting' AND version=?",params![member,live,version])?==1,"提交阶段变化");
    tx.commit()?;
    println!("已保留原尝试。重新制作、锁定并取得新版本授权后才能投稿。");
    Ok(())
}
