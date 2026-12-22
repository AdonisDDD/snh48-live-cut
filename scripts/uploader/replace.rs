use biliup::uploader::{bilibili::BiliBili, credential};
use biliup::{
    client::StatelessClient,
    uploader::{VideoFile, line::Probe},
};
mod amend;
use amend::{Args, Review};
use futures::StreamExt;
use rusqlite::OptionalExtension;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};
use std::{io::Write, os::unix::fs::MetadataExt};
#[path = "../domain/handle.rs"]
mod file_io;
#[path = "../domain/mod.rs"]
mod rules;
mod domain {
    pub use super::rules::{
        boundary, codec, cookies, editing::*, edition, fields, files, journal, raw,
    };
}
#[path = "../domain/observe.rs"]
mod observe;
use rules::{
    editing::{self, CoverAction},
    fields,
};
#[path = "../integrity.rs"]
mod integrity;
#[allow(dead_code)]
#[path = "../login.rs"]
mod login;
#[path = "../replacement.rs"]
mod replacement;
use replacement::cover as cover_id;
type Res<T> = Result<T, Box<dyn std::error::Error>>;

// The uploader needs the original object for the platform request.
fn episode<'a>(page: &'a Value, target: &str, bv: &str, aid: u64) -> Res<&'a Value> {
    let invalid = "公开合集、小节或单集身份不一致";
    let (season, section) = domain::edition::target(target.as_bytes()).ok_or(invalid)?;
    let sections = page["ugc_season"]["sections"].as_array().ok_or(invalid)?;
    let mut entries = Vec::new();
    let mut keys = Vec::new();
    for s in sections {
        for e in s["episodes"].as_array().into_iter().flatten() {
            keys.push(fields::Episode {
                section: s["id"].as_u64(),
                bv: e["bvid"].as_str(),
                aid: e["aid"].as_u64(),
            });
            entries.push(e);
        }
    }
    let i = fields::episode(&keys, page["season_id"].as_u64(), season, section, bv, aid)
        .ok_or(invalid)?;
    Ok(entries.get(i).copied().ok_or(invalid)?)
}
fn checked_file(db: &rusqlite::Connection, task: &str, name: &str) -> Res<(PathBuf, String)> {
    if !editing::task_name(task.as_bytes()) {
        return Err("预览任务名异常".into());
    }
    let path = format!(".tmp/preview-{task}-{name}");
    let m = fs::symlink_metadata(&path)?;
    let ns = |s: i64, n: i64| s as i128 * 1_000_000_000 + n as i128;
    let identity = format!(
        "{}:{}:{}:{}:{}",
        m.dev(),
        m.ino(),
        m.len(),
        ns(m.mtime(), m.mtime_nsec()),
        ns(m.ctime(), m.ctime_nsec())
    );
    if !m.is_file()
        || m.nlink() != 1
        || !db
            .prepare("select 1 from review_files where path=? and task=? and identity=?")?
            .exists(rusqlite::params![path, task, identity])?
    {
        return Err("预览文件未登记或已改变".into());
    }
    let path = PathBuf::from(path);
    let digest = integrity::digest(&path)?;
    Ok((path, digest))
}
fn object(v: &Value) -> amend::Object<'_, Value> {
    amend::Object {
        fields: observe::fields(v),
        values: v
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.as_str(), v))
            .collect(),
    }
}
fn checked_pair(
    db: &rusqlite::Connection,
    bv: &str,
    task: &str,
    video: &str,
    cover: &str,
) -> Res<Review> {
    let rules: Option<String> = db
        .query_row(
            "SELECT r.rules FROM review_clips r JOIN posts p USING(member_id,live_id,clip_id)
         JOIN review_origins o ON o.task=r.task AND o.clip_id=r.clip_id AND o.version=p.version
         JOIN render_versions v ON v.version=p.version AND v.clip_id=r.clip_id
         JOIN candidates c ON c.clip_id=p.clip_id AND c.member_id=p.member_id AND c.live_id=p.live_id
         JOIN batch_jobs j ON j.member_id=c.member_id AND j.live_id=c.live_id AND j.batch=c.batch
         WHERE p.bvid=? AND r.task=? AND r.video_digest=? AND r.cover_digest=?
           AND o.study=0 AND o.video_digest=r.video_digest AND c.state='posted'
           AND c.batch=o.batch AND c.position=o.position AND c.signature=o.signature
           AND j.closed=0 AND j.revision=o.revision AND p.state='public' AND p.public_ok=1 AND p.error IS NULL",
            rusqlite::params![bv, task, video, cover],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(rules) = rules {
        if rules == integrity::hash(biliup::titles::PREVIEW_RULES.as_bytes()) {
            return Ok(Review::Pair);
        }
        if rules == integrity::hash(biliup::titles::video_only_rules().as_bytes()) {
            return Ok(Review::VideoOnly);
        }
    }
    Err("请用当前字幕、叠化及标题规则重新预览原稿对应的候选并复核".into())
}
fn edit_plan(d: &Value, args: &Args, review: &Review) -> Res<(Value, CoverAction)> {
    let detail = object(d);
    let roots = amend::roots(&detail).ok_or("缺少原稿或分 P")?;
    let a = roots.archive;
    let archive = object(a);
    let header = amend::header(&archive);
    let source = amend::Source {
        original_title: header.title.and_then(Value::as_str),
        tags: header.tags.and_then(Value::as_str),
        has_cover: header.cover.is_some_and(|v| !cover_id(v).trim().is_empty()),
        archive,
        detail,
        reply: roots.reply.map(observe::fields).unwrap_or_default(),
        part: roots.videos[0]["title"]
            .as_str()
            .map(biliup::titles::screen),
    };
    let text = args.selected(source.original_title).ok_or("无标题")?;
    let title = biliup::titles::screen(text);
    let (request, action) = amend::prepare(&source, args, title, *review)?;
    let body = serde_json::to_value(request)?;
    if !protected(&body, a, args.video_only, action) {
        return Err("换片请求修改了受保护的字段".into());
    }
    Ok((body, action))
}
fn protected(body: &Value, a: &Value, video_only: bool, action: CoverAction) -> bool {
    rules::fields::protected(
        &observe::fields(a),
        &observe::fields(body),
        video_only,
        action,
    )
}
// Share the project locks with preview cleanup, binding changes and upgrades.
fn edit_locks() -> Res<(fs::File, fs::File)> {
    for dir in [".tmp", "data"] {
        if !fs::symlink_metadata(dir)?.is_dir() {
            return Err("工作区目录异常".into());
        }
    }
    let lock = |path: &str| -> Res<fs::File> {
        let m = fs::symlink_metadata(path)?;
        if !m.is_file() || m.nlink() != 1 {
            return Err("锁文件异常".into());
        }
        Ok(fs::File::options().append(true).open(path)?)
    };
    let install = lock(".tmp/install.lock")?;
    install
        .try_lock_shared()
        .map_err(|_| "正在升级，请稍后核实")?;
    if std::path::Path::new(".tmp/rollback").try_exists()? {
        return Err("安装中断，先恢复升级".into());
    }
    let workflow = lock("data/workflow.lock")?;
    workflow
        .try_lock()
        .map_err(|_| "另有任务正在进行，先核对其结果")?;
    Ok((install, workflow))
}
async fn read(b: &BiliBili, aid: u64) -> Res<Value> {
    let r = b.archive(aid).await.map_err(|_| "读取失败或响应异常")?;
    if r["code"] != 0 {
        return Err(format!("读取失败 {}", r["code"]).into());
    }
    Ok(r["data"].clone())
}
fn original_hash(db: &rusqlite::Connection, bv: &str) -> Res<String> {
    let seal: String = db.query_row(
        "SELECT s.snapshot FROM posts p JOIN review_seals s USING(version,uid)
        WHERE p.bvid=? AND json_extract(s.snapshot,'$.version')=p.version
        AND json_extract(s.snapshot,'$.clip_id')=p.clip_id",
        [bv],
        |row| row.get(0),
    )?;
    let v: Value = serde_json::from_str(&seal)?;
    Ok(v["files"]["视频.mp4"]
        .as_str()
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        })
        .ok_or("缺少初投视频摘要，请先核对原稿")?
        .to_owned())
}

fn reserve_edit(
    db: &rusqlite::Connection,
    bv: &str,
    uid: &str,
    aid: u64,
    data: &[u8],
    receipt: &std::path::Path,
) -> Res<()> {
    let tx = db.unchecked_transaction()?;
    if tx.execute(
        "UPDATE posts SET public_ok=0 WHERE bvid=? AND uid=? AND aid=? AND state='public'
          AND public_ok=1 AND error IS NULL AND EXISTS(SELECT 1 FROM member_accounts m
          WHERE m.member_id=posts.member_id AND m.uid=posts.uid)",
        rusqlite::params![bv, uid, aid.to_string()],
    )? != 1
    {
        return Err("稿件身份或核验状态变化，停止编辑".into());
    }
    tx.execute(
        "INSERT INTO edit_checks VALUES(?,?,0)",
        rusqlite::params![bv, integrity::hash(data)],
    )?;
    // A failed precondition or a conflicting reservation must not leave an
    // apparently attempted edit. Persist the evidence before sending anything.
    let mut out = fs::File::create_new(receipt)?;
    out.write_all(data)?;
    out.sync_all()?;
    fs::File::open(receipt.parent().ok_or("回执目录缺失")?)?.sync_all()?;
    tx.commit()?;
    Ok(())
}

async fn current_page(b: &BiliBili, a: &Value, old: u64) -> Res<Value> {
    let bv = a["bvid"].as_str().ok_or("稿件缺少BV")?;
    let view = b
        .public_page(bv)
        .await
        .map_err(|_| "公开页读取失败或响应异常")?;
    let v = &view["data"];
    if view["code"] != 0
        || v["state"] != 0
        || v["bvid"] != bv
        || v["owner"]["mid"] != a["mid"]
        || v["aid"] != a["aid"]
        || v["cid"] != old
        || v["title"] != a["title"]
        || v["pages"].as_array().map(Vec::len) != Some(1)
        || v["pages"][0]["cid"] != old
        || cover_id(&v["pic"]) != cover_id(&a["cover"])
    {
        return Err("原稿公开页与创作中心不一致".into());
    }
    Ok(view["data"].clone())
}

#[tokio::main]
async fn main() -> Res<()> {
    let args = Args::try_parse_from(std::env::args_os()).unwrap_or_else(|error| error.exit());
    if args.title.as_deref().is_some_and(biliup::titles::forbidden) {
        return Err(biliup::titles::MESSAGE.into());
    }
    let _locks = (args.task.is_some() || args.sync_episode.is_some())
        .then(edit_locks)
        .transpose()?;
    let file = "data/recordings.sqlite3";
    let m = fs::symlink_metadata(file)?;
    if !m.is_file() || m.nlink() != 1 {
        return Err("登记库路径异常".into());
    }
    let db = rusqlite::Connection::open_with_flags(
        file,
        if args.confirm.is_some() {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE
        } else {
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY
        },
    )?;
    let (uid,aid):(String,u64)=db.query_one("select p.uid,cast(p.aid as integer) from posts p join member_accounts m on m.member_id=p.member_id and m.uid=p.uid where p.bvid=? and p.state='public'",[&args.bv],|r| Ok((r.get(0)?,r.get(1)?)))?;
    if uid.parse::<u64>()?.to_string() != uid {
        return Err("账号异常".into());
    }
    let path = PathBuf::from(std::env::var("HOME")?).join(format!(".config/IdolCut/{uid}.json"));
    let data = login::decode(&file_io::read(&path, u64::MAX)?).ok_or("登录字段缺失、重复或无效")?;
    if login::identity(&data).map(|v| v.0) != Some(uid.as_str()) {
        return Err("账号不符".into());
    }
    let b =
        credential::bilibili_from_info(serde_json::from_value(data).map_err(|_| "登录无效")?, None)
            .map_err(|_| "登录异常")?
            .verify(uid.as_bytes())
            .await
            .map_err(|_| "换稿账号身份未确认")?;
    let d = read(&b, aid).await?;
    let a = &d["archive"];
    if a["aid"] != aid || a["mid"] != uid.parse::<u64>()? || a["bvid"] != args.bv {
        return Err("稿件身份不符".into());
    }
    let part = &d["videos"][0];
    let old = part["cid"].as_u64().ok_or("原分 P 不存在")?;
    let mut info = json!({"uid":uid,"aid":aid,"bv":args.bv,"title":a["title"],"cid":old,"cover":cover_id(&a["cover"]),"in_season":d["in_season"],"parts":d["videos"].as_array().map(Vec::len),"tid":a["tid"],"human":a["human_type2"]["id"],"ai":a["creation_statement"]["id"]});
    println!(
        "{}",
        json!({"creator":info,"state":a["state_desc"],"part":part["status_desc"]})
    );
    if args.task.is_none() && args.sync_episode.is_none() {
        return Ok(());
    }
    let target: Option<String> =
        db.query_row("select target from posts where bvid=?", [&args.bv], |r| {
            r.get(0)
        })?;
    if d["in_season"] != target.is_some()
        || a["state"] != 0
        || replacement::moderation(a) != rules::boundary::Moderation::Public
        || d["videos"].as_array().map(Vec::len) != Some(1)
    {
        return Err("原稿尚未公开或合集登记不符".into());
    }
    let last = replacement::latest(
        &db,
        std::path::Path::new("data"),
        &args.bv,
        &uid,
        aid,
        false,
    )?;
    if let Some(r) = &last
        && (r["new_cid"] != old
            || r["edit"]["title"] != a["title"]
            || cover_id(&r["new_cover"]) != cover_id(&a["cover"]))
    {
        return Err("最新换片与创作中心不一致，请先对账".into());
    }
    let page = current_page(&b, a, old).await?;
    info["target"] = json!(target);
    if let Some(t) = &target {
        let ep = episode(&page, t, &args.bv, aid)?;
        let id = ep["id"].as_u64().unwrap_or(0);
        if let Some(r) = &last {
            let link: Option<String> = db
                .query_row(
                    "SELECT episode_id FROM edit_bindings WHERE bvid=? AND cid=? AND target=?",
                    rusqlite::params![args.bv, old.to_string(), t],
                    |row| row.get(0),
                )
                .optional()?;
            if !editing::edit_destination(
                !r["target"].is_null(),
                true,
                r.get("target").is_none_or(|v| v == t),
                link.is_some(),
            ) || !rules::boundary::episode_verified(
                link.map(|s| s.parse::<u64>())
                    .transpose()?
                    .or_else(|| r["episode_id"].as_u64()),
                id,
                false,
            ) {
                return Err("合集与最近换片记录不符".into());
            }
        }
        if !editing::episode_identity(args.sync_episode, id) || ep["cid"] != old {
            return Err("原合集单集身份或分 P 不符".into());
        }
        if args.sync_episode.is_some() {
            if a["title"].as_str() != args.title.as_deref() {
                return Err("必须与已公开稿件同名".into());
            }
            if ep["title"] == a["title"] {
                println!("已同步");
                return Ok(());
            }
            let (season, section) = t.split_once('/').ok_or("未登记合集")?;
            let body = json!({"id":id,"title":a["title"],"aid":aid,"cid":old,
                "seasonId":season.parse::<u64>()?,"sectionId":section.parse::<u64>()?});
            let r = b
                .confirm()
                .await
                .map_err(|_| "目录更新前账号身份未确认")?
                .sync_episode_title(&body)
                .await
                .map_err(|_| "请核对目录")?;
            println!("目录更新返回码 {}", r["code"]);
            if r["code"] != 0 {
                return Err("目录同步未确认".into());
            }
            return Ok(());
        }
        if args.video_only && ep["title"] != a["title"] {
            return Err("仅换视频前须核对原稿与合集单集标题".into());
        }
        info["episode_id"] = json!(id);
    } else if args.sync_episode.is_some()
        || page["season_id"].as_u64().is_some_and(|s| s != 0)
        || last.as_ref().is_some_and(|r| !r["target"].is_null())
    {
        return Err("合集登记不符".into());
    }
    let Some(task) = args.task.as_deref() else {
        return Ok(());
    };
    let files = || -> Res<_> {
        Ok((
            checked_file(&db, task, "视频.mp4")?,
            checked_file(&db, task, "封面.jpg")?,
        ))
    };
    let pair = files()?;
    let ((video, vhash), (cover, chash)) = &pair;
    let review = checked_pair(&db, &args.bv, task, vhash, chash)?;
    let (mut body, action) = edit_plan(&d, &args, &review)?;
    let check_title = |request: &Value| -> Res<()> {
        if action != CoverAction::Keep {
            let title:String=db.query_one(
                "SELECT title FROM review_titles WHERE task=? AND video_digest=? AND cover_digest=?",
                rusqlite::params![task,vhash,chash],|r|r.get(0))?;
            if biliup::titles::argument(&title).is_none()
                || !rules::headline::matches(&observe::fields(request), title.as_bytes())
            {
                return Err("换稿标题与所复核的封面主标题不符".into());
            }
        }
        Ok(())
    };
    check_title(&body)?;
    let prior = match &last {
        Some(r) => Some((
            r["new_cid"].as_u64().ok_or("缺少上次换片 CID")?,
            r["video_hash"]
                .as_str()
                .ok_or("缺少上次视频摘要")?
                .as_bytes(),
            r.verified,
        )),
        None => None,
    };
    let original = if args.video_only && prior.is_none() {
        original_hash(&db, &args.bv)?
    } else {
        String::new()
    };
    if !rules::journal::ready(
        old,
        prior,
        original.as_bytes(),
        vhash.as_bytes(),
        args.video_only,
    ) {
        return Err(
            "最近换片未核验、与当前稿件不符或已是同一视频，请用 audit BV号 核对，不重复上传".into(),
        );
    }
    if action == CoverAction::Keep {
        info["video_only"] = json!(true);
    }
    info["edit"] = body.clone();
    info["video_hash"] = json!(vhash);
    info["cover_hash"] = json!(chash);
    let hash = integrity::hash(&serde_json::to_vec(&info)?);
    println!(
        "{}",
        json!({"title":body["title"],"video":vhash,"cover":if action == CoverAction::Keep {cover_id(&body["cover"])} else {chash.as_str()},"video_only":args.video_only,"target":target,"episode_id":info["episode_id"],"plan":hash})
    );
    let Some(confirm) = args.confirm.as_deref() else {
        return Ok(());
    };
    if confirm != hash {
        return Err("方案变化".into());
    }
    let receipt = format!("data/replace-{}-{old}-{hash}.json", args.bv);
    if std::path::Path::new(&receipt).try_exists()?
        || std::path::Path::new(&receipt)
            .with_extension("status")
            .try_exists()?
    {
        return Err("已尝试换片，先核验回执".into());
    }
    let client = StatelessClient::default();
    let line = Probe::probe(&client.client).await.unwrap_or_default();
    let parcel = line
        .pre_upload(&b, VideoFile::new(video)?)
        .await
        .map_err(|_| "预上传失败")?;
    let cid = parcel.upload_cid();
    if cid == 0 || cid == old {
        return Err("新分 P 编号异常".into());
    }
    let uploaded = parcel
        .upload(client, 3, |stream| {
            stream.map(|chunk| {
                let data = chunk?;
                let len = data.len();
                Ok((data, len))
            })
        })
        .await
        .map_err(|_| "视频上传失败")?;
    if files()? != pair || checked_pair(&db, &args.bv, task, vhash, chash)? != review {
        return Err("文件改变".into());
    }
    if action == CoverAction::Upload {
        let bytes = fs::read(cover)?;
        if integrity::hash(&bytes) != *chash {
            return Err("封面改变".into());
        }
        body["cover"] = json!(b.cover_up(&bytes).await.map_err(|_| "封面上传失败")?);
    }
    check_title(&body)?;
    let part_title = if args.video_only {
        &part["title"]
    } else {
        &body["title"]
    };
    body["videos"] =
        json!([{"cid":cid,"filename":uploaded.filename,"title":part_title,"desc":part["desc"]}]);
    if !args.video_only
        && !rules::headline::request(
            &observe::fields(&body),
            &observe::fields(&body["videos"][0]),
            body["title"].as_str().ok_or("缺少标题")?.as_bytes(),
        )
    {
        return Err("换稿请求与封面标题不一致".into());
    }
    if !protected(&body, a, args.video_only, action) {
        return Err("换片请求与原稿不符".into());
    }
    let latest = read(&b, aid).await?;
    if latest["archive"] != *a
        || latest["videos"][0]["cid"] != old
        || latest["videos"][0]["title"] != part["title"]
        || latest["videos"][0]["desc"] != part["desc"]
        || latest["in_season"] != d["in_season"]
        || edit_plan(&latest, &args, &review)?.0 != info["edit"]
    {
        return Err("原稿已变化".into());
    }
    let refreshed = current_page(&b, a, old).await?;
    if let Some(t) = &target {
        let ep = episode(&refreshed, t, &args.bv, aid)?;
        if ep["id"] != info["episode_id"]
            || ep["cid"] != old
            || ep["title"] != episode(&page, t, &args.bv, aid)?["title"]
        {
            return Err("上传期间合集单集变化".into());
        }
    } else if refreshed["season_id"] != page["season_id"] {
        return Err("上传期间合集变化".into());
    }
    let prior = replacement::latest(
        &db,
        std::path::Path::new("data"),
        &args.bv,
        &uid,
        aid,
        false,
    )?;
    if !rules::journal::unchanged(
        last.as_ref().map(|r| r.stamp.as_bytes()),
        prior.as_ref().map(|r| (r.stamp.as_bytes(), r.verified)),
    ) {
        return Err("上传期间换片回执或核验状态变化".into());
    }
    info["new_cid"] = json!(cid);
    info["uploaded"] = body["videos"][0].clone();
    info["new_cover"] = json!(cover_id(&body["cover"]));
    let raw = format!("{info}\n");
    let submission = b.confirm().await.map_err(|_| "换片提交前账号身份未确认")?;
    reserve_edit(
        &db,
        &args.bv,
        &uid,
        aid,
        raw.as_bytes(),
        std::path::Path::new(&receipt),
    )?;
    println!("{}", json!({"new_cid":cid,"new_cover":info["new_cover"]}));
    let r = submission
        .edit_single(&body)
        .await
        .map_err(|_| "换片响应不明，请回查")?;
    println!("换片返回码 {}", r["code"]);
    let mut status = fs::File::create_new(std::path::Path::new(&receipt).with_extension("status"))?;
    writeln!(status, "{}", r["code"])?;
    status.sync_all()?;
    if r["code"] != 0 {
        let message = r["message"].as_str().unwrap_or("");
        if message
            .chars()
            .all(|c| matches!(c, '一'..='龥' | '，' | '。' | '！' | ' '))
        {
            eprintln!("{message}")
        }
        return Err("平台未确认换片".into());
    }
    println!("已受理 {}", args.bv);
    Ok(())
}

#[test]
fn initial_digest_and_reservation_are_bound_to_the_current_public_post() -> Res<()> {
    let dir = std::env::temp_dir().join(format!(
        "edit-{}-{}",
        std::process::id(),
        rand::random::<u64>()
    ));
    fs::create_dir(&dir)?;
    let ledger = dir.join("fixture.sqlite3");
    let db = rusqlite::Connection::open(&ledger)?;
    db.execute_batch(
        "CREATE TABLE posts(member_id,clip_id,bvid,version,uid,aid,state,public_ok,error);
        CREATE TABLE member_accounts(member_id,uid);
        CREATE TABLE edit_checks(bvid,receipt,verified,PRIMARY KEY(bvid,receipt));
        CREATE TABLE review_seals(version,uid,snapshot);
        INSERT INTO posts VALUES(7,'a','bv','v','11','21','public',1,NULL);
        INSERT INTO member_accounts VALUES(7,'11');",
    )?;
    let sealed = integrity::hash(b"original");
    let snapshot = json!({"clip_id":"a","version":"v","files":{"视频.mp4":sealed}});
    db.execute(
        "INSERT INTO review_seals VALUES('v','11',?)",
        [snapshot.to_string()],
    )?;
    assert_eq!(original_hash(&db, "bv")?, sealed);
    for field in ["clip_id='b'", "version='v2'", "uid='12'"] {
        let tx = db.unchecked_transaction()?;
        tx.execute(&format!("UPDATE posts SET {field}"), [])?;
        assert!(original_hash(&tx, "bv").is_err());
    }
    let file = dir.join("test.json");
    let reserve = |uid: &str| reserve_edit(&db, "bv", uid, 21, b"test", &file);
    assert!(reserve("12").is_err() && !file.exists());
    fs::write(&file, b"prior")?;
    assert!(reserve("11").is_err());
    assert_eq!(fs::read(&file)?, b"prior");
    assert_eq!(
        db.query_row("SELECT public_ok FROM posts", [], |r| r.get::<_, i64>(0))?,
        1
    );
    fs::remove_file(&file)?;
    // Separate connections and receipt paths. Only the database can exclude
    // the losing writer here, even if neither sees an existing file.
    let barrier = std::sync::Barrier::new(2);
    let other = dir.join("other.json");
    let second = rusqlite::Connection::open(&ledger)?;
    let race = |writer: &rusqlite::Connection, path: &std::path::Path, bytes: &[u8]| {
        barrier.wait();
        reserve_edit(writer, "bv", "11", 21, bytes, path).is_ok()
    };
    let (left, right) = std::thread::scope(|s| {
        let path = &other;
        let competing = s.spawn(move || race(&second, path, b"other"));
        (race(&db, &file, b"test"), competing.join().unwrap())
    });
    assert_ne!(left, right);
    assert_eq!((file.exists(), other.exists()), (left, right));
    let (winner, bytes): (_, &[u8]) = if left {
        (&file, b"test")
    } else {
        (&other, b"other")
    };
    assert_eq!(fs::read(winner)?, bytes);
    assert_eq!(
        db.query_row("SELECT public_ok FROM posts", [], |r| r.get::<_, i64>(0))?,
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT receipt FROM edit_checks WHERE verified=0",
            [],
            |r| r.get::<_, String>(0)
        )?,
        integrity::hash(bytes)
    );
    fs::remove_file(winner)?;
    assert!(reserve("11").is_err() && !file.exists());
    drop(db);
    fs::remove_file(ledger)?;
    fs::remove_dir(dir)?;
    Ok(())
}

#[test]
fn only_reviewed_pair_from_same_clip_and_rules() -> Res<()> {
    let db = rusqlite::Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE posts(member_id,live_id,clip_id,bvid,version,state,public_ok,error);
        CREATE TABLE review_clips(task,member_id,live_id,clip_id,rules,video_digest,cover_digest);
        CREATE TABLE review_origins(task,clip_id,batch,version,study,video_digest,position,signature,revision);
        CREATE TABLE candidates(clip_id,member_id,live_id,state,batch,position,signature);
        CREATE TABLE batch_jobs(batch,member_id,live_id,closed,revision);
        CREATE TABLE render_versions(version,clip_id);
        INSERT INTO render_versions VALUES('original','a');
        INSERT INTO candidates VALUES('a',7,'1','posted','B',1,'signed');
        INSERT INTO batch_jobs VALUES('B',7,'1',0,2);
        INSERT INTO review_origins VALUES('test','a','B','original',0,'v',1,'signed',2);
        INSERT INTO posts VALUES(7,'1','a','first','original','public',1,NULL), (7,'1','b','second','other','public',1,NULL);",
    )?;
    db.execute(
        "INSERT INTO review_clips VALUES('test',7,'1','a',?,'v','c')",
        [integrity::hash(biliup::titles::PREVIEW_RULES.as_bytes())],
    )?;
    assert_eq!(checked_pair(&db, "first", "test", "v", "c")?, Review::Pair);
    for field in [
        "signature='changed'",
        "revision=1",
        "version='other'",
        "study=1",
        "position=2",
        "batch='other'",
    ] {
        let tx = db.unchecked_transaction()?;
        tx.execute(&format!("UPDATE review_origins SET {field}"), [])?;
        assert!(checked_pair(&tx, "first", "test", "v", "c").is_err());
    }
    assert!(checked_pair(&db, "second", "test", "v", "c").is_err());
    assert!(checked_pair(&db, "first", "test", "v", "old").is_err());
    db.execute(
        "UPDATE review_clips SET rules=?",
        [integrity::hash(
            biliup::titles::video_only_rules().as_bytes(),
        )],
    )?;
    assert_eq!(
        checked_pair(&db, "first", "test", "v", "c")?,
        Review::VideoOnly
    );
    assert!(checked_pair(&db, "second", "test", "v", "c").is_err());
    assert!(checked_pair(&db, "first", "test", "changed", "c").is_err());
    db.execute_batch("UPDATE review_clips SET rules='legacy'")?;
    assert!(checked_pair(&db, "first", "test", "v", "c").is_err());
    Ok(())
}
