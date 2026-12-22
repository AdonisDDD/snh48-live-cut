// Install an isolated Skill, run real binaries and codecs, intercept all remote endpoints.
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::TempDir;
fn write(file: impl AsRef<Path>, v: &Value) {
    fs::write(file, serde_json::to_vec(v).unwrap()).unwrap()
}
fn invoke(cmd: &mut Command, ok: bool, input: &[u8]) -> String {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stdout.contains("privatefixture") && !stderr.contains("privatefixture"));
    assert_eq!(
        out.status.success(),
        ok,
        "{:?} {:?} {stderr} {stdout}",
        cmd.get_program(),
        cmd.get_args()
    );
    if ok {
        stdout.trim().into()
    } else {
        format!("{stderr}{stdout}")
    }
}
struct Project {
    _tmp: TempDir,
    skill: PathBuf,
    root: PathBuf,
}
impl Project {
    fn from_checkout(base: &Path, scratch: &Path) -> Self {
        fn copy(from: &Path, to: &Path) {
            assert!(!from.is_symlink());
            if from.is_file() {
                fs::copy(from, to).unwrap();
                return;
            }
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name();
                if name == "target" || name.to_string_lossy().starts_with('.') {
                    continue;
                }
                copy(&entry.path(), &to.join(name));
            }
        }
        fs::create_dir_all(scratch).unwrap();
        let tmp = tempfile::Builder::new()
            .prefix("journey")
            .tempdir_in(scratch)
            .unwrap();
        let root = tmp.path().join("work");
        fs::create_dir_all(root.join("home/.config/IdolCut")).unwrap();
        let skill = tmp.path().join("snh48-live-cut");
        fs::create_dir_all(&skill).unwrap();
        for name in [
            "scripts",
            "templates",
            "references",
            "LICENSE",
            "SKILL.md",
            "README.md",
            "README.en.md",
        ] {
            copy(&base.join(name), &skill.join(name));
        }
        Project {
            _tmp: tmp,
            root,
            skill,
        }
    }

    fn p(&self, s: &str) -> PathBuf {
        self.root.join(s)
    }
    fn install(&self, words: &[&str], ok: bool) -> String {
        invoke(
            Command::new("sh")
                .current_dir(&self.root)
                .env("CARGO_NET_OFFLINE", "true")
                .arg(self.skill.join("scripts/install"))
                .args(words),
            ok,
            &[],
        )
    }
    fn cli(&self, args: &[&str], ok: bool, v: Value) -> String {
        let mut path = vec![self.p("bin")];
        path.extend(env::split_paths(&env::var_os("PATH").unwrap()));
        let mut cmd = Command::new(self.p("idolcut"));
        cmd.current_dir(&self.root)
            .args(args)
            .env("HOME", self.p("home"))
            .env("OFFLINE_SERVICE", &self.root)
            .env("PATH", env::join_paths(path).unwrap())
            .env("CARGO_NET_OFFLINE", "true");
        for k in ["CARGO_HOME", "RUSTUP_HOME"] {
            if env::var_os(k).is_none() {
                cmd.env(
                    k,
                    env::home_dir()
                        .unwrap()
                        .join(format!(".{}", k.split('_').next().unwrap().to_lowercase())),
                );
            }
        }
        invoke(
            &mut cmd,
            ok,
            if v.is_null() {
                vec![]
            } else {
                serde_json::to_vec(&v).unwrap()
            }
            .as_slice(),
        )
    }
    fn run(&self, args: &str) -> String {
        if args.starts_with("cleanup ") && args.contains("--apply") {
            let b = args.split_whitespace().nth(1).unwrap();
            let raw = self.run(&format!("cleanup {b} --offline"));
            let info: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
            return self.cli(
                &format!(
                    "{args} --preview-id {}",
                    info["preview_id"].as_str().unwrap()
                )
                .split_whitespace()
                .collect::<Vec<_>>(),
                true,
                Value::Null,
            );
        }
        self.cli(
            &args.split_whitespace().collect::<Vec<_>>(),
            true,
            Value::Null,
        )
    }
    fn fails(&self, args: &str) -> String {
        self.cli(
            &args.split_whitespace().collect::<Vec<_>>(),
            false,
            Value::Null,
        )
    }
    fn db(&self) -> Connection {
        Connection::open(self.p("data/recordings.sqlite3")).unwrap()
    }
    fn scalar(&self, sql: &str) -> String {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }
    fn saved(&self) -> String {
        self.scalar("select plan from batch_jobs where live_id='133'")
    }
    fn version(&self) -> String {
        self.scalar("select version from cut_progress")
    }
    fn events(&self, event: &str) -> usize {
        fs::read_to_string(self.p("events"))
            .unwrap_or_default()
            .lines()
            .filter(|&s| s == event)
            .count()
    }
    // Real terminal semantics with fake, isolated login files and no platform access.
    fn terminal(&self, command: &str, script: &[(&str, &str)], ok: bool) {
        use rustix::{
            fs::{OFlags, fcntl_setfl},
            pty::{self, OpenptFlags},
        };
        use std::{
            io::{ErrorKind, Read},
            time::{Duration, Instant},
        };
        let master = pty::openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        pty::grantpt(&master).unwrap();
        pty::unlockpt(&master).unwrap();
        let path = pty::ptsname(&master, Vec::new()).unwrap();
        let slave = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path.to_str().unwrap())
            .unwrap();
        fcntl_setfl(&master, OFlags::NONBLOCK).unwrap();
        let mut stream = fs::File::from(master);
        let mut words = command.split_whitespace();
        let mut child = Command::new(self.p(words.next().unwrap()))
            .current_dir(&self.root)
            .args(words)
            .env("HOME", self.p("home"))
            .env("OFFLINE_SERVICE", &self.root)
            .stdin(slave.try_clone().unwrap())
            .stdout(slave.try_clone().unwrap())
            .stderr(slave)
            .spawn()
            .unwrap();
        let mut step = 0;
        let mut pending = vec![];
        let mut output = vec![];
        let start = Instant::now();
        loop {
            let mut buf = [0u8; 1024];
            match stream.read(&mut buf) {
                Ok(n) if n > 0 => {
                    pending.extend_from_slice(&buf[..n]);
                    output.extend_from_slice(&buf[..n]);
                    if let Some(&(prompt, answer)) = script.get(step)
                        && String::from_utf8_lossy(&pending).contains(prompt)
                    {
                        writeln!(stream, "{answer}").unwrap();
                        pending.clear();
                        step += 1;
                    }
                    continue;
                }
                Err(e) if e.kind() != ErrorKind::WouldBlock && e.raw_os_error() != Some(5) => {
                    panic!("{e}")
                }
                _ => (),
            }
            if let Some(status) = child.try_wait().unwrap() {
                assert_eq!(ok, status.success(), "{command} step {step}");
                break;
            }
            if start.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("terminal timeout {command} step {step}")
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(step, script.len());
        assert!(!String::from_utf8_lossy(&output).contains("privatefixture"));
    }
    fn prepare(&self) {
        self.install(&["--build"], true);
        for module in ["members", "media", "setup", "common", "profile", "cut"] {
            assert!(!self.p(&format!("live/src/{module}.rs")).exists());
        }
        invoke(
            Command::new("cargo").current_dir(&self.root).args([
                "test",
                "--offline",
                "--locked",
                "--quiet",
                "--manifest-path",
                "live/Cargo.toml",
                "--target-dir",
                ".tmp/live",
            ]),
            true,
            &[],
        );
        assert!(!self.p("manage.py").exists());
        self.run("db init");
        assert!(self.run("--help").contains("check-live"));
        let dot = Command::new(self.p("idolcut"))
            .current_dir(&self.root)
            .args(["check-live", "7", "--date", "2026-12-11"])
            .output()
            .unwrap();
        let result: Value = serde_json::from_slice(&dot.stdout).unwrap();
        assert_eq!(dot.status.code(), Some(3));
        assert_eq!(result["status"], "unknown");
        assert!(result["has_replay"].is_null());
        let linked = self.p(".tools/bin/palette");
        let dummy = self.p("linked-stub");
        fs::write(
            &dummy,
            b"#!/bin/sh
touch tool-ran
",
        )
        .unwrap();
        fs::set_permissions(&dummy, fs::Permissions::from_mode(0o755)).unwrap();
        symlink(&dummy, &linked).unwrap();
        self.fails("setup");
        assert!(!self.p("tool-ran").exists());
        fs::remove_file(&linked).unwrap();
        self.fails("setup");
        self.fails("submit --check-config");
        write(
            self.p("roster.json"),
            &json!([{"groupName":"团","id":7,"isInGroup":true,"ownerName":"甲","team":"甲队"},{"groupName":"团","id":8,"isInGroup":true,"ownerName":"乙","team":"乙队"}]),
        );
        self.run("members init --from roster.json");
        assert!(self.run("members find 甲").contains("甲"));
        let roster = fs::read(self.p("data/members.sqlite3")).unwrap();
        write(self.p("broken.json"), &json!([{"id":7}]));
        self.fails("members refresh --from broken.json");
        assert_eq!(roster, fs::read(self.p("data/members.sqlite3")).unwrap());
        self.fails("members find 新人 --yaya-cache");
        self.fails("members refresh --yaya-cache");
        self.run("use 7");
        self.fails("color 18");
        symlink(&dummy, &linked).unwrap();
        self.fails("color 7");
        assert!(!self.p("tool-ran").exists());
        fs::remove_file(&linked).unwrap();
        self.fails("configure --token-only");
        self.fails("account manage");
        let colors = Connection::open(self.p("data/support_colors.sqlite3")).unwrap();
        colors.execute("INSERT OR REPLACE INTO support_colors VALUES(7,'甲','#FF69B4','#FF69B4','#993f6c','#FF69B4','#ffcae4','#fff6fa','用户点选')",[]).unwrap();
        let check: Value = serde_json::from_str(&self.run("setup --for local --json")).unwrap();
        assert_eq!(check["readiness"], json!({"local":true}));
        assert_eq!(check["missing"], json!([]));
        assert!(
            self.fails("setup --for replay --json")
                .contains("replay_adapter")
        );
        let unavailable: Value =
            serde_json::from_str(&self.fails("list 2026-01-25 7 --json")).unwrap();
        assert_eq!(unavailable["error"], "adapter_unavailable");
        assert!(unavailable["has_replay"].is_null());
        fs::create_dir_all(self.p("bin")).unwrap();
        for dst in ["bin/curl", ".tools/upload", ".tools/biliup"] {
            fs::copy(env!("CARGO_BIN_EXE_fixture"), self.p(dst)).unwrap();
        }
        write(self.p("state"), &json!({"broken":true}));
        self.terminal("Setup.command", &[("输入隐藏", ""), ("输入 y", "")], true);
        let token = self.p("Config/livetoken.config");
        let login = self.p("home/.config/IdolCut/77.json");
        assert!(!token.exists() && !login.exists());
        self.terminal(
            "Setup.command",
            &[("输入隐藏", "privatefixture"), ("输入 y", "y")],
            false,
        );
        assert!(token.exists() && !login.exists());
        assert_eq!(fs::read_dir(login.parent().unwrap()).unwrap().count(), 0);
        write(self.p("state"), &json!({}));
        self.terminal("Setup.command --bili-only", &[("输入 y", "y")], true);
        self.terminal("Setup.command", &[], true);
        use std::os::unix::fs::PermissionsExt;
        for path in [&token, &login] {
            assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        }
        // A link to an existing secret is also forbidden, even on repeat setup.
        let saved = self.p("hidden");
        fs::rename(&token, &saved).unwrap();
        symlink(&saved, &token).unwrap();
        self.terminal("Setup.command --token-only", &[], false);
        assert!(token.is_symlink());
        fs::remove_file(&token).unwrap();
        fs::rename(&saved, &token).unwrap();
        let delete = "BilibiliLogin.command";
        let yes = [("回车新增", "d"), ("输入要删除", "77"), ("再次输入", "77")];
        self.terminal(
            delete,
            &[("回车新增", "d"), ("输入要删除", "77"), ("再次输入", "88")],
            true,
        );
        assert!(login.exists());
        self.terminal(delete, &yes, true);
        assert!(!login.exists());
        self.terminal(delete, &[("回车新增", ""), ("继续添加", "")], true);
        assert!(login.exists());
        {
            let owner = "88";
            write(
                self.p(&format!("home/.config/IdolCut/{owner}.json")),
                &json!({"cookie_info":{"cookies":[{"name":"DedeUserID","value":owner},{"name":"SESSDATA","value":"privatefixture"},{"name":"bili_jct","value":"privatefixture"}]}}),
            );
        }
        write(self.p("state"), &json!({"blocked":true}));
        assert!(
            self.fails("members refresh --online")
                .contains("Cloudflare")
        );
        assert_eq!(self.events("members"), 1);
        self.run("members find 甲 --online");
        assert_eq!(self.events("members"), 1);
        let mut people: Value =
            serde_json::from_slice(&fs::read(self.p("roster.json")).unwrap()).unwrap();
        people
            .as_array_mut()
            .unwrap()
            .push(json!({"groupName":"团","id":9,"isInGroup":true,"ownerName":"丙","team":"新队"}));
        let mut feed = json!({"roster":people,"manifest":{"version":1,"files":{"members.json":"0".repeat(64)}}});
        write(self.p("state"), &feed);
        self.fails("members refresh --online");
        use sha2::{Digest, Sha256};
        feed["manifest"]["files"]["members.json"] = json!(
            Sha256::digest(people.to_string().as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        write(self.p("state"), &feed);
        self.run("members find 丙 --online");
        self.fails("members refresh --from roster.json");
        self.run("members find 丙");
        self.run("account bind 7 77");
        self.terminal(delete, &yes, false);
        assert!(login.exists());
        let accounts: Value = serde_json::from_str(&self.run("account list --json")).unwrap();
        assert!(
            accounts["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .any(|a| a["uid"] == "77" && a["members"] == json!(["7"]))
        );
        self.run("account bind 8 77");
        self.run("account unbind 8");
        assert!(self.run("account list").contains("77 成员 [7]"));
        self.fails("account bind 8 99");
        self.run("account bind 8 88");
        self.run("design save radio 花园 草坪");
        self.run("design save radio 湖面 小舟");
        self.run("design use radio 湖面");
        self.fails("design use radio 不存在");
        self.fails("account bind 7 088");
        assert!(self.run("account list").contains("77 成员 [7]"));
        self.run("use 8");
        assert!(!self.run("design list").contains("湖面"));
        self.run("use 7");
        assert!(self.run("design list").contains("湖面"));
        let mut cfg: Value =
            serde_json::from_slice(&fs::read(self.p("biliup.json")).unwrap()).unwrap();
        cfg["statement"] = json!("无需标注");
        cfg["copyright"] = json!(1);
        for (key, value) in [
            ("only_self", json!(true)),
            ("human_type2", json!(1)),
            ("tid", json!(0)),
            ("copyright", json!(2)),
            ("statement", json!("未知")),
        ] {
            let mut bad = cfg.clone();
            bad[key] = value;
            write(self.p("biliup.json"), &bad);
            self.fails("submit --check-config");
        }
        write(self.p("biliup.json"), &cfg);
        self.run("submit --check-config");
    }
    fn media(&self, id: &str, video: Option<&str>) {
        let mut cmd = Command::new("ffmpeg");
        cmd.current_dir(&self.root).args([
            "-v",
            "error",
            "-nostdin",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
        ]);
        let (ext, kind) = if let Some(spec) = video {
            cmd.args(["-f", "lavfi", "-i", spec, "-c:v", "libx264", "-t", "2"]);
            ("mp4", "视频")
        } else {
            ("m4a", "电台")
        };
        let name = format!("{id}.{ext}");
        invoke(
            cmd.args(["-c:a", "aac", &format!("Source/{name}")]),
            true,
            &[],
        );
        self.run(&format!(
            "register {id} {name} {kind} 2026-01-25T12:00:00+08:00"
        ));
    }
    fn check_media(&self, p: &Path, rate: Option<&str>) {
        let movie = p.join("视频.mp4");
        let cover = p.join("封面.jpg");
        for file in [&movie, &cover] {
            invoke(
                Command::new("ffmpeg")
                    .args(["-v", "error", "-xerror", "-i"])
                    .arg(file)
                    .args(["-f", "null", "-"]),
                true,
                &[],
            );
        }
        if rate.is_some() {
            // The top-left region of both synthetic layouts contains test bars.
            // A successfully decoded title on an empty background is a failure.
            let pixels = Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(&cover)
                .args([
                    "-vf",
                    "crop=384:256:180:100,scale=48:32",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "-",
                ])
                .output()
                .unwrap();
            assert!(pixels.status.success());
            let bright = pixels
                .stdout
                .as_chunks::<3>()
                .0
                .iter()
                .filter(|p| p.iter().any(|&v| v > 200))
                .count();
            assert!(
                bright > 500,
                "missing source frame at fractional cover timestamp"
            );
        }
        let info: Value = serde_json::from_str(&invoke(
            Command::new("ffprobe")
                .args(["-v", "error", "-show_streams", "-of", "json"])
                .arg(movie),
            true,
            &[],
        ))
        .unwrap();
        let streams = info["streams"].as_array().unwrap();
        let find = |k: &str| streams.iter().find(|item| item["codec_type"] == k).unwrap();
        let (v, a) = (find("video"), find("audio"));
        if let Some(r) = rate {
            assert_eq!(v["r_frame_rate"], r);
        }
        assert_eq!(v["codec_name"], "h264");
        assert_eq!(a["codec_name"], "aac");
        let dur = |s: &Value| s["duration"].as_str().unwrap().parse::<f64>().unwrap();
        assert!((dur(a) - dur(v)).abs() < 0.06 && (dur(v) - 1.08).abs() < 0.08);
    }
}
fn plan(id: &str) -> Value {
    json!({"member_id":"7","live_id":id,"clips":[{"title":"样本","guests":[],"cover_at":0.3,"parts":[[0.15,0.63],[1.05,1.65]],"lines":[[0.15,0.63,"第一句","第一"],[1.05,1.65,"第二句"]]}]})
}
#[test]
fn offline() {
    let p = Project::new();
    p.prepare();
    for (id, spec, rate) in [
        ("131", "testsrc2=size=640x360:rate=30000/1001", "30000/1001"),
        ("132", "testsrc2=size=360x640:rate=25", "25/1"),
    ] {
        p.media(id, Some(spec));
        let mut bad = plan(id);
        bad["clips"][0]["art"] = json!({"headline":"張員\n瑛的妆"});
        write(p.p("names.json"), &bad);
        for command in [
            "plan titles names.json --json",
            "export --local-only names.json --json",
        ] {
            let blocked: Value = serde_json::from_str(p.fails(command).trim()).unwrap();
            assert_eq!(blocked["error"], "kpop_name_in_title");
            assert_eq!(blocked["field"], "art.headline");
        }
        bad["clips"][0]["art"] = json!({"headline":"今天的妆"});
        bad["clips"][0]["lines"][0] = json!([0.15, 0.63, "原话提到了张元英"]);
        write(p.p("names.json"), &bad);
        p.run("plan titles names.json --json");
        write(p.p("task.json"), &plan(id));
        p.run("export --local-only task.json");
        let output = p.scalar(&format!(
            "select folder from local_exports where live_id='{id}'"
        ));
        p.check_media(&p.p(&output).join("01-样本"), Some(rate));
    }
    p.media("139", Some("testsrc2=size=320x240:rate=5"));
    write(
        p.p("slow.json"),
        &json!({"member_id":"7","live_id":"139","clips":[{
        "title":"低帧率","guests":[],"cover_at":0.2,"parts":[[0,0.4],[0.8,1.2]],"lines":[]}]}),
    );
    let slow: Value = serde_json::from_str(&p.run("export --local-only slow.json --json")).unwrap();
    p.run(&format!(
        "preview report {} --cuts --task check --json",
        slow["folder"].as_str().unwrap()
    ));
    p.run("preview design 7 radio --task check");
    p.run("preview design 7 live 131 0.4 --task check");
    p.run("preview audio Source/131.mp4 0 1 --task check");
    assert!(
        p.fails("preview audio Source/../data/current.js 0 2")
            .contains("项目路径无效")
    );
    p.fails("preview audio Source/131.mp4 5 1 --task check");
    p.run("preview audio Source/131.mp4 0 1 --task other");
    let protected = p.p(&p.scalar("SELECT path FROM review_files WHERE task='other'"));
    fs::write(&protected, b"replacement").unwrap();
    p.fails("preview finish other --reviewed");
    assert_eq!(fs::read(&protected).unwrap(), b"replacement");
    let mut partial = plan("132");
    partial["clips"][0]
        .as_object_mut()
        .unwrap()
        .remove("cover_at");
    write(p.p("partial.json"), &partial);
    p.fails("export --local-only partial.json");
    partial["clips"][0]["cover_at"] = json!(0.4);
    partial["clips"][0]["guests"] = json!(["8"]);
    let mut solo = plan("132")["clips"][0].clone();
    solo["title"] = json!("独白");
    partial["clips"].as_array_mut().unwrap().push(solo);
    write(p.p("partial.json"), &partial);
    let export = |args: &str| -> Value {
        serde_json::from_str(&p.run(&format!("export --local-only partial.json {args} --json")))
            .unwrap()
    };
    assert_eq!(export("--clip 2")["completed"], json!([2]));
    let first = export("");
    assert_eq!(first["pending"], json!([1]));
    assert_eq!(first["completed"], json!([2]));
    let folder = first["folder"].as_str().unwrap();
    let movie = p.p(folder).join("02-独白/视频.mp4");
    let modified = movie.metadata().unwrap().modified().unwrap();
    p.fails("color 8 --name 随便粉");
    p.fails("color 8 --name 蜜桃色附近");
    p.fails("color 8 --name #FFDAB9");
    assert!(p.run("color 8 --name 蜜桃粉 --json").contains("#FFDAB9"));
    p.run("member 8 --json");
    assert_eq!(
        serde_json::from_str::<Value>(&p.run("queue --json")).unwrap()["member_id"],
        "7"
    );
    let colors = Connection::open(p.p("data/support_colors.sqlite3")).unwrap();
    colors
        .execute(
            "UPDATE palette_order SET codes='broken' WHERE member_id=8",
            [],
        )
        .unwrap();
    assert_eq!(export("")["pending"], json!([1]));
    assert!(p.run("color 8 --name 蜜桃色 --json").contains("#FFDAB9"));
    let resumed = export("");
    assert_eq!(resumed["folder"], folder);
    assert_eq!(resumed["completed"], json!([1, 2]));
    assert_eq!(modified, movie.metadata().unwrap().modified().unwrap());
    assert!(p.p(folder).join("清单.md").is_file());
    p.run(&format!("preview report {folder} --cuts --task check"));
    p.run(&format!("export review {folder} 2"));
    let status: Value =
        serde_json::from_str(&p.run(&format!("export status {folder} --json"))).unwrap();
    assert_eq!(status["items"][1]["reviewed"], true);
    let missing = p.p(folder).join("02-独白");
    fs::rename(&missing, p.p("moved")).unwrap();
    p.fails(&format!("preview report {folder} --cuts"));
    p.fails(&format!("export status {folder}"));
    fs::rename(p.p("moved"), &missing).unwrap();
    p.run("color 8 --name 蜜桃粉 蓝色");
    p.fails(&format!("export review {folder} 1"));
    let changed = export("");
    assert_ne!(changed["folder"], folder);
    assert!(movie.exists());
    p.run(&format!("export close {folder} --confirmed"));
    p.fails(&format!("export review {folder} 2"));
    p.run("preview finish check --reviewed");
    assert!(movie.is_file());
    assert_eq!(
        p.scalar("SELECT CAST(count(*) AS TEXT) FROM review_files WHERE task='check'"),
        "0"
    );
    assert!(protected.exists());
    p.run("settings 7 keywords person 8 小乙");
    assert!(p.run("settings 7 keywords person 乙 阿乙").contains("小乙"));
    p.run("settings 7 keywords remove 乙");
    let colors = Connection::open(p.p("data/support_colors.sqlite3")).unwrap();
    colors.execute_batch("DELETE FROM palette_order WHERE member_id=8;DELETE FROM support_colors WHERE member_id=8;").unwrap();
    drop(colors);
    // Local-only export leaves the original available for a later batch.
    let skip = p.run("batch begin 131");
    p.cli(&["plan", "save"], true, plan("131"));
    p.run("job 131 skip");
    p.fails("job 131 reset");
    p.fails(&format!("cleanup {skip} --offline --apply"));
    let raw = p.run(&format!("cleanup {skip} --offline"));
    let preview: Value = serde_json::from_str(raw.lines().last().unwrap()).unwrap();
    p.run("use 8");
    p.fails(&format!("cleanup {skip} --offline"));
    p.run("use 7");
    p.run(&format!("batch keep {skip}"));
    p.fails(&format!(
        "cleanup {skip} --offline --apply --preview-id {}",
        preview["preview_id"].as_str().unwrap()
    ));
    p.run(&format!("batch release {skip}"));
    // Force SQLite to abort after the file was unlinked. A second process must
    // respect a new user file at that path, then finish from the durable intent.
    let removed_plan = p.p(&p.scalar("SELECT plan FROM batch_jobs WHERE live_id='131'"));
    assert!(removed_plan.is_file());
    let fresh = p.run(&format!("cleanup {skip} --offline --json"));
    let fresh: Value = serde_json::from_str(&fresh).unwrap();
    p.db().execute_batch("CREATE TRIGGER interrupt_cleanup BEFORE UPDATE OF cleaned ON generated_files WHEN OLD.live_id='131' AND OLD.path=(SELECT plan FROM batch_jobs WHERE live_id='131' AND batch=OLD.batch) BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
    p.fails(&format!(
        "cleanup {skip} --offline --apply --preview-id {}",
        fresh["preview_id"].as_str().unwrap()
    ));
    assert!(!removed_plan.exists());
    let intents = || p.scalar("SELECT CAST(count(*) AS TEXT) FROM deletion_intents");
    assert_eq!(intents(), "1");
    // Saving the plan and skipping create two revisions. The older one
    // should already be committed even if the current revision failed.
    assert_eq!(p.scalar("SELECT CAST(count(*) AS TEXT) FROM generated_files WHERE live_id='131' AND role='plan' AND cleaned=1"),"1");
    p.db()
        .execute_batch("DROP TRIGGER interrupt_cleanup")
        .unwrap();
    fs::write(&removed_plan, b"manual replacement").unwrap();
    p.run(&format!("cleanup {skip} --offline --apply"));
    assert_eq!(fs::read(&removed_plan).unwrap(), b"manual replacement");
    assert_eq!(intents(), "1");
    fs::rename(&removed_plan, p.p("rescued-plan")).unwrap();
    p.run(&format!("cleanup {skip} --offline --apply"));
    assert_eq!(intents(), "0");
    assert_eq!(
        p.scalar("SELECT edit_status FROM recordings WHERE live_id='131'"),
        "skipped"
    );
    assert_eq!(
        fs::read(p.p("rescued-plan")).unwrap(),
        b"manual replacement"
    );
    p.fails("job 131 reset");
    p.run("job 131 reset --confirmed 重新制作");
    assert!(p.p("Source/131.mp4").exists());
    p.media("133", None);
    fs::copy(p.p("Source/133.m4a"), p.p("Source/sound.m4a")).unwrap();
    p.fails("register 888 sound.m4a 视频 2026-01-25T12:00:00+08:00");
    let registered: Value = serde_json::from_str(&p.run("register 133 133.m4a --json")).unwrap();
    assert_eq!(registered["next"], "status");
    let batch = p.run("batch begin 133");
    assert_eq!(batch, p.run("batch begin 133"));
    p.fails("batch begin 133 133");
    let mut data = plan("133");
    data["clips"]
        .as_array_mut()
        .unwrap()
        .push(json!({"title":"尾声","cover_at":0.02,"guests":[],"parts":[[0,0.05]]}));
    let mut bad = data.clone();
    for parts in [
        json!([[0, 0.049999]]),
        json!([[-1, 1]]),
        json!([[0.5, 0.2]]),
        json!([["0", 1]]),
    ] {
        bad["clips"][0]["parts"] = parts;
        p.cli(&["plan", "save"], false, bad.clone());
        assert_eq!(
            p.scalar("select cast(count(*) as text) from candidates where live_id='133'"),
            "0"
        );
    }
    p.cli(&["plan", "save"], true, data);
    let path = p.saved();
    let plan = fs::read(p.p(&path)).unwrap();
    let mut change: Value = serde_json::from_slice(&plan).unwrap();
    let original_revision =
        p.scalar("select cast(revision as text) from batch_jobs where live_id='133'");
    p.cli(&["plan", "save"], false, change.clone());
    assert_eq!(path, p.saved());
    let mut reordered = change.clone();
    reordered["clips"].as_array_mut().unwrap().swap(0, 1);
    write(p.p("reordered.json"), &reordered);
    p.fails("render --next reordered.json");
    assert_eq!(
        original_revision,
        p.scalar("select cast(revision as text) from batch_jobs where live_id='133'")
    );
    // A failure after creating the plan file must roll back both the file and candidate mutations.
    let dir = p.p(&path).parent().unwrap().to_owned();
    let count = || fs::read_dir(&dir).unwrap().count();
    let before = count();
    p.db().execute_batch("CREATE TRIGGER no_save BEFORE UPDATE OF plan ON batch_jobs BEGIN SELECT RAISE(ABORT,'save stopped'); END;").unwrap();
    write(p.p("bad.json"), &change);
    p.fails("plan amend bad.json --confirmed");
    assert_eq!(count(), before);
    assert_eq!(path, p.saved());
    p.db().execute_batch("DROP TRIGGER no_save").unwrap();
    for bad in [
        json!({"title":"越界","parts":[[0,3.1]]}),
        json!({"title":"不可见","parts":[[0,1]],"lines":[[0.005,0.006,"短"]]}),
    ] {
        let mut invalid = change.clone();
        invalid["clips"][0] = bad;
        write(p.p("bad.json"), &invalid);
        p.fails("plan amend bad.json --confirmed");
        assert_eq!(path, p.saved());
    }
    change["clips"][0]["parts"] = json!([[0, 0.03]]);
    write(p.p("bad.json"), &change);
    p.fails("plan amend bad.json --confirmed");
    assert_eq!(fs::read(p.p(&p.saved())).unwrap(), plan);
    assert!(p.run("plan show 133").contains(&path));
    p.run(&format!("render --next {path}"));
    let version = p.version();
    let summary: Value = serde_json::from_str(&p.run("queue --json")).unwrap();
    assert_eq!(summary["jobs"][0]["version"], version);
    assert_eq!(summary["jobs"][0]["plan"], path);
    assert_eq!(summary["jobs"][0]["phase"], "review");
    assert_eq!(summary["jobs"][0]["next"], "inspect_and_seal");
    let state: Value = serde_json::from_str(&p.run("status 7 --live-id 133 --json")).unwrap();
    assert_eq!(state["edited"], false);
    assert_eq!(state["edit_status"], "editing");
    p.fails("export-record 999 .");
    p.fails(&format!("render --next {path}"));
    p.fails(&format!("cut 133 seal {version} broken"));
    let seal = |version: &str| -> Value {
        serde_json::from_str(&p.run(&format!("cut 133 seal {version} standalone"))).unwrap()
    };
    let original = p
        .p(&p.scalar("SELECT folder FROM render_versions JOIN cut_progress USING(version)"))
        .join("01-样本");
    let swapped = p.p("saved-package");
    fs::rename(&original, &swapped).unwrap();
    fs::create_dir(&original).unwrap();
    for file in ["视频.mp4", "封面.jpg"] {
        fs::write(original.join(file), b"replacement").unwrap();
    }
    p.fails(&format!("cut 133 seal {version} standalone"));
    fs::remove_dir_all(&original).unwrap();
    fs::rename(&swapped, &original).unwrap();
    let colors = Connection::open(p.p("data/support_colors.sqlite3")).unwrap();
    colors
        .execute(
            "INSERT OR REPLACE INTO palette_order(member_id,codes) VALUES(7,?)",
            [json!(["18", "04"]).to_string()],
        )
        .unwrap();
    assert!(
        p.fails(&format!("cut 133 seal {version} standalone --json"))
            .contains("cast_changed")
    );
    colors
        .execute("DELETE FROM palette_order WHERE member_id=7", [])
        .unwrap();
    let _initial = seal(&version);
    let lines: Value = serde_json::from_str(&p.run("plan show 133 --json")).unwrap();
    let line = lines["lines"][0]["line_id"].as_str().unwrap();
    p.fails(&format!("cut 133 revise {version} --line 0 --text 错"));
    p.fails(&format!("cut 133 revise {version} --line 3 --text 错"));
    assert_eq!(version, p.version());
    p.run(&format!(
        "cut 133 revise {version} --line-id {line} --text 已修改"
    ));
    p.fails(&format!("cut 133 publish {version}"));
    p.fails(&format!("cut 133 revise {version} --line 1 --text 错"));
    assert_ne!(version, p.version());
    let new: Value = serde_json::from_str(&p.run("plan show 133 --json")).unwrap();
    assert_eq!(new["lines"][0]["line_id"], line);
    assert_eq!(new["lines"][0]["text"], "已修改");
    assert_eq!(new["lines"][1], lines["lines"][1]);
    let path = p.saved();
    let version = p.version();
    let locked = seal(&version);
    let before_bind = format!("cut 133 publish {version}");
    p.run("account bind 7 88");
    p.fails(&before_bind);
    p.run("account bind 7 77");
    p.fails(&before_bind);
    p.fails(&format!("cut 133 seal {version} standalone"));
    p.run(&format!("cut 133 revise {version}"));
    p.run(&format!("render --next {path}"));
    let version = p.version();
    let rebound = seal(&version);
    assert_ne!(rebound["binding_epoch"], locked["binding_epoch"]);
    let locked = rebound;
    assert_eq!(locked, seal(&version));
    let package = p
        .p(&p.scalar("select folder from render_versions join cut_progress using(version)"))
        .join("01-样本");
    p.check_media(&package, None);
    let video = package.join("视频.mp4");
    let cover = package.join("封面.jpg");
    p.cli(
        &[
            "submit",
            package.to_str().unwrap(),
            "--recording",
            "Source/133.m4a",
            "--kind",
            "电台",
            "--check",
        ],
        true,
        Value::Null,
    );
    let publish = format!("cut 133 publish {version}");
    p.fails(&before_bind);
    fs::rename(&package, &swapped).unwrap();
    fs::create_dir(&package).unwrap();
    fs::write(&cover, b"changed").unwrap();
    fs::copy(swapped.join("视频.mp4"), &video).unwrap();
    p.fails(&publish);
    fs::remove_dir_all(&package).unwrap();
    fs::rename(&swapped, &package).unwrap();
    p.fails(&format!("cut 133 seal {version} 1/2"));
    assert_eq!(p.events("upload"), 0);
    let first_id = format!("BV1{:09}", 1);
    let second_id = format!("BV1{:09}", 2);
    let mut state = json!({"uid":77,"uncertain":true,"item":{"title":locked["title"],"bvid":first_id,"aid":9,"mid":77,"owner":{"mid":77},"state_desc":"审核中","tid":137,"human_type2":{"id":1002},"creation_statement":{"id":-1}}});
    let server = |data: &Value| write(p.p("state"), data);
    server(&state);
    p.run("account check 77");
    // A stale uploader must fail before the one-use authorization is consumed.
    let uploader = p.p(".tools/upload");
    let old = p.p(".tools/upload.saved");
    fs::rename(&uploader, &old).unwrap();
    fs::copy(p.p("linked-stub"), &uploader).unwrap();
    p.fails(&publish);
    assert_eq!(p.events("upload"), 0);
    assert_eq!(
        p.scalar("SELECT CAST(count(*) AS TEXT) FROM submission_attempts"),
        "0"
    );
    fs::rename(old, uploader).unwrap();
    let why = p.fails(&publish);
    assert_eq!(p.events("upload"), 1, "{why}");
    p.fails(&publish);
    p.fails(&format!("cut 133 restore {version}"));
    p.fails(&format!("cut 133 retry {version} --check --json"));
    p.fails(&format!("cut 133 retry {version}"));
    p.fails(&format!("cut 133 revise {version}"));
    assert_eq!(p.events("upload"), 1);
    let lock = fs::File::open(p.p("data/workflow.lock")).unwrap();
    lock.lock().unwrap();
    let current: Value = serde_json::from_str(&p.run("queue --json")).unwrap();
    assert_eq!(current["jobs"][0]["next"], "reconcile_original_account");
    assert!(current["jobs"][0]["attempt"].is_string());
    p.fails(&format!("cut 133 unsubmitted {version}"));
    lock.unlock().unwrap();
    p.fails(&format!("cut 133 unsubmitted {version}"));
    p.fails(&format!(
        "cut 133 unsubmitted {version} --confirmed-no-post"
    ));
    p.fails(&publish);
    assert_eq!(p.events("upload"), 1);
    assert_eq!(
        p.scalar("select result from submission_attempts"),
        "unknown"
    );
    let title = state["item"]["title"].take();
    state["item"]["title"] = json!("同一账号的另一条");
    server(&state);
    p.fails(&format!("cut 133 receipt {first_id} --aid 9"));
    state["item"]["title"] = title;
    server(&state);
    p.fails(&format!("cut 133 receipt {first_id} --aid 10"));
    p.run(&format!("cut 133 receipt {first_id} --aid 9"));
    p.db()
        .execute("UPDATE posts SET aid=NULL WHERE bvid=?", [&first_id])
        .unwrap();
    p.fails(&format!("audit {first_id} --aid 10"));
    p.run(&format!("audit {first_id} --aid 9"));
    assert_eq!(p.scalar("SELECT aid FROM posts"), "9");
    p.run("account bind 7 88");
    p.run(&format!("audit {first_id}"));
    let sessions = p.events("session");
    assert_eq!(
        p.scalar("SELECT cast(count(*) as text) FROM account_queries"),
        "0"
    );
    p.run("audit pending");
    assert_eq!(sessions + 1, p.events("session"));
    let sessions = p.events("session");
    p.run("audit pending");
    assert_eq!(sessions, p.events("session"));
    p.run(&format!("audit {first_id}"));
    assert_eq!(sessions + 1, p.events("session"));
    p.run(&format!("cut 133 verified {first_id}"));
    p.fails(&publish);
    p.run("job 133 skip");
    p.run(&format!("cleanup {batch} --apply --offline"));
    assert!(video.exists());
    state["item"]["state_desc"] = json!("已公开");
    server(&state);
    p.run(&format!("audit {first_id}"));
    state["item"]["state_desc"] = json!("退稿");
    state["item"]["tid"] = json!(1);
    server(&state);
    p.fails(&format!("season add {first_id} 1/2"));
    assert_eq!(p.events("add"), 0);
    state["item"]["state_desc"] = json!("已公开");
    state["item"]["tid"] = json!(137);
    server(&state);
    p.run(&format!("audit {first_id}"));
    p.fails(&format!("season add {first_id} 2/2"));
    p.fails(&format!("season add {first_id} 1/3"));
    assert_eq!(p.events("add"), 0);
    p.run(&format!("season add {first_id} 1/2"));
    state["item"]["state_desc"] = json!("审核中");
    server(&state);
    p.run(&format!("season add {first_id} 1/2"));
    assert_eq!(p.scalar("SELECT state||public_ok FROM posts"), "pending0");
    state["item"]["state_desc"] = json!("已公开");
    server(&state);
    p.run(&format!("audit {first_id}"));
    let title = state["item"]["title"].take();
    state["item"]["title"] = json!("错误标题");
    server(&state);
    p.fails(&format!("season add {first_id} 1/2"));
    assert_eq!(p.scalar("SELECT cast(public_ok as text) FROM posts"), "0");
    state["item"]["title"] = title;
    server(&state);
    p.run(&format!("season add {first_id} 1/2"));
    assert_eq!(p.events("add"), 1);
    let clean = format!("cleanup {batch} --offline --apply");
    p.run(&format!("batch keep {batch}"));
    p.run(&clean);
    assert!(video.exists());
    p.run(&format!("batch release {batch}"));
    // Deliberately replace the cover AFTER publication. The earlier temporary
    // directory swap preserved the rendered file identities.
    fs::write(&cover, b"new user cover").unwrap();
    let manual = package.join("手工");
    fs::write(&manual, b"user").unwrap();
    let link = p.p("extra");
    fs::hard_link(&video, &link).unwrap();
    let linked = p.run(&clean);
    assert!(linked.contains("保留，文件有硬链接"));
    let kept: Value = serde_json::from_str(linked.lines().last().unwrap()).unwrap();
    assert_eq!(kept["conflicts"], 0);
    assert_eq!(kept["open_jobs"], 1);
    assert!(video.exists());
    assert_eq!(fs::read(&link).unwrap(), fs::read(&video).unwrap());
    fs::remove_file(link).unwrap();
    p.run(&clean);
    assert!(video.exists() && cover.exists() && manual.exists());
    assert_eq!(fs::read(&cover).unwrap(), b"new user cover");
    assert!(p.p("Source/133.m4a").exists());
    // Publication succeeds, then moderation rejects the original. Only a new
    // candidate can be repaired, its revision cannot inherit approval.
    p.run("account bind 7 77");
    p.media("134", None);
    let second = p.run("batch begin 134");
    p.cli(&["plan", "save"], true, crate::plan("134"));
    let saved = || p.scalar("SELECT plan FROM batch_jobs WHERE live_id='134'");
    p.run(&format!("render --next {}", saved()));
    let stale = p.version();
    p.run(&format!("cut 134 revise {stale}"));
    let mut amended: Value = serde_json::from_slice(&fs::read(p.p(&saved())).unwrap()).unwrap();
    amended["clips"][0]["title"] = json!("改稿");
    write(p.p("change.json"), &amended);
    p.run("render --next change.json");
    assert_ne!(stale, p.version());
    p.fails(&format!("cut 134 publish {stale}"));
    let next = p.version();
    let seal: Value = serde_json::from_str(&p.run(&format!("cut 134 seal {next} 1/2"))).unwrap();
    state["uncertain"] = json!(false);
    state["item"]["aid"] = json!(10);
    state["item"]["bvid"] = json!(second_id);
    state["item"]["title"] = seal["title"].clone();
    state["item"]["state_desc"] = json!("审核中");
    server(&state);
    let original_config = fs::read(p.p("biliup.json")).unwrap();
    let mut cfg = seal["config"].clone();
    cfg["dynamic"] = json!("新动态");
    write(p.p("biliup.json"), &cfg);
    p.fails(&format!("cut 134 publish {next}"));
    fs::write(p.p("biliup.json"), &original_config).unwrap();
    state["uid"] = json!(88);
    server(&state);
    p.fails(&format!("cut 134 publish {next}"));
    state["uid"] = json!(77);
    server(&state);
    p.run("season configure 1/2");
    p.run("season cached --json");
    state["deny_sections"] = json!(true);
    let check = format!("cut 134 retry {next} --check --json");
    let retry = format!("cut 134 retry {next}");
    for stop in 0..4 {
        state["stop_at"] = json!(stop);
        server(&state);
        if stop == 0 || stop == 2 {
            p.fails(&format!("cut 134 publish {next}"));
        } else {
            p.fails(&retry);
        }
        if stop == 0 {
            // A pre-journal installation with a recorded receipt and one
            // unspent attempt. Only this fixture's temporary database is used.
            p.db().execute_batch("PRAGMA foreign_keys=OFF; BEGIN;
                DROP TABLE submission_delivery;
                CREATE TABLE old_attempts(attempt TEXT PRIMARY KEY,version TEXT NOT NULL UNIQUE REFERENCES review_seals(version),
                    uid TEXT NOT NULL,started INTEGER NOT NULL,result TEXT NOT NULL,evidence TEXT,resolved INTEGER);
                INSERT INTO old_attempts SELECT * FROM submission_attempts;
                DROP TABLE submission_attempts;
                ALTER TABLE old_attempts RENAME TO submission_attempts;
                COMMIT;").unwrap();
            p.run("queue --json");
            // The synthetic project has already imported its roster. Changing
            // the launcher input forces a new build, without touching the seal.
            fs::create_dir_all(p.p("live/resources")).unwrap();
            fs::write(p.p("live/resources/members.json"), b"[]").unwrap();
        }
        p.run(&check);
        p.fails(&format!("cut 134 publish {next}"));
        write(p.p("biliup.json"), &cfg);
        p.fails(&check);
        p.fails(&retry);
        p.fails(&format!("cut 134 restore {next}"));
        fs::write(p.p("biliup.json"), &original_config).unwrap();
        if stop == 1 {
            p.run(&format!("cut 134 restore {next}"));
        } else if stop == 2 {
            // Crash the grant after withdrawal. The original attempt must
            // still be the live one on the next read-only inspection.
            p.db()
                .execute_batch(
                    "CREATE TRIGGER interrupt_grant BEFORE INSERT ON uploader_permits
                BEGIN SELECT RAISE(ABORT,'interrupted'); END;",
                )
                .unwrap();
            p.fails(&retry);
            p.db()
                .execute_batch("DROP TRIGGER interrupt_grant")
                .unwrap();
            p.run(&check);
        }
    }
    state["stop_at"] = Value::Null;
    server(&state);
    p.run(&retry);
    p.fails(&retry);
    p.fails(&format!("cut 134 restore {next}"));
    p.fails(&format!("cut 134 publish {next}"));
    state["deny_sections"] = json!(false);
    server(&state);
    p.run(&format!("audit {second_id}"));
    assert_eq!(p.events("upload"), 2);
    p.run(&format!("zone {second_id} --aid 10 --uid 77"));
    p.fails(&format!("zone {second_id} --aid 10 --uid 88"));
    state["item"]["human_type2"]["id"] = json!(999);
    server(&state);
    p.fails(&format!("audit {second_id}"));
    p.fails(&format!("cut 134 verified {second_id}"));
    state["item"]["human_type2"]["id"] = json!(1002);
    state["item"]["creation_statement"]["id"] = json!(1);
    server(&state);
    p.fails(&format!("audit {second_id}"));
    p.fails(&format!("cut 134 verified {second_id}"));
    state["item"]["creation_statement"]["id"] = json!(-1);
    state["item"]["state_desc"] = json!("退稿");
    server(&state);
    p.run(&format!("audit {second_id}"));
    assert!(p.run("queue").contains(&second_id));
    p.run(&format!("rejected revise {second_id}"));
    assert_ne!(p.version(), next);
    p.fails(&format!("cut 134 publish {next}"));
    p.run(&format!("cleanup {second} --apply --offline"));
    let folder = p.p(&p.scalar(&format!(
        "SELECT folder FROM render_versions WHERE version='{next}'"
    )));
    assert!(folder.exists());
    p.run(&format!("rejected abandon {second_id}"));
    // A manual file, symlink or another batch's dependency must never be followed.
    let poster = folder.join("01-改稿/封面.jpg");
    let original = p.p("Source/133.m4a");
    let bytes = fs::read(&original).unwrap();
    let linked = folder.join(".DS_Store");
    symlink(&original, &linked).unwrap();
    let rel = poster.strip_prefix(&p.root).unwrap().to_str().unwrap();
    p.db()
        .execute(
            "INSERT INTO dependencies VALUES(?,7,'133',?)",
            rusqlite::params![batch, rel],
        )
        .unwrap();
    p.run(&format!("cleanup {second} --apply --offline"));
    assert!(poster.exists());
    p.db()
        .execute(
            "DELETE FROM dependencies WHERE batch=? AND path=?",
            rusqlite::params![batch, rel],
        )
        .unwrap();
    p.run(&format!("cleanup {second} --apply --offline"));
    assert!(!poster.exists() && linked.is_symlink());
    assert_eq!(bytes, fs::read(original).unwrap());
    fs::remove_file(&linked).unwrap();
    let preview: Value =
        serde_json::from_str(&p.run(&format!("cleanup {second} --offline --json"))).unwrap();
    fs::write(&linked, b"metadata").unwrap();
    p.cli(
        &[
            "cleanup",
            &second,
            "--offline",
            "--apply",
            "--preview-id",
            preview["preview_id"].as_str().unwrap(),
        ],
        true,
        Value::Null,
    );
    assert_eq!(fs::read(&linked).unwrap(), b"metadata");
    fs::remove_file(&linked).unwrap();
    p.run(&format!("cleanup {second} --apply --offline"));
    assert!(!folder.exists());
    // Cleanup protects the manual original. Even if its owner moves it later,
    // refreshing local media must preserve the completed session and receipt.
    fs::rename(p.p("Source/134.m4a"), p.p("offline.m4a")).unwrap();
    assert!(
        p.run("status 7")
            .lines()
            .any(|line| line.starts_with("134 ") && line.ends_with(" missing done"))
    );
    assert_eq!(
        p.scalar("SELECT edit_status FROM recordings WHERE member_id=7 AND live_id='134' AND source_path IS NULL AND output_dir IS NULL"),
        "done"
    );
    assert!(p.run("posts").contains(&second_id));
    assert_eq!(2, p.events("upload"));
    p.test_account_interval(&mut state);
    p.test_workflow(&mut state);
}

impl Project {
    fn test_topic_review(&self) {
        use sha2::{Digest, Sha256};
        let before = self.events("upload");
        self.media("137", None);
        self.run("settings global keywords add 水果");
        self.run("settings 甲 keywords add 苹果");
        let read = |cmd: &str| serde_json::from_str::<Value>(&self.run(cmd)).unwrap();
        assert_eq!(
            read("settings 8 keywords --json")["keywords"]["member"],
            json!([])
        );
        let mut task = plan("137");
        task["clips"][0]["guests"] = json!([]);
        for title in ["另一个意思", "指代不明"] {
            let mut clip = task["clips"][0].clone();
            clip["title"] = json!(title);
            task["clips"].as_array_mut().unwrap().push(clip);
        }
        task["clips"][0]["guests"] = json!(["8"]);
        task["clips"][0]["lines"][0] = json!([0.15, 0.63, "第一句", null, "8"]);
        task["clips"][1]["lines"][0] = json!([0.15, 0.63, "苹果手机"]);
        write(self.p("topics.json"), &task);
        let direct = "workflow topics.json standalone --publish-all --json";
        assert!(self.fails(direct).contains("analyze"));
        let text = r#"{"start":0,"end":2,"text":"正在讨论新品"}"#;
        fs::write(self.p(".tmp/topics.jsonl"), text).unwrap();
        let digest = Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        self.db()
            .execute(
                "INSERT INTO transcripts VALUES(7,'137','fake','.tmp/topics.jsonl',?,1,1)",
                [digest],
            )
            .unwrap();
        self.db().execute("INSERT INTO keyword_sources SELECT member_id,live_id,digest,'fake' FROM source_revisions WHERE member_id=7 AND live_id='137'",[]).unwrap();
        assert!(self.fails(direct).contains("review_topics"));
        let r = read("plan keywords topics.json --json");
        let clips = &r["clips"];
        assert_eq!(clips[0]["signals"], json!([]));
        assert_eq!(clips[1]["signals"][0]["term"], "苹果");
        let review = ["plan", "keywords", "topics.json", "--review", "--json"];
        let mut rows = json!([
            {"basis":clips[0]["basis"],"verdict":"related","topics":["水果"],"reason":"画面在展示果盘"},
            {"basis":clips[1]["basis"],"verdict":"unrelated","topics":[],"reason":"谈的是手机品牌"},
            {"basis":clips[2]["basis"],"verdict":"uncertain","topics":["苹果"],"reason":"指代不明"}
        ]);
        rows[2]["basis"] = json!("stale");
        self.cli(&review, false, rows.clone());
        assert_eq!(
            read("plan keywords topics.json --json")["clips"][0]["verdict"],
            "unreviewed"
        );
        rows[2]["basis"] = clips[2]["basis"].clone();
        self.cli(&review, true, rows);
        let designs = Connection::open(self.p("data/designs.sqlite3")).unwrap();
        self.run("design use radio 湖面");
        assert_eq!(
            read("plan keywords topics.json --json")["clips"][0]["verdict"],
            "unreviewed"
        );
        designs
            .execute(
                "UPDATE member_designs SET is_default=0 WHERE member_id=7 AND kind='radio'",
                [],
            )
            .unwrap();
        self.db()
            .execute(
                "UPDATE recordings SET member='测试标题' WHERE live_id='137'",
                [],
            )
            .unwrap();
        assert_eq!(
            read("plan keywords topics.json --json")["clips"][0]["verdict"],
            "unreviewed"
        );
        self.db()
            .execute("UPDATE recordings SET member='甲' WHERE live_id='137'", [])
            .unwrap();
        self.run("settings 7 serial");
        let first = read("workflow topics.json standalone --json");
        assert_eq!(first["keyword_check"]["action"], "warn");
        assert_eq!(first["authorization_required"], true);
        let version = self.version();
        assert_eq!(
            read("cut 137 show --json")["keyword_check"]["verdict"],
            "related"
        );
        let publish = format!("cut 137 publish {version} --advance --json");
        self.run("settings 7 direct");
        let colors = Connection::open(self.p("data/support_colors.sqlite3")).unwrap();
        colors
            .execute("DELETE FROM support_colors WHERE member_id=8", [])
            .unwrap();
        assert!(self.fails(&publish).contains("palette_required"));
        fs::write(self.p(".tools/bin/palette"), "#!/bin/sh\necho 08\n").unwrap();
        self.run("color 8");
        assert!(self.fails(&publish).contains("cast_changed"));
        fs::write(self.p(".tools/bin/palette"), "#!/bin/sh\necho 07\n").unwrap();
        self.run("color 8");
        assert!(self.run("cut 137 show --json").contains("warn"));
        self.run("settings 7 serial");
        self.run("settings global keywords add 临时");
        assert!(self.fails(&publish).contains("keyword_review_changed"));
        self.run("settings global keywords remove 临时");
        assert_eq!(self.events("upload"), before);
        self.run(&format!("cut 137 revise {version}"));
        self.run("settings 7 direct");
        let report = read("workflow 137 standalone --publish-all --json");
        assert_eq!(report["completed"], true);
        assert_eq!(report["keyword_skips"][0]["ordinal"], 1);
        assert_eq!(report["keyword_skips"][1]["ordinal"], 3);
        assert_eq!(report["receipts"].as_array().unwrap().len(), 1);
        assert_eq!(report["receipts"][0]["ordinal"], 2);
        assert_eq!(self.events("upload"), before + 1);
        assert_eq!(self.scalar("SELECT CAST(count(*) AS TEXT) FROM submission_attempts JOIN render_versions USING(version) JOIN candidates USING(clip_id) WHERE live_id='137'"),"1");
        self.run("settings global keywords remove 水果");
        self.run("settings 7 keywords remove 苹果");
    }
    fn test_workflow(&self, state: &mut Value) {
        self.run("use 7");
        self.run("account bind 7 77");
        let profile = |cmd: &str| serde_json::from_str::<Value>(&self.run(cmd)).unwrap();
        assert_eq!(profile("settings 7 --json")["profile"]["mode"], "serial");
        self.cli(
            &["settings", "7", "update"],
            true,
            json!({"radio":{"style":"初始","station":"保留"}}),
        );
        self.cli(
            &["settings", "甲", "update"],
            true,
            json!({"radio":{"style":"更新"}}),
        );
        self.cli(
            &["settings", "7", "update"],
            false,
            json!({"radio":{"cookie":"forbidden"}}),
        );
        self.cli(
            &["settings", "7", "update"],
            false,
            json!({"mode":"direct"}),
        );
        self.fails("settings 7 auto");
        assert_eq!(
            profile("profile --json")["profile"]["preferences"]["radio"],
            json!({"style":"更新","station":"保留"})
        );
        self.media("135", None);
        let mut task = plan("135");
        task["clips"][0]["guests"] = json!([]);
        for title in ["续篇", "结尾", "番外"] {
            let mut clip = task["clips"][0].clone();
            clip["title"] = json!(title);
            task["clips"].as_array_mut().unwrap().push(clip);
        }
        // Only the last clip includes a guest. A missing color must stop even
        // the first direct render, with no attempt or progress to reconcile.
        task["clips"][3]["guests"] = json!(["8"]);
        task["clips"][3]["lines"][1] = json!([1.05, 1.65, "第二句", "第二", "8"]);
        self.run("settings 7 direct");
        let direct = "workflow serial.json standalone --publish-all --json";
        let uploads = self.events("upload");
        let renders = self.scalar("SELECT CAST(count(*) AS TEXT) FROM render_versions");
        let mut blocked_title = task.clone();
        blocked_title["clips"][3]["art"] = json!({"topic":"WON-YOUNG"});
        write(self.p("serial.json"), &blocked_title);
        let result: Value = serde_json::from_str(self.fails(direct).trim()).unwrap();
        assert_eq!(result["ordinal"], 4);
        assert_eq!(result["error"], "kpop_name_in_title");
        assert_eq!(self.events("upload"), uploads);
        assert_eq!(
            self.scalar("SELECT CAST(count(*) AS TEXT) FROM render_versions"),
            renders
        );
        let mut incomplete = task.clone();
        incomplete["clips"][0]
            .as_object_mut()
            .unwrap()
            .remove("guests");
        write(self.p("serial.json"), &incomplete);
        assert!(
            self.fails("workflow serial.json standalone --json")
                .contains("guests_unconfirmed")
        );
        assert!(self.fails(direct).contains("guests_unconfirmed"));
        incomplete["clips"][0]["guests"] = json!(["999999"]);
        write(self.p("serial.json"), &incomplete);
        assert!(self.fails(direct).contains("identify_guests"));
        write(self.p("serial.json"), &task);
        let blocked: Value = serde_json::from_str(self.fails(direct).trim()).unwrap();
        assert_eq!(blocked["status"], "needs_input");
        assert_eq!(blocked["error"], "palette_required");
        assert_eq!(blocked["missing_colors"][0]["member_id"], "8");
        assert_eq!(blocked["missing_colors"][0]["ordinals"], json!([4]));
        assert_eq!(self.events("upload"), uploads);
        assert_eq!(
            self.scalar("SELECT CAST(count(*) AS TEXT) FROM render_versions"),
            renders
        );
        self.run("settings 7 serial");
        let before = self.events("upload");
        self.fails("workflow serial.json standalone --publish-all");
        self.fails("workflow serial.json bad");
        let first = profile("workflow serial.json standalone --json");
        assert_eq!(first["authorization_required"], true);
        assert_eq!(first["ordinal"], 1);
        let folder = first["folder"].as_str().unwrap();
        let stored = first["plan"].as_str().unwrap();
        self.run(&format!(
            "preview report {folder} --cuts {stored} --task formal --json"
        ));
        self.fails(&format!(
            "preview report {folder} --cuts serial.json --task formal --json"
        ));
        self.run("preview finish formal --reviewed");
        let version = self.version();
        self.run("settings 甲 direct");
        assert_eq!(profile("settings 8 --json")["profile"]["mode"], "serial");
        assert_eq!(profile("queue --json")["mode"], "direct");
        self.fails("workflow 135 standalone --publish-all");
        assert_eq!(self.events("upload"), before);
        assert_eq!(self.version(), version);
        state["sequence"] = json!(true);
        state["uid"] = json!(77);
        state["item"]["mid"] = json!(77);
        state["item"]["owner"]["mid"] = json!(77);
        write(self.p("state"), state);
        self.run(&format!("cut 135 publish {version} --advance"));
        self.run("account unbind 7");
        self.fails("workflow 135 standalone --publish-all");
        self.run("account bind 7 77");
        assert!(
            self.fails("workflow 135 standalone --publish-all --json")
                .contains("palette_required")
        );
        assert_eq!(self.events("upload"), before + 1);
        // Exercise the real color command against a local picker double.
        use std::os::unix::fs::PermissionsExt;
        let picker = self.p(".tools/bin/palette");
        fs::write(&picker, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&picker, fs::Permissions::from_mode(0o755)).unwrap();
        self.fails("color 8 --json");
        assert!(
            self.fails("workflow 135 standalone --publish-all --json")
                .contains("palette_required")
        );
        fs::write(&picker, "#!/bin/sh\necho 07\n").unwrap();
        self.run("color 8 --json");
        assert_eq!(profile("queue --json")["member_id"], "7");
        self.fails("workflow 135 standalone --publish-all");
        Connection::open(self.p("data/designs.sqlite3"))
            .unwrap()
            .execute(
                "UPDATE member_designs SET is_default=0 WHERE member_id=7 AND kind='radio'",
                [],
            )
            .unwrap();
        // Stop the first run before a render is reserved, keeping only its persisted scope.
        self.db().execute_batch("CREATE TRIGGER stop_render BEFORE INSERT ON render_versions BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        self.fails("workflow 135 standalone --publish-all");
        self.db().execute_batch("DROP TRIGGER stop_render").unwrap();
        let cfg: Value = serde_json::from_slice(&fs::read(self.p("biliup.json")).unwrap()).unwrap();
        let mut changed = cfg.clone();
        changed["dynamic"] = json!("新动态");
        write(self.p("biliup.json"), &changed);
        assert!(
            self.fails("workflow 135 standalone --publish-all --json")
                .contains("direct_scope_changed")
        );
        write(self.p("biliup.json"), &cfg);
        let mut different = task.clone();
        different["clips"][3]["title"] = json!("替换");
        write(self.p("different.json"), &different);
        assert!(
            self.fails("workflow different.json standalone --publish-all --json")
                .contains("direct_scope_changed")
        );
        assert!(
            self.fails("workflow 135 awaiting-season --publish-all --json")
                .contains("direct_scope_changed")
        );
        self.run("account unbind 7");
        self.run("account bind 7 77");
        assert!(
            self.fails("workflow 135 standalone --publish-all --json")
                .contains("direct_scope_changed")
        );
        state["stop_at"] = json!(3);
        write(self.p("state"), state);
        self.fails("workflow 135 awaiting-season --publish-all --reauthorize --json");
        let saved = self.version();
        self.run(&format!("cut 135 retry {saved} --check --json"));
        self.fails(&format!("cut 135 retry {saved}"));
        state["stop_at"] = Value::Null;
        write(self.p("state"), state);
        self.fails(&format!(
            "workflow 135 standalone --publish-all --resume-version {saved} --json"
        ));
        let report = profile(&format!(
            "workflow 135 awaiting-season --publish-all --resume-version {saved} --json"
        ));
        assert_eq!(report["season_reminders"].as_array().unwrap().len(), 1);
        assert_eq!(
            profile("queue --json")["awaiting_seasons"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(self.scalar("SELECT CAST(count(*) AS TEXT) FROM render_cast JOIN posts USING(version) WHERE live_id='135'"),"4");
        assert_eq!(report["completed"], true);
        assert_eq!(report["receipts"].as_array().unwrap().len(), 3);
        assert_eq!(report["receipts"][0]["state"], "rejected");
        assert_eq!(report["receipts"][0]["verified"], false);
        assert_eq!(report["receipts"][1]["state"], "pending");
        assert_eq!(report["receipts"][1]["verified"], true);
        assert_eq!(report["receipts"][2]["ordinal"], 4);
        assert_eq!(report["receipts"][2]["verified"], true);
        assert_eq!(self.scalar("SELECT CAST(count(*) AS TEXT) FROM review_seals WHERE json_extract(snapshot,'$.workflow')='direct'"), "3");
        assert_eq!(
            self.scalar("SELECT edit_status FROM recordings WHERE live_id='135'"),
            "done"
        );
        self.fails("workflow 135 standalone --publish-all");
        assert_eq!(self.events("upload"), before + 4);
        self.test_topic_review();
        let before = before + 1;
        self.media("136", None);
        task["live_id"] = json!("136");
        write(self.p("direct.json"), &task);
        state["uncertain"] = json!(true);
        write(self.p("state"), state);
        let unknown = self.fails("workflow direct.json standalone --publish-all --json");
        assert!(unknown.contains("reconcile_original_account"));
        self.fails("workflow 136 standalone --publish-all");
        self.run("settings 7 serial");
        self.fails("workflow 136 standalone");
        assert_eq!(
            self.scalar("SELECT phase FROM cut_progress WHERE live_id='136'"),
            "submitting"
        );
        assert_eq!(self.events("upload"), before + 5);
    }
    // Independent pending records for the second member. The first one has
    // the first member's original UID, while the second belongs to UID 88.
    fn test_account_interval(&self, state: &mut Value) {
        self.run("use 8");
        let db = self.db();
        let add = |id: &str, uid: &str| {
            db.execute("INSERT INTO candidates(clip_id,batch,member_id,live_id,position,signature,state) VALUES(?1,?1,8,'200',1,'test','posted')",[id]).unwrap();
            db.execute("INSERT INTO render_versions VALUES(?1,?1,'unused')", [id])
                .unwrap();
            let saved = json!({"uid":uid,"member_id":8,"version":id,"title":id,"config":{"tid":137,"human_type2":1002,"statement":"无需标注"}});
            db.execute(
                "INSERT INTO review_seals VALUES(?,?,?,0)",
                rusqlite::params![id, uid, saved.to_string()],
            )
            .unwrap();
            db.execute("INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,aid,title,submitted,season_ok) VALUES(?1,?2,8,'200',?1,?1,'11',?1,0,1)",[id,uid]).unwrap();
        };
        let respond = |state: &mut Value, uid: i64, id: &str| {
            state["uid"] = json!(uid);
            let item = &mut state["item"];
            item["state_desc"] = json!("审核中");
            item["mid"] = json!(uid);
            item["owner"]["mid"] = json!(uid);
            item["aid"] = json!(11);
            item["title"] = json!(id);
            item["bvid"] = json!(id);
            write(self.p("state"), state);
        };
        let first = &format!("BV1{:09}", 3);
        let other = &format!("BV1{:09}", 4);
        let before = self.events("session");
        add(first, "77");
        self.run("audit pending");
        assert_eq!(self.events("session"), before);
        add(other, "88");
        respond(state, 88, other);
        self.run("audit pending");
        assert_eq!(self.events("session"), before + 1);
        assert_eq!(
            self.scalar(&format!("SELECT state FROM posts WHERE bvid='{other}'")),
            "pending"
        );
        respond(state, 77, first);
        db.execute(
            "UPDATE account_queries SET checked=checked-300 WHERE uid='77'",
            [],
        )
        .unwrap();
        self.run("audit pending");
        self.run("audit pending");
        assert_eq!(self.events("session"), before + 2);
        self.run(&format!("audit {first}"));
        assert_eq!(self.events("session"), before + 3);
        db.execute(
            "UPDATE account_queries SET checked=checked-301 WHERE uid='77'",
            [],
        )
        .unwrap();
        self.run(&format!("audit {first}"));
        self.run("audit pending");
        assert_eq!(self.events("session"), before + 5);
    }
}

#[test]
fn upgrade() {
    let p = Project::new();
    invoke(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&p.root),
        true,
        &[],
    );
    let rules = b"# personal\r\n/data/\r\n/Config/\r\n!/Config/\r\n!biliup.json";
    fs::write(p.p(".gitignore"), rules).unwrap();
    fs::write(p.p("README.md"), b"notes").unwrap();
    p.install(&["--files-only"], true);
    let state: Value = serde_json::from_str(&p.install(&["--files-only", "--json"], true)).unwrap();
    assert_eq!(state["status"], "ok");
    let ignored = fs::read(p.p(".gitignore")).unwrap();
    assert!(ignored.starts_with(rules));
    p.install(&["--protect-git"], true);
    assert_eq!(ignored, fs::read(p.p(".gitignore")).unwrap());
    assert_eq!(fs::read(p.p("README.md")).unwrap(), b"notes");
    let cfg = b"{\"only_self\":true}";
    fs::write(p.p("biliup.json"), cfg).unwrap();
    let unknown = p.p(".tools/single_zone");
    fs::copy(p.p("idolcut"), &unknown).unwrap();
    let initial = fs::read(&unknown).unwrap();
    p.install(&["--build"], false);
    assert_eq!(fs::read(&unknown).unwrap(), initial);
    fs::remove_file(unknown).unwrap();
    let old = fs::read(p.p("idolcut")).unwrap();
    let customized = [old.as_slice(), b"\n# local change\n"].concat();
    fs::write(p.p("idolcut"), &customized).unwrap();
    for local in ["live/src/replay.rs", "Designs/scenes.rs"] {
        fs::OpenOptions::new()
            .append(true)
            .open(p.p(local))
            .unwrap()
            .write_all(b"\n// local\n")
            .unwrap();
    }
    let upstream = p.skill.join("templates/project/idolcut");
    fs::OpenOptions::new()
        .append(true)
        .open(upstream)
        .unwrap()
        .write_all(b"\n# upstream\n")
        .unwrap();
    p.install(&["--build"], false);
    assert_eq!(fs::read(p.p("idolcut")).unwrap(), customized);
    let merged = [customized.as_slice(), b"\n# upstream\n"].concat();
    fs::write(p.p("idolcut"), &merged).unwrap();
    p.install(&["--build", "--merged", "idolcut"], true);
    let base = p.skill.join("templates/project/live/src/main.rs");
    let orig = fs::read(&base).unwrap();
    let installed = fs::read(p.p("live/src/main.rs")).unwrap();
    let previous = fs::read(p.p(".tools/templates.json")).unwrap();
    let binary = fs::read(p.p(".tools/bin/live")).unwrap();
    fs::write(&base, b"compile_error!(\"rollback\");").unwrap();
    p.install(&["--upgrade"], false);
    assert_eq!(installed, fs::read(p.p("live/src/main.rs")).unwrap());
    assert_eq!(previous, fs::read(p.p(".tools/templates.json")).unwrap());
    assert_eq!(binary, fs::read(p.p(".tools/bin/live")).unwrap());
    assert!(!p.p(".tmp/rollback").exists());
    fs::write(base, orig).unwrap();
    p.install(&["--build"], true);
    assert_eq!(fs::read(p.p("idolcut")).unwrap(), merged);
    // ZIP timestamps are fixed. A stale binary must never count as a successful upgrade.
    let shared = p.skill.join("templates/project/live/src/audit.rs");
    let body = fs::read(&shared).unwrap();
    fs::write(&shared, b"compile_error!(\"shared\");").unwrap();
    fs::File::options()
        .write(true)
        .open(&shared)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(315532800))
        .unwrap();
    let baseline = fs::read(p.p(".tools/bin/live")).unwrap();
    p.fails("--help");
    assert_eq!(baseline, fs::read(p.p(".tools/bin/live")).unwrap());
    p.install(&["--build"], false);
    assert_eq!(baseline, fs::read(p.p(".tools/bin/live")).unwrap());
    fs::write(shared, body).unwrap();
    p.install(&["--build"], true);
    // A separate Cargo target is used for replacement. Exercise the documented
    // entry point against a backdated upgrade without invoking the uploader.
    let build_replace = |ok| {
        invoke(
            Command::new("sh").current_dir(&p.root).args([
                "uploader/build.sh",
                "--replace",
                "--offline",
            ]),
            ok,
            &[],
        )
    };
    build_replace(true);
    let replace = p.skill.join("scripts/uploader/replace.rs");
    let src = fs::read(&replace).unwrap();
    fs::write(&replace, b"compile_error!(\"stale replacement\");").unwrap();
    fs::File::options()
        .write(true)
        .open(&replace)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(315532800))
        .unwrap();
    assert!(build_replace(false).contains("stale replacement"));
    fs::write(&replace, src).unwrap();
    build_replace(true);
    assert_eq!(fs::read(p.p("biliup.json")).unwrap(), cfg);
    for local in ["live/src/replay.rs", "Designs/scenes.rs"] {
        assert!(fs::read(p.p(local)).unwrap().ends_with(b"// local\n"));
    }
    // An old workspace can have the previous manifest without the new manifest.
    let weight = p.p(".tools/models/model.int8.onnx");
    fs::write(&weight, b"truncated").unwrap();
    p.install(&["--media"], false);
    assert_eq!(fs::read(weight).unwrap(), b"truncated");
    let old = p.p(".tools/template-state.json");
    let mut manifest: Value = serde_json::from_slice(&previous).unwrap();
    let mut obsolete = String::from("archived generic template");
    use sha2::{Digest, Sha256};
    manifest["submit.py"] = json!(
        Sha256::digest(obsolete.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let retired = [
        "live/src/members.rs",
        "live/src/media.rs",
        "live/src/setup.rs",
    ];
    for module in retired {
        manifest[module] = manifest["submit.py"].clone();
        fs::write(p.p(module), &obsolete).unwrap();
    }
    write(&old, &manifest);
    fs::remove_file(p.p(".tools/templates.json")).unwrap();
    fs::write(p.p("submit.py"), &obsolete).unwrap();
    p.install(&["--files-only"], true);
    assert!(p.p("submit.py").exists());
    p.install(&["--upgrade"], true);
    assert!(!p.p("submit.py").exists() && !old.exists());
    assert!(retired.iter().all(|module| !p.p(module).exists()));
    obsolete.push('!');
    fs::write(p.p("submit.py"), &obsolete).unwrap();
    fs::rename(p.p(".tools/templates.json"), old).unwrap();
    p.install(&["--upgrade"], false);
    assert_eq!(fs::read_to_string(p.p("submit.py")).unwrap(), obsolete);
    let journal = p.p(".tmp/rollback");
    fs::create_dir(&journal).unwrap();
    let note = p.p("README.md");
    fs::write(&note, b"manual edit").unwrap();
    let link = fs::read_link(p.p(".tools/snh48-live-cut")).unwrap();
    write(
        journal.join("manifest"),
        &json!({"project":"snh48-live-cut","link":link,"files":{"README.md":null},"after":{"README.md":"unexpected"}}),
    );
    assert!(p.install(&["--upgrade"], false).contains("保留现场"));
    assert_eq!(fs::read(&note).unwrap(), b"manual edit");
    fs::remove_dir_all(journal).unwrap();
    let foreign = p.p("Config/note");
    fs::write(&foreign, b"manual").unwrap();
    fs::create_dir(p.p(".tmp/rollback")).unwrap();
    write(
        p.p(".tmp/rollback/manifest"),
        &json!({"project":"snh48-live-cut","files":{"Config/note":null}}),
    );
    p.install(&["--upgrade"], false);
    assert_eq!(fs::read(foreign).unwrap(), b"manual");
    invoke(
        Command::new("git")
            .args(["add", "-f", "--", "Config/note"])
            .current_dir(&p.root),
        true,
        &[],
    );
    assert!(p.install(&["--protect-git"], false).contains("跟踪"));
    fs::remove_file(p.p(".gitignore")).unwrap();
    symlink(p.p("Config/note"), p.p(".gitignore")).unwrap();
    p.install(&["--protect-git"], false);
    assert_eq!(fs::read(p.p("Config/note")).unwrap(), b"manual");
}
