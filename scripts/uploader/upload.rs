// Web submissions via the bundled biliup v1.3.8 modules.
use biliup::client::StatelessClient;
use biliup::uploader::{VideoFile, bilibili::Studio, credential, line::Probe};
use clap::Parser;
use domain::delivery;
use futures::StreamExt;
use std::path::PathBuf;
#[path = "../domain/mod.rs"]
mod domain;
#[path = "../domain/handle.rs"]
mod file_io;
#[path = "../integrity.rs"]
mod integrity;
#[path = "../login.rs"]
mod login_data;
#[path = "../domain/observe.rs"]
mod observe;
#[path = "../domain/ticket.rs"]
mod ticket;
struct Claim {
    info: credential::LoginInfo,
    owner: Vec<u8>,
}
type ClaimedLogin = Result<Claim, Box<dyn std::error::Error>>;

struct Worker<const STAGE: i64> {
    db: rusqlite::Connection,
    attempt: String,
}
impl<const STAGE: i64> Worker<STAGE> {
    fn checkpoint<const NEXT: i64>(
        self,
        bv: Option<&str>,
        aid: Option<&str>,
    ) -> Result<Worker<NEXT>, Box<dyn std::error::Error>> {
        let tx = self.db.unchecked_transaction()?;
        ticket::advance(&tx, &self.attempt, STAGE, NEXT, bv, aid)?;
        tx.commit()?;
        Ok(Worker {
            db: self.db,
            attempt: self.attempt,
        })
    }
}
fn failure(code: &'static str) -> Box<dyn std::error::Error> {
    eprintln!("IDOLCUT_FAILURE={code}");
    code.into()
}
fn claim_permit(
    args: &Upload,
) -> Result<(Claim, Worker<{ delivery::CLAIMED }>), Box<dyn std::error::Error>> {
    use rusqlite::Connection;
    let attempt =
        std::env::var("IDOLCUT_ATTEMPT").map_err(|_| "仅允许从项目已锁定的发布入口提交")?;
    let exe = std::env::current_exe()?;
    let root = exe.parent().and_then(|p| p.parent()).ok_or("缺少项目")?;
    let work = std::env::current_dir()?;
    let dbpath = root.join("data/recordings.sqlite3");
    if work.parent() != Some(root.join(".tmp").as_path())
        || dbpath.canonicalize()? != dbpath
        || args.video != work.join("视频.mp4")
        || std::path::Path::new(&args.studio.cover) != work.join("封面.jpg")
    {
        return Err("未在受控投稿目录".into());
    }
    let db = Connection::open_with_flags(dbpath, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let raw_args: Vec<_> = std::env::args().skip(1).collect();
    let login = consume(&db, &attempt, args, &raw_args)?;
    Ok((login, Worker { db, attempt }))
}
fn consume(
    db: &rusqlite::Connection,
    attempt: &str,
    args: &Upload,
    raw_args: &[String],
) -> ClaimedLogin {
    let tx = db.unchecked_transaction()?;
    let query = domain::sql::claim(attempt);
    let [seal, hash, user, member_key, live_key, version_key, binding] =
        domain::sql::claim_columns();
    let (raw, expected, uid, member, live, version, epoch): (
        String,
        String,
        String,
        i64,
        String,
        String,
        i64,
    ) = tx.query_one(query.sql, ticket::params(query.args), |r| {
        Ok((
            r.get(seal)?,
            r.get(hash)?,
            r.get(user)?,
            r.get(member_key)?,
            r.get(live_key)?,
            r.get(version_key)?,
            r.get(binding)?,
        ))
    })?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let flags = raw_args
        .get(3..raw_args.len().saturating_sub(1))
        .ok_or("缺少参数")?;
    let title = biliup::titles::argument(&args.studio.title).ok_or("无效投稿标题")?;
    if [
        "title_format",
        "headline",
        "title_prefix",
        "watch",
        "season_delay",
    ]
    .iter()
    .any(|k| v.get(*k).is_some())
    {
        if !v["watch"].is_object()
            || !domain::headline::locked(
                v["title_format"].as_i64(),
                v["title_prefix"].as_str().ok_or("缺少已审前缀")?,
                v["headline"].as_str().ok_or("缺少已审封面标题")?,
                &args.studio.title,
            )
        {
            return Err("封面正文或原有前缀不符".into());
        }
        let target = v["target"].as_str().ok_or("缺少原去向")?;
        if matches!(target, "standalone" | "awaiting-season") {
            if v.get("season_delay").is_some() {
                return Err("单投与入集计时冲突".into());
            }
        } else if !domain::season::timed(&observe::fields(&v), target.as_bytes()) {
            return Err("入集目标或回查时间不符".into());
        }
    }
    if !domain::headline::claim(
        &observe::fields(&v),
        args.studio.title.as_bytes(),
        flags.first().ok_or("缺少标题参数")?,
        v["args"][0].as_str().ok_or("缺少封存标题参数")?,
        &title,
    ) {
        return Err("封存、参数与投稿标题不符".into());
    }
    let path = args.user_cookie.as_ref().ok_or("缺少登录文件")?;
    let bytes = file_io::read(path, u64::MAX)?;
    let data = login_data::decode(&bytes).ok_or("登录字段缺失、重复或无效")?;
    let (owner, _) = login_data::identity(&data).ok_or("登录字段无效")?;
    let snapshot = ticket::read(&tx, member, &live, &version)?;
    let (next, owner) = domain::session::claim(
        snapshot.state,
        &observe::fields(&v),
        &observe::fields(&v["files"]),
        domain::protocol::Upload {
            member,
            live: live.as_bytes(),
            version: version.as_bytes(),
            epoch,
            owner: uid.as_bytes(),
            session: owner.as_bytes(),
            submit: args.submit,
            login_flag: &raw_args[0],
            submit_flag: &raw_args[2],
            approved: expected.as_bytes(),
            request: login_data::request(flags, &integrity::hash(&bytes)).as_bytes(),
            video: integrity::digest(&args.video)?.as_bytes(),
            cover: integrity::digest(PathBuf::from(&args.studio.cover).as_path())?.as_bytes(),
        },
    )
    .ok_or("复核参数或文件不符")?;
    let verified: credential::LoginInfo = serde_json::from_value(data)?;
    snapshot.apply(next, ticket::Change::Consume { attempt })?;
    ticket::advance(
        &tx,
        attempt,
        delivery::ISSUED,
        delivery::CLAIMED,
        None,
        None,
    )?;
    tx.commit()?;
    Ok(Claim {
        info: verified,
        owner,
    })
}

#[derive(Parser)]
struct Upload {
    #[arg(long)]
    user_cookie: Option<PathBuf>,
    #[arg(long, requires = "user_cookie")]
    submit: bool,
    #[command(flatten)]
    studio: Studio,
    video: PathBuf,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsStr::new("--posting-contract")])
    {
        println!("{}", delivery::POSTING_CONTRACT);
        return Ok(());
    }
    if std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsStr::new("--permit-version")])
    {
        println!("{}", delivery::PROBE);
        return Ok(());
    }
    let args = Upload::try_parse().map_err(|_| failure("invalid_request"))?;
    let mut args = args;
    let studio = &mut args.studio;
    if studio.is_only_self != Some(0)
        || studio.extra_fields.as_ref().is_some_and(|fields| {
            fields.contains_key("is_only_self") || fields.contains_key("only_self")
        })
    {
        return Err("仅支持公开投稿，不支持「仅自己可见」或通过附加字段设置可见性".into());
    }
    let body = serde_json::to_value(&studio)?;
    if biliup::titles::argument(&studio.title).is_none() {
        return Err("标题缺失、非法、过长或含 K-pop 人名".into());
    }
    if studio
        .extra_fields
        .as_ref()
        .is_some_and(|m| m.contains_key("title") || m.contains_key("videos"))
    {
        return Err("禁止用附加字段覆盖标题或分 P 并绕过 K-pop 人名检查".into());
    }
    if body.get("tid_v2").is_some()
        || body.get("human2_type").is_some()
        || studio.tid != 137
        || body["tid"] != 137
        || body["human_type2"] != 1002
    {
        return Err("娱乐投稿需要 tid=137 和 human_type2=1002".into());
    }
    // Preview uses the same serializer as submit_by_web, without opening credentials.
    if !args.submit {
        println!("{body}");
        return Ok(());
    };
    if !studio.tag.split(',').any(|t| t.trim() == "AI剪辑")
        || !matches!(body["creation_statement"]["id"].as_i64(), Some(1 | -1))
    {
        return Err("标签或声明未确认".into());
    }
    let (login, worker) = claim_permit(&args).map_err(|_| failure("permit_rejected"))?;
    let mut studio = args.studio;
    let cover = file_io::read(std::path::Path::new(&studio.cover), u64::MAX)
        .map_err(|_| failure("media_unreadable"))?;
    let file = VideoFile::new(&args.video).map_err(|_| failure("media_unreadable"))?;
    let bili = credential::bilibili_from_info(login.info, None)
        .map_err(|_| failure("login_invalid"))?
        .verify(&login.owner)
        .await
        .map_err(|_| failure("identity_before_upload"))?;
    let worker = worker
        .checkpoint::<{ delivery::UPLOADING }>(None, None)
        .map_err(|_| failure("stage_conflict"))?;
    studio.cover = bili
        .cover_up(&cover)
        .await
        .map_err(|_| failure("cover_upload_failed"))?;
    let client = StatelessClient::default();
    let line = Probe::probe(&client.client).await.unwrap_or_default();
    let parcel = line
        .pre_upload(&bili, file)
        .await
        .map_err(|_| failure("preupload_failed"))?;
    let mut video = parcel
        .upload(client, 3, |stream| {
            stream.map(|chunk| {
                let data = chunk?;
                let len = data.len();
                Ok((data, len))
            })
        })
        .await
        .map_err(|_| failure("video_upload_failed"))?;
    video.title = Some(studio.title.clone());
    studio.videos = vec![video];
    let worker = worker
        .checkpoint::<{ delivery::UPLOADED }>(None, None)
        .map_err(|_| failure("stage_conflict"))?;
    let confirmed = bili
        .confirm()
        .await
        .map_err(|_| failure("identity_before_submit"))?;
    worker.submit(confirmed, &studio).await
}
impl Worker<{ delivery::UPLOADED }> {
    // Both capabilities are consumed exactly once. A failed commit returns
    // before the only request capable of creating a new archive.
    async fn submit(
        self,
        confirmed: credential::Submission,
        studio: &Studio,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let worker = self
            .checkpoint::<{ delivery::SENDING }>(None, None)
            .map_err(|_| failure("stage_conflict"))?;
        let response = confirmed
            .submit_by_web(studio)
            .await
            .map_err(|_| failure("submission_unconfirmed"))?;
        let data = response.data.ok_or_else(|| failure("receipt_incomplete"))?;
        let bv = data["bvid"]
            .as_str()
            .filter(|b| {
                b.len() == 12 && b.starts_with("BV") && b.bytes().all(|c| c.is_ascii_alphanumeric())
            })
            .ok_or_else(|| failure("receipt_incomplete"))?;
        let aid = data["aid"]
            .as_u64()
            .map(|n| n.to_string())
            .or_else(|| data["aid"].as_str().map(str::to_owned))
            .filter(|a| domain::identifier(a.as_bytes()));
        let stored = worker.checkpoint::<{ delivery::ACCEPTED }>(Some(bv), aid.as_deref());
        // Only safe public identifiers cross stdout. Parent can recover the BV
        // even when the local journal commit itself failed.
        println!("投稿成功 {}", serde_json::json!({"bvid":bv,"aid":aid}));
        stored.map_err(|_| failure("receipt_storage_failed"))?;
        Ok(())
    }
}

// Exercises the actual one-use gate without constructing a network client.
#[cfg(test)]
#[test]
fn permit_requires_original_files_and_epoch() -> Result<(), Box<dyn std::error::Error>> {
    use rusqlite::{Connection, params};
    use serde_json::json;
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE review_seals(version,uid,snapshot);
        CREATE TABLE submission_delivery(attempt,stage,bvid,aid,reason);
        INSERT INTO submission_delivery(attempt,stage) VALUES('a',0);
        CREATE TABLE uploader_permits(attempt,request_hash,consumed);
        CREATE TABLE submission_attempts(attempt,version,uid,result);
        CREATE TABLE cut_progress(version,member_id,live_id,phase);
        CREATE TABLE member_accounts(member_id,uid);
        CREATE TABLE posts(version);
        CREATE TABLE binding_epochs(member_id,epoch);
        INSERT INTO cut_progress VALUES('v',1,'42','submitting');
        INSERT INTO submission_attempts VALUES('a','v','7','unknown');
        INSERT INTO member_accounts VALUES(1,'7');
        INSERT INTO binding_epochs VALUES(1,1);",
    )?;
    let dir = std::env::temp_dir().join(format!("permit-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let cover = dir.join("cover");
    let video = dir.join("video");
    let account = dir.join("fixture");
    std::fs::write(&video, b"one")?;
    std::fs::write(&cover, b"two")?;
    let good = json!({"cookie_info":{"cookies":[{"name":"DedeUserID","value":"7"},{"name":"SESSDATA","value":"fixture"},{"name":"bili_jct","value":"fixture"}]}});
    std::fs::write(&account, good.to_string())?;
    let raw = vec![
        "--user-cookie".to_string(),
        account.display().to_string(),
        "--submit".into(),
        format!("--cover={}", cover.display()),
        video.display().to_string(),
    ];
    let args =
        Upload::try_parse_from(std::iter::once("upload").chain(raw.iter().map(String::as_str)))?;
    let data = json!({"binding_epoch":0,"uid":"7","member_id":1,"live_id":"42","version":"v","files":{"视频.mp4":integrity::digest(&video)?,"封面.jpg":integrity::digest(&cover)?}});
    db.execute(
        "INSERT INTO review_seals VALUES('v','7',?)",
        params![data.to_string()],
    )?;
    db.execute(
        "INSERT INTO uploader_permits VALUES('a',?,0)",
        params![integrity::hash(&serde_json::to_vec(&(
            "upload-v2",
            &raw[3..4],
            integrity::digest(&account)?
        ))?)],
    )?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    db.execute("UPDATE binding_epochs SET epoch=0", [])?;
    // A damaged database may have lost the unique seal constraint.
    db.execute("INSERT INTO review_seals SELECT * FROM review_seals", [])?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    db.execute(
        "DELETE FROM review_seals WHERE rowid=(SELECT max(rowid) FROM review_seals)",
        [],
    )?;
    for (field, bad) in [
        ("member_id", json!(2)),
        ("live_id", json!("43")),
        ("version", json!("old")),
    ] {
        let mut changed = data.clone();
        changed[field] = bad;
        db.execute("UPDATE review_seals SET snapshot=?", [changed.to_string()])?;
        assert!(consume(&db, "a", &args, &raw).is_err());
    }
    db.execute("UPDATE review_seals SET snapshot=?", [data.to_string()])?;
    std::fs::write(&video, b"bad")?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    std::fs::write(&video, b"one")?;
    let mut conflict = good.clone();
    conflict["cookie_info"]["cookies"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"DedeUserID","value":"8"}));
    let mut changed = good.clone();
    changed["cookie_info"]["cookies"][1]["value"] = json!("other");
    for bad in [conflict, changed] {
        std::fs::write(&account, bad.to_string())?;
        assert!(consume(&db, "a", &args, &raw).is_err());
    }
    std::fs::write(&account, good.to_string())?;
    let approved = consume(&db, "a", &args, &raw)?;
    std::fs::write(&account, b"replaced")?;
    assert_eq!(approved.info.cookie_info, good["cookie_info"]);
    std::fs::write(&account, good.to_string())?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    for f in [video, cover, account] {
        std::fs::remove_file(f)?;
    }
    std::fs::remove_dir(dir)?;
    Ok(())
}
