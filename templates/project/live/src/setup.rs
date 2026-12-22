//! 离线准备成员名册并检查本机配置。有效期由实际的清单与 B 站只读查询确认。
use super::*;

pub fn databases(root: &Path) -> Result<()> {
    let mut db = designs::open(root)?;
    if BUNDLED.is_some()
        || root.join("data/members.sqlite3").try_exists()?
        || root.join("live/resources/members.json").try_exists()?
    {
        let roster = members::local(root)?;
        profile::seed_designs(root, &roster, &mut db)?;
        println!("成员名册已就绪");
    } else {
        println!("成员名册待导入，请按名册指南执行 members init");
    }
    profile::colors(root)?;
    recordings::open(root)?;
    println!("配色、成员创意、录播与处理进度库已就绪");
    Ok(())
}

pub fn check(root: &Path, scope: Option<&str>) -> Result<()> {
    ensure!(
        matches!(
            scope,
            None | Some("local" | "replay" | "transcribe" | "publish" | "season")
        ),
        "请指定 local、replay、transcribe、publish 或 season"
    );
    let wants = |task: &str| scope.is_none_or(|s| s == task);
    let accounts_needed = wants("publish") || wants("season");
    databases(root)?;
    reply::put(json!({"capabilities":[],"missing":[],"credentials_verified":false}));
    let mut checks = std::collections::BTreeMap::new();
    let mut report = |key: &str, ok: bool| {
        checks.insert(key.to_owned(), ok);
        reply::append("capabilities", json!({"name":key,"ready":ok}));
        if !ok {
            reply::append("missing", json!(key));
        }
    };

    let required = [
        ("直播 Token", root.join(TOKEN)),
        ("本地成员库", root.join("data/members.sqlite3")),
        ("合集工具", root.join(".tools/biliup")),
        ("投稿工具", root.join(".tools/upload")),
        ("原生转录工具", root.join(".tools/speech/speech")),
        ("色卡工具", root.join(".tools/bin/palette")),
        ("转录模型", root.join(".tools/models/model.int8.onnx")),
        ("词表", root.join(".tools/models/tokens.txt")),
    ];
    let mut ready = true;
    if wants("replay") {
        ready = !REPLAY_SOURCE.contains("IDOLCUT_REPLAY_NOT_CONFIGURED");
        report("replay_adapter", ready);
    }
    let font = wants("local") && render::available_font(root);
    if wants("local") {
        report("chinese_font", font);
        ready &= font;
    }
    for (program, args) in [
        ("ffmpeg", &["-version"][..]),
        ("ffprobe", &["-version"][..]),
        (".tools/bin/palette", &["--check"][..]),
        (".tools/speech/speech", &["--check"][..]),
        (
            ".tools/upload",
            &[
                "--tid=137",
                r#"--extra-fields={"human_type2":1002}"#,
                "preview.mp4",
            ][..],
        ),
        (".tools/biliup", &["--version"][..]),
    ] {
        let needed = match program {
            "ffmpeg" | "ffprobe" => wants("local") || wants("transcribe"),
            ".tools/bin/palette" => scope.is_none(),
            ".tools/speech/speech" => wants("transcribe"),
            ".tools/upload" => wants("publish"),
            _ => wants("season"),
        };
        if !needed {
            continue;
        }
        let ok = (program != ".tools/upload" || posting::uploader(root).is_ok())
            && (!program.starts_with(".tools/") || ledger::tool(root, program).is_ok())
            && Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .output()
                .is_ok_and(|o| o.status.success());
        report(program, ok);
        if !ok {
            println!("{program} 未通过本地启动检查");
        }
        ready &= ok;
    }
    if wants("replay") && REPLAY_SOURCE.contains("IDOLCUT_REPLAY_NOT_CONFIGURED") {
        println!("尚未接入回放，见技能 references/replay.md");
    }
    for (name, path) in required {
        let needed = match name {
            "直播 Token" => wants("replay"),
            "本地成员库" => true,
            "合集工具" => wants("season"),
            "投稿工具" => wants("publish"),
            "色卡工具" => scope.is_none(),
            _ => wants("transcribe"),
        };
        if !needed {
            continue;
        }
        let ok = path
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
        let ok = ok
            && !path.is_symlink()
            && if let Some((_, hash)) = model::WEIGHTS.iter().find(|(f, _)| path.ends_with(f)) {
                model::check(&path, hash).is_ok()
            } else {
                true
            };
        report(name, ok);
        println!("{name}  {}", if ok { "已找到" } else { "缺失或为空" });
        ready &= ok;
    }
    let owners = if accounts_needed {
        account::available()?
    } else {
        vec![]
    };
    if accounts_needed {
        let accounts = account::directory()?;
        let has_login = !owners.is_empty();
        println!(
            "B 站登录文件  {}",
            if has_login {
                "已找到"
            } else {
                "缺失或尚未按 UID 登记"
            }
        );
        if accounts.join("cookies.json").is_file() && !has_login {
            println!("已有旧登录，可执行 account import-legacy 后绑定");
        }
        report("authenticated_profile_present", has_login);
        ready &= has_login;
    }
    if scope != Some("replay") {
        match profile::current(root) {
            Ok(member) => {
                report("current_member", true);
                let profile = profile::brief(root, &member)?;
                reply::put(json!({"member_id":profile["member_id"],"mode":profile["mode"]}));
                println!("当前成员制作模式 {}", profile["mode"]);
                if accounts_needed {
                    let bound = profile["account_uid"]
                        .as_str()
                        .is_some_and(|uid| owners.iter().any(|id| id == uid));
                    report("member_binding", bound);
                    if !bound {
                        println!("当前成员尚未绑定可用投稿账号");
                        ready = false;
                    }
                }
                if wants("local") {
                    report("member_palette", profile["color"].is_string());
                    if profile["color"].is_string() {
                        println!("当前成员及应援色已设置");
                    } else {
                        println!(
                            "{}",
                            profile["color_notice"]
                                .as_str()
                                .unwrap_or("待确认当前成员的应援色")
                        );
                        ready = false;
                    }
                }
            }
            Err(_) => {
                report("current_member", false);
                println!("待核对首位成员和应援色，提供姓名后点选24色");
                ready = false;
            }
        }
    }
    if wants("publish") {
        let config = posting::preview(root, &["--check-config"]);
        report("publishing_settings", config.is_ok());
        if let Err(error) = config {
            println!("{error}");
            println!("待核实投稿配置，请检查项目入口和上述提示");
            ready = false;
        }
    }
    let ok = |k: &str| checks.get(k) == Some(&true);
    let (replay, local, transcribe, publish, season) = domain::readiness(domain::SetupChecks {
        roster: ok("本地成员库"),
        current: ok("current_member"),
        adapter: ok("replay_adapter"),
        token: ok("直播 Token"),
        media: ok("ffmpeg") && ok("ffprobe"),
        palette: ok("member_palette"),
        font,
        speech: ok(".tools/speech/speech") && ok("转录模型") && ok("词表"),
        binding: ok("member_binding"),
        uploader: ok(".tools/upload"),
        config: ok("publishing_settings"),
        season: ok(".tools/biliup"),
    });
    let mut tasks = json!({});
    for (task, available) in [
        ("local", local),
        ("replay", replay),
        ("transcribe", transcribe),
        ("publish", publish),
        ("season", season),
    ] {
        if wants(task) {
            tasks[task] = json!(available);
            println!("{task}  {available}");
            ready &= available;
        }
    }
    reply::put(json!({"readiness":tasks,"scope":scope.unwrap_or("all"),"ready":ready}));
    println!("已检查本地设置，未验证账号或凭据有效期，未执行投稿。");
    if !ready {
        reply::put(
            json!({"status":"needs_input","error":"setup_incomplete","next":"configure_locally"}),
        );
    }
    ensure!(ready, "请按初始化说明补齐缺项");
    Ok(())
}
