//! Offline process doubles. Never delegates commands or writes request contents.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{Read, Write},
    path::PathBuf,
};
fn main() {
    let mut argv = env::args();
    let cmd = PathBuf::from(argv.next().unwrap());
    let root = PathBuf::from(env::var_os("OFFLINE_SERVICE").expect("offline fixture only"));
    let args = argv.collect::<Vec<_>>();
    let state: Value = serde_json::from_slice(&fs::read(root.join("state")).unwrap()).unwrap();
    let events = |s: &str| {
        writeln!(
            fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(root.join("events"))
                .unwrap(),
            "{s}"
        )
        .unwrap()
    };
    let mut state = state;
    if state["sequence"] == true
        && cmd.file_name().unwrap() == "upload"
        && args != ["--permit-version"]
    {
        let title = args
            .iter()
            .find_map(|s| s.strip_prefix("--title="))
            .unwrap();
        let n = match title {
            "260125 甲：样本" => 5,
            "260125 甲：续篇" => 6,
            "260125 甲：结尾" => 7,
            "260125 甲：番外" => 8,
            "260125 甲：另一个意思" => 19,
            _ => panic!("unexpected title"),
        };
        state["item"]["title"] = json!(title);
        state["item"]["aid"] = json!(n);
        state["item"]["bvid"] = json!(format!("BV1{n:09}"));
        state["item"]["state_desc"] = json!(if n == 6 { "退稿" } else { "审核中" });
        fs::write(root.join("state"), state.to_string()).unwrap();
    }
    let a = &state["item"];
    match cmd.file_name().unwrap().to_str().unwrap() {
        "curl" => {
            let mut input = String::new();
            std::io::stdin().read_to_string(&mut input).unwrap();
            assert!(!args.iter().any(|s| s.contains("SESSDATA")));
            let url = args.last().unwrap();
            if url.ends_with("data-version.json") {
                events("manifest");
                print!("{}200", state["manifest"]);
                return;
            }
            if url.ends_with("members.json") {
                events("members");
                if state["blocked"] == true {
                    print!("Cloudflare403")
                } else {
                    print!("{}200", state["roster"])
                }
                return;
            }
            let data = if url.ends_with("/nav") {
                assert!(input.contains("SESSDATA="));
                events("session");
                json!({"mid":state["uid"],"isLogin":true})
            } else if url.contains("/archives?") {
                events("list");
                json!({"arc_audits":[{"Archive":a}]})
            } else if url.contains("/archive/view?") {
                events("creator");
                json!({"archive":a})
            } else if url.contains("/web-interface/view?") {
                events("view");
                a.clone()
            } else {
                std::process::exit(2)
            };
            print!("{}\n200", json!({"code":0,"data":data}));
        }
        "upload" if args == ["--permit-version"] => println!("upload-v3+nav+stages"),
        "upload" => {
            assert!(
                ["--submit", "--tid=137", "--copyright=1", "--is-only-self=0"]
                    .iter()
                    .all(|f| args.iter().any(|s| s == f))
            );
            assert!(args.iter().any(|s| s.contains("AI剪辑")));
            let extra: Value = serde_json::from_str(
                args.iter()
                    .find_map(|s| s.strip_prefix("--extra-fields="))
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(
                extra,
                json!({"human_type2":1002,"creation_statement":{"id":-1}})
            );
            assert!(fs::metadata(args.last().unwrap()).unwrap().len() > 0);
            assert_eq!(
                args.iter().find_map(|s| s.strip_prefix("--title=")),
                a["title"].as_str()
            );
            let cookie = PathBuf::from(&args[1]);
            if !cookie.ends_with("upload.json")
                || serde_json::from_slice::<Value>(&fs::read(cookie).unwrap()).is_err()
            {
                std::process::exit(5)
            }
            let mut db = rusqlite::Connection::open(root.join("data/recordings.sqlite3")).unwrap();
            let attempt = env::var("IDOLCUT_ATTEMPT").unwrap();
            let end = state["stop_at"]
                .as_i64()
                .unwrap_or(if state["uncertain"] == true { 4 } else { 5 });
            for stage in 1..=end {
                let tx = db.transaction().unwrap();
                if stage == 1 {
                    tx.execute(
                        "UPDATE uploader_permits SET consumed=1 WHERE attempt=? AND consumed=0",
                        [&attempt],
                    )
                    .unwrap();
                }
                tx.execute("UPDATE submission_delivery SET stage=?1,bvid=?2,aid=?3 WHERE attempt=?4 AND stage=?1-1",
                    rusqlite::params![stage,a["bvid"].as_str().filter(|_|stage==5), (stage==5).then(||a["aid"].to_string()),attempt]).unwrap();
                tx.commit().unwrap();
            }
            if end < 4 {
                let code = [
                    "permit_rejected",
                    "identity_before_upload",
                    "video_upload_failed",
                    "identity_before_submit",
                ][end as usize];
                eprintln!("IDOLCUT_FAILURE={code}");
                std::process::exit(7)
            }
            events("upload");
            if state["uncertain"] != true {
                println!("投稿成功 {}", json!({"bvid":a["bvid"],"aid":a["aid"]}));
            }
        }
        "biliup" => {
            if args[2] == "login" {
                fs::write("qrcode.png", b"test").unwrap();
                if state["broken"] == true {
                    fs::write(&args[1], b"bad").unwrap();
                    return;
                }
                let login = json!({"cookie_info":{"cookies":[{"name":"DedeUserID","value":"77"},{"name":"SESSDATA","value":"privatefixture"},{"name":"bili_jct","value":"privatefixture"}]}});
                fs::write(&args[1], login.to_string()).unwrap();
                return;
            }
            assert_eq!(args[2], "season");
            let file = PathBuf::from(&args[1]);
            if !file.ends_with(if args[3] == "add" {
                "addition.json"
            } else {
                "query.json"
            }) || serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).is_err()
            {
                std::process::exit(5)
            }
            fs::write(file, b"rewritten by biliup").unwrap();
            let saved = root.join("episode");
            match args[3].as_str() {
                "sections" => {
                    if state["deny_sections"] == true {
                        std::process::exit(6)
                    }
                    println!("login refreshed");
                    let episodes = if saved.exists() { vec![a] } else { vec![] };
                    println!(
                        "{}",
                        json!({"season":{"id":1,"mid":state["uid"],"title":"合集"},"sections":[{"section":{"id":2,"title":"正片"},"episodes":episodes}]})
                    );
                }
                "add" => {
                    assert_eq!(args[4], "2");
                    fs::File::create_new(saved).unwrap();
                    events("add");
                }
                _ => std::process::exit(3),
            }
        }
        _ => std::process::exit(4),
    }
}
