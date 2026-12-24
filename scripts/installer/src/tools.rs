use super::*;
fn compile(dir: &Path, name: &str, online: bool, native: Option<&Path>) -> Result<PathBuf> {
    let mut cargo = Command::new("cargo");
    if matches!(name, "palette" | "speech")
        && Command::new("rustup")
            .args(["which", "--toolchain", "1.100.1", "rustc"])
            .output()
            .is_ok_and(|r| r.status.success())
    {
        cargo.arg("+1.100.1");
    }
    let target = safe(&format!(".tmp/{name}"))?;
    cargo
        .args([
            "build",
            "--quiet",
            "--locked",
            "--bin",
            name,
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target);
    if !online {
        cargo.arg("--offline");
    }
    if let Some(dir) = native {
        cargo.env("SHERPA_ONNX_LIB_DIR", dir);
    }
    if name == "live" {
        let key = Command::new("./idolcut").arg("--source-key").output()?;
        ensure!(key.status.success(), "无法核实构建摘要");
        cargo.env(
            "IDOLCUT_SOURCES",
            std::str::from_utf8(&key.stdout)?.trim_end(),
        );
    }
    if name == "upload" {
        let key = Command::new("sh")
            .arg(dir.join("build.sh"))
            .arg("--source-key")
            .output()?;
        ensure!(
            key.status.success() && !key.stdout.is_empty(),
            "无法核实投稿源码"
        );
        cargo.env("CARGO_PROFILE_DEV_DEBUG", "0").env(
            "IDOLCUT_SOURCES",
            std::str::from_utf8(&key.stdout)?.trim_end(),
        );
    }
    ensure!(
        cargo.status()?.success(),
        "构建 {name} 失败，请检查 Rust 工具链和缓存"
    );
    Ok(target.join("debug").join(name))
}
fn install(dir: &Path, name: &str, online: bool, dst: &str) -> Result<()> {
    let bin = compile(dir, name, online, None)?;
    write(dst, &fs::read(bin)?, 0o755)
}

// Independent roster setup must not unpack a project, replace its link or
// overwrite an existing program. The caller holds the project install lock.
pub fn roster_only(skill: &Path, online: bool) -> Result<()> {
    let dir = safe(".tools/bin")?;
    let dst = safe(".tools/bin/roster")?;
    let link = Path::new(LINK);
    let linked = link.is_symlink() || link.try_exists()?;
    if linked {
        ensure!(link.canonicalize()? == skill, "请核对现有技能链接");
    }
    let bin = compile(&skill.join("templates/roster"), "roster", online, None)?;
    let built = fs::read(bin)?;
    if dst.try_exists()? {
        let meta = dst.symlink_metadata()?;
        ensure!(
            meta.is_file()
                && meta.nlink() == 1
                && meta.permissions().mode() & 0o111 != 0
                && domain::editing::same_bytes(&built, &fs::read(&dst)?),
            "已有名册工具与本次构建不一致，保留原文件"
        );
    } else {
        fs::create_dir_all(&dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        temp.write_all(&built)?;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))?;
        temp.as_file().sync_all()?;
        temp.persist_noclobber(dst)?;
    }
    if !linked {
        symlink(skill, link)?;
    }
    report(json!({"roster":".tools/bin/roster"}));
    Ok(())
}

pub fn build(skill: &Path, online: bool, uploader: bool, dev: bool) -> Result<()> {
    if !dev {
        install(
            &skill.join("templates/roster"),
            "roster",
            online,
            ".tools/bin/roster",
        )?;
    }
    install(Path::new("live"), "live", online, ".tools/bin/live")?;
    if uploader {
        install(
            &skill.join("scripts/uploader"),
            "upload",
            online,
            ".tools/upload",
        )?;
        let probe = Command::new(".tools/upload")
            .arg("--permit-version")
            .output()?;
        ensure!(
            probe.status.success() && probe.stdout == b"upload-v3+nav+stages\n",
            "投稿工具授权协议不兼容"
        );
        ensure!(
            Command::new(".tools/upload")
                .args([
                    "--tid=137",
                    r#"--extra-fields={"human_type2":1002}"#,
                    "preview.mp4"
                ])
                .output()?
                .status
                .success(),
            "上传器未通过本地预检"
        );
    }
    let help = Command::new("./idolcut").arg("--help").output()?;
    let text = String::from_utf8(help.stdout)?;
    ensure!(
        help.status.success()
            && [
                "db init",
                "render --next",
                "export --local-only",
                "account bind",
                "plan amend",
                "submit --check-config"
            ]
            .iter()
            .all(|k| text.contains(k)),
        "命令入口验证失败"
    );
    for args in [["account", "--help"], ["db", "init"]] {
        ensure!(
            Command::new("./idolcut")
                .env("IDOLCUT_INSTALL_CHECK", "1")
                .args(args)
                .stdout(if structured() {
                    Stdio::null()
                } else {
                    Stdio::inherit()
                })
                .status()?
                .success(),
            "初始化核查失败"
        );
    }
    Ok(())
}
pub fn palette(skill: &Path, online: bool) -> Result<()> {
    install(
        &skill.join("scripts/palette"),
        "palette",
        online,
        ".tools/bin/palette",
    )
}

fn fetch(url: &str, path: &Path, online: bool) -> Result<()> {
    ensure!(online, "离线模式缺少工具包，请提供本地文件或允许 --online");
    ensure!(
        Command::new("curl")
            .args([
                "-q",
                "-fsSL",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "900",
                "-o"
            ])
            .arg(path)
            .arg(url)
            .status()?
            .success(),
        "未能下载工具包"
    );
    Ok(())
}
fn extract(archive: &Path, member: &str, dst: &Path) -> Result<()> {
    let file = fs::File::create_new(dst)?;
    ensure!(
        Command::new("tar")
            .arg("-xOf")
            .arg(archive)
            .arg(member)
            .stdout(Stdio::from(file))
            .status()?
            .success()
            && dst.metadata()?.len() > 0,
        "不能解包 {member}"
    );
    Ok(())
}
pub fn bili(opt: &Options) -> Result<()> {
    let dest = safe(".tools/biliup")?;
    if dest.try_exists()? {
        ensure!(
            dest.is_file()
                && dest.metadata()?.len() > 0
                && dest.metadata()?.permissions().mode() & 0o111 != 0,
            "已有登录工具不可执行，保留原文件"
        );
        return Ok(());
    }
    let key = format!("{}-{}", env::consts::ARCH, env::consts::OS);
    let sha = match key.as_str() {
        "aarch64-macos" => "49fd2c5c9aa32365838695310cb7892ce4c62be94bceb6e728abce4264789488",
        "aarch64-linux" => "b7750b66eaf801899a3b89a693efe62f09f492a72fafe265ff0fe3f4b6fe681d",
        "x86_64-linux" => "1dd2d1c6128923e11210328f3cc0d07d2360cc02d506358b06b8a8605f6a33e5",
        _ => bail!("请核对当前系统的 biliup 发布包"),
    };
    let tmp = tempfile::tempdir_in(".tmp")?;
    let name = format!("biliupR-v1.3.8-{key}");
    let mut archive = tmp.path().join("bili.tar.xz");
    if let Some(path) = &opt.archive {
        archive = path.canonicalize()?
    } else {
        fetch(
            &format!("https://github.com/biliup/biliup/releases/download/v1.3.8/{name}.tar.xz"),
            &archive,
            opt.online,
        )?;
    }
    model::check(&archive, sha)?;
    for f in ["THIRD-PARTY-NOTICES.txt", "biliup"] {
        let dst = safe(&format!(".tools/{f}"))?;
        let path = tmp.path().join(f);
        extract(&archive, &format!("{name}/{f}"), &path)?;
        if f == "biliup" {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?
        }
        if !dst.try_exists()? {
            fs::hard_link(path, dst)?;
        }
    }
    Ok(())
}
fn weights(online: bool) -> Result<()> {
    let dir = safe(".tools/models")?;
    if model::WEIGHTS
        .iter()
        .any(|(name, _)| dir.join(name).exists() || dir.join(name).is_symlink())
    {
        return model::verify(&dir);
    }
    const NAME: &str = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17";
    let temp = tempfile::tempdir_in(".tmp")?;
    let archive = temp.path().join("model.tar.bz2");
    fetch(
        &format!(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/{NAME}.tar.bz2"
        ),
        &archive,
        online,
    )?;
    model::check(
        &archive,
        "7d1efa2138a65b0b488df37f8b89e3d91a60676e416f515b952358d83dfd347e",
    )?;
    for (name, _) in model::WEIGHTS {
        extract(&archive, &format!("{NAME}/{name}"), &temp.path().join(name))?;
    }
    model::verify(temp.path())?;
    fs::create_dir_all(&dir)?;
    for (name, _) in model::WEIGHTS {
        fs::hard_link(temp.path().join(name), dir.join(name))?;
    }
    Ok(())
}
pub fn media(skill: &Path, online: bool) -> Result<()> {
    weights(online)?;
    let (platform, digest) = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => (
            "osx-arm64-shared-no-tts",
            "2862e2cbd00c5a94e1a939b48f56b9d15f3a7361535e63deb92937d1928539b5",
        ),
        ("macos", "x86_64") => (
            "osx-x64-shared-no-tts",
            "103ce1db60b4e30a4b2c52a9c852f8fb3c3376ebe808eff69f6063cd2bc377a4",
        ),
        ("linux", "x86_64") => (
            "linux-x64-shared-no-tts",
            "dcf27991f0c4becbc631087df6bb7459ebd9a87cbf7d92d5fbd4c77a7ba61293",
        ),
        ("linux", "aarch64") => (
            "linux-aarch64-shared-cpu",
            "1d2aa0aa974438cca101bb7cbf54995bf305ac0f6992d058f2b3fe29b5c2008c",
        ),
        _ => bail!("需要当前平台的原生语音运行库"),
    };
    let name = format!("sherpa-onnx-v2.0.4-{platform}-lib");
    let dir = safe(".tools/speech")?;
    fs::create_dir_all(&dir)?;
    let archive = safe(".tools/speech/native.tar.bz2")?;
    let tmp = tempfile::tempdir_in(".tmp")?;
    if !archive.exists() {
        let download = tmp.path().join("native.tar.bz2");
        fetch(
            &format!(
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.4/{name}.tar.bz2"
            ),
            &download,
            online,
        )?;
        model::check(&download, digest)?;
        fs::hard_link(download, &archive)?;
    }
    model::check(&archive, digest)?;
    let source = tmp.path().canonicalize()?;
    ensure!(
        Command::new("tar")
            .arg("-xf")
            .arg(archive)
            .arg("-C")
            .arg(&source)
            .status()?
            .success(),
        "原生库解包失败"
    );
    let lib = source.join(name).join("lib");
    let bin = compile(&skill.join("scripts/speech"), "speech", online, Some(&lib))?;
    for item in fs::read_dir(lib)? {
        let item = item?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("库名无效"))?;
        if name.starts_with("libonnxruntime") || name.starts_with("libsherpa-onnx-c-api") {
            write(
                &format!(".tools/speech/{name}"),
                &fs::read(item.path())?,
                0o755,
            )?;
        }
    }
    write(".tools/speech/speech", &fs::read(bin)?, 0o755)?;
    println!("已核验模型和词表，已构建原生转录工具");
    Ok(())
}
