// Web submissions via the bundled biliup v1.3.8 modules.
use biliup::client::StatelessClient;
use biliup::uploader::{VideoFile, bilibili::Studio, credential, line::Probe};
use clap::Parser;
use futures::StreamExt;
use std::path::PathBuf;
#[path = "../integrity.rs"]
mod integrity;
#[path = "../login.rs"]
mod login_data;
type VerifiedLogin = Result<credential::LoginInfo, Box<dyn std::error::Error>>;

fn claim_permit(args: &Upload) -> VerifiedLogin {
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
    consume(&db, &attempt, args, &raw_args)
}
fn consume(
    db: &rusqlite::Connection,
    attempt: &str,
    args: &Upload,
    raw_args: &[String],
) -> VerifiedLogin {
    use rusqlite::params;
    let tx = db.unchecked_transaction()?;
    let (raw,expected,uid):(String,String,String)=tx.query_row("SELECT s.snapshot,u.request_hash,a.uid FROM uploader_permits u JOIN submission_attempts a USING(attempt) JOIN review_seals s USING(version) JOIN cut_progress c USING(version) JOIN member_accounts m ON m.member_id=c.member_id AND m.uid=a.uid WHERE u.attempt=? AND a.result='unknown' AND u.consumed=0 AND c.phase='submitting' AND s.uid=a.uid AND json_extract(s.snapshot,'$.binding_epoch')=coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0) AND NOT EXISTS(SELECT 1 FROM posts p WHERE p.version=s.version)",[&attempt],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    let flags = raw_args
        .get(3..raw_args.len().saturating_sub(1))
        .ok_or("缺少参数")?;
    use std::os::unix::fs::MetadataExt;
    let path = args.user_cookie.as_ref().ok_or("缺少登录文件")?;
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err("登录文件异常".into());
    }
    let bytes = std::fs::read(path)?;
    let data: serde_json::Value = serde_json::from_slice(&bytes)?;
    let (owner, _) = login_data::identity(&data).ok_or("登录字段无效")?;
    if !args.submit
        || owner != uid
        || raw_args[0] != "--user-cookie"
        || raw_args[2] != "--submit"
        || login_data::request(flags, &integrity::hash(&bytes))? != expected
        || v["uid"] != uid
        || v["files"]["视频.mp4"] != integrity::digest(&args.video)?
        || v["files"]["封面.jpg"] != integrity::digest(PathBuf::from(&args.studio.cover).as_path())?
    {
        return Err("复核参数或文件不符".into());
    }
    let verified: credential::LoginInfo = serde_json::from_value(data)?;
    if tx.execute(
        "UPDATE uploader_permits SET consumed=1 WHERE attempt=? AND consumed=0",
        params![attempt],
    )? != 1
    {
        return Err("已提交".into());
    }
    tx.commit()?;
    Ok(verified)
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
        .eq([std::ffi::OsStr::new("--permit-version")])
    {
        println!("upload-v2");
        return Ok(());
    }
    let args = Upload::parse();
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
    let login = claim_permit(&args).map_err(|_| "未获有效的单次投稿授权")?;
    let mut studio = args.studio;
    let cover = std::fs::read(&studio.cover)?;
    let file = VideoFile::new(&args.video)?;
    let bili = credential::bilibili_from_info(login, None).map_err(|_| "登录校验失败")?;
    studio.cover = bili.cover_up(&cover).await.map_err(|_| "封面上传失败")?;
    let client = StatelessClient::default();
    let line = Probe::probe(&client.client).await.unwrap_or_default();
    let parcel = line
        .pre_upload(&bili, file)
        .await
        .map_err(|_| "视频预上传失败")?;
    let video = parcel
        .upload(client, 3, |stream| {
            stream.map(|chunk| {
                let data = chunk?;
                let len = data.len();
                Ok((data, len))
            })
        })
        .await
        .map_err(|_| "视频上传失败")?;
    studio.videos = vec![video];
    let response = bili
        .submit_by_web(&studio, None)
        .await
        .map_err(|_| "提交未确认，请先核对创作中心，避免重复投稿")?;
    println!("投稿成功 {}", response.data.unwrap_or_default());
    Ok(())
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
        CREATE TABLE uploader_permits(attempt,request_hash,consumed);
        CREATE TABLE submission_attempts(attempt,version,uid,result);
        CREATE TABLE cut_progress(version,member_id,phase);
        CREATE TABLE member_accounts(member_id,uid);
        CREATE TABLE posts(version);
        CREATE TABLE binding_epochs(member_id,epoch);
        INSERT INTO cut_progress VALUES('v',1,'submitting');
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
    let data = json!({"binding_epoch":0,"uid":"7","files":{"视频.mp4":integrity::digest(&video)?,"封面.jpg":integrity::digest(&cover)?}});
    db.execute(
        "INSERT INTO review_seals VALUES('v','7',?)",
        params![data.to_string()],
    )?;
    db.execute(
        "INSERT INTO uploader_permits VALUES('a',?,0)",
        params![login_data::request(
            &raw[3..4],
            &integrity::digest(&account)?
        )?],
    )?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    db.execute("UPDATE binding_epochs SET epoch=0", [])?;
    std::fs::write(&video, b"bad")?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    std::fs::write(&video, b"one")?;
    let mut conflict = good.clone();
    conflict["cookie_info"]["cookies"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"DedeUserID","value":"8"}));
    assert!(login_data::identity(&conflict).is_none());
    let mut changed = good.clone();
    changed["cookie_info"]["cookies"][1]["value"] = json!("other");
    for bad in [conflict, changed] {
        std::fs::write(&account, bad.to_string())?;
        assert!(consume(&db, "a", &args, &raw).is_err());
    }
    std::fs::write(&account, good.to_string())?;
    let approved = consume(&db, "a", &args, &raw)?;
    std::fs::write(&account, b"replaced")?;
    assert_eq!(approved.cookie_info, good["cookie_info"]);
    std::fs::write(&account, good.to_string())?;
    assert!(consume(&db, "a", &args, &raw).is_err());
    for f in [video, cover, account] {
        std::fs::remove_file(f)?;
    }
    std::fs::remove_dir(dir)?;
    Ok(())
}
