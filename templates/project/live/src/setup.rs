//! 离线准备成员名册并检查本机配置。有效期由实际的清单与 B 站只读查询确认。
use super::*;

pub fn databases(root: &Path) -> Result<()> {
    let mut db = designs::open(root)?;
    if root.join("data/members.sqlite3").try_exists()?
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

pub fn check(root: &Path) -> Result<()> {
    databases(root)?;
    reply::put(json!({"capabilities":[],"missing":[],"credentials_verified":false}));
    let report = |key: &str, ok: bool| {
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
    let mut ready = !REPLAY_SOURCE.contains("IDOLCUT_REPLAY_NOT_CONFIGURED");
    report("replay_adapter", ready);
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
    if REPLAY_SOURCE.contains("IDOLCUT_REPLAY_NOT_CONFIGURED") {
        println!("尚未接入回放，见技能 references/replay.md");
    }
    for (name, path) in required {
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
    let accounts = account::directory()?;
    let owners = account::available()?;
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
    match profile::current(root) {
        Ok(member) => {
            let profile = profile::brief(root, &member)?;
            if !profile["account_uid"]
                .as_str()
                .is_some_and(|uid| owners.iter().any(|id| id == uid))
            {
                report("member_binding", false);
                println!("当前成员尚未绑定可用投稿账号");
                ready = false;
            }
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
        Err(_) => {
            report("current_member", false);
            println!("待核对首位成员和应援色，提供姓名后点选24色");
            ready = false;
        }
    }
    if let Err(error) = posting::preview(root, &["--check-config"]) {
        report("publishing_settings", false);
        println!("{error}");
        println!("待核实投稿配置，请检查项目入口和上述提示");
        ready = false;
    }
    println!("已检查本地设置，未验证账号或凭据有效期，未执行投稿。");
    if !ready {
        reply::put(
            json!({"status":"needs_input","error":"setup_incomplete","next":"configure_locally"}),
        );
    }
    ensure!(ready, "请按初始化说明补齐缺项");
    Ok(())
}
