use super::*;
const MARKER: &str = ".idolcut-project";
const STATE: &str = ".tools/templates.json";
const OLD: &str = ".tools/template-state.json";
const LOCAL: [&str; 3] = ["biliup.json", "Designs/scenes.rs", "live/src/replay.rs"];
const JOURNAL: &str = ".tmp/rollback";
const TOOLS: [&str; 3] = [".tools/bin/live", ".tools/bin/roster", ".tools/upload"];
use crate::integrity::hash;
const LEGACY: &str = ".tools/single_zone";
const CACHE: &str = ".tmp/zone/target";
fn legacy_path(name: &str) -> bool {
    if name == LEGACY {
        return true;
    }
    ["debug", "release"].iter().any(|profile| {
        let prefix = format!("{CACHE}/{profile}/");
        name.strip_prefix(&prefix).is_some_and(|part| {
            part == "single_zone"
                || part
                    .strip_prefix("deps/single_zone-")
                    .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        })
    })
}
// Only inspect the old installer destinations. Never execute an unidentified binary.
fn legacy_uploaders() -> Result<BTreeMap<String, String>> {
    let mut paths = vec![LEGACY.to_owned()];
    for profile in ["debug", "release"] {
        let dir = format!("{CACHE}/{profile}");
        paths.push(format!("{dir}/single_zone"));
        let deps = safe(&format!("{dir}/deps"))?;
        if deps.try_exists()? {
            for entry in fs::read_dir(deps)? {
                let name = entry?.path().to_string_lossy().into_owned();
                if legacy_path(&name) {
                    paths.push(name);
                }
            }
        }
    }
    let mut found = BTreeMap::new();
    for name in paths {
        let path = safe(&name)?;
        if !path.try_exists()? {
            continue;
        }
        let meta = path.metadata()?;
        ensure!(
            meta.is_file() && meta.nlink() == 1,
            "旧上传器路径异常，未改动 {name}"
        );
        if meta.permissions().mode() & 0o111 == 0 {
            continue;
        }
        let bytes = fs::read(&path)?;
        ensure!(
            matches!(
                bytes.get(..4),
                Some(b"\xcf\xfa\xed\xfe" | b"\xfe\xed\xfa\xcf" | b"\xca\xfe\xba\xbe" | b"\x7fELF")
            ) && [b"single_zone.rs".as_slice(), b"human_type2", b"user-cookie"]
                .iter()
                .all(|sig| bytes.windows(sig.len()).any(|w| w == *sig)),
            "旧入口无法识别，保留原件。请核实并将其移出可执行路径 {name}"
        );
        found.insert(name, hash(&bytes));
    }
    // The old shell installer copied the debug binary verbatim.
    if let (Some(installed), Some(built)) = (
        found.get(LEGACY),
        found.get(&format!("{CACHE}/debug/single_zone")),
    ) {
        ensure!(
            installed == built,
            "旧上传器与历史构建不一致，保留原件，请核实后再升级"
        );
    }
    Ok(found)
}
fn retire(old: &BTreeMap<String, String>) -> Result<()> {
    for (name, digest) in old {
        let path = safe(name)?;
        let dir = safe(".tools/retired")?;
        fs::create_dir_all(&dir)?;
        let archive = safe(&format!(".tools/retired/{digest}.bin"))?;
        let bytes = fs::read(&path)?;
        ensure!(hash(&bytes) == *digest, "旧工具已被修改");
        if !archive.try_exists()? {
            let mut saved = tempfile::NamedTempFile::new_in(&dir)?;
            saved.write_all(&bytes)?;
            saved.as_file().sync_all()?;
            saved.persist_noclobber(&archive)?;
        }
        let meta = archive.metadata()?;
        ensure!(
            meta.is_file()
                && meta.nlink() == 1
                && meta.permissions().mode() & 0o111 == 0
                && hash(&fs::read(&archive)?) == *digest,
            "旧工具隔离备份不符"
        );
        intent(name, Value::Null)?;
        ensure!(image(name)? == json!(digest), "旧工具已变化");
        fs::remove_file(path)?;
        println!("已停用 {name}，原文件保留在 {}", archive.display());
    }
    Ok(())
}
type Files = BTreeMap<String, Vec<u8>>;
fn templates(skill: &Path) -> Result<Files> {
    let mut files = Files::new();
    let mut add = |name: &str, source: &str| -> Result<()> {
        let path = skill.join(source);
        ensure!(
            path.canonicalize()? == path && path.is_file(),
            "模板路径异常 {source}"
        );
        files.insert(name.into(), fs::read(path)?);
        Ok(())
    };
    for name in [
        "idolcut",
        "Setup.command",
        "BilibiliLogin.command",
        "README.md",
        "README.en.md",
        "Designs/scenes.rs",
        "live/Cargo.toml",
        "live/Cargo.lock",
        "live/src/main.rs",
        "live/src/replay.rs",
        "live/src/members.rs",
        "live/src/media.rs",
        "live/src/setup.rs",
    ] {
        add(name, &format!("templates/project/{name}"))?;
    }
    add("biliup.json", "references/example.json")?;
    add("LICENSE.snh48-live-cut", "LICENSE")?;
    add("uploader/LICENSE", "scripts/uploader/LICENSE")?;
    add("uploader/ORIGIN.md", "scripts/uploader/ORIGIN.md")?;
    add("uploader/build.sh", "templates/project/uploader/build.sh")?;
    let base = "../../.tools/snh48-live-cut/";
    let mut main =
        String::from_utf8(files.remove("live/src/main.rs").unwrap())?.replace("../../../../", base);
    for module in [
        "account",
        "audit",
        "cleanup",
        "configure",
        "control",
        "cut",
        "designs",
        "ledger",
        "pipeline",
        "plan",
        "posting",
        "profile",
        "recordings",
        "rejection",
        "reply",
        "work",
    ] {
        let decl = format!("mod {module};");
        main = main.replace(
            &decl,
            &format!("#[path = \"{base}templates/project/live/src/{module}.rs\"]\n{decl}"),
        );
    }
    files.insert("live/src/main.rs".into(), main.into_bytes());
    Ok(files)
}
fn mode(name: &str) -> u32 {
    if name == "biliup.json" {
        0o600
    } else if name == "idolcut" || name.ends_with(".command") || name.ends_with(".sh") {
        0o755
    } else {
        0o644
    }
}
fn image(name: &str) -> Result<Value> {
    let p = safe(name)?;
    if !p.try_exists()? {
        return Ok(Value::Null);
    }
    ensure!(
        p.is_file() && p.metadata()?.nlink() == 1,
        "目标已更改，请核对 {name}"
    );
    Ok(json!(hash(&fs::read(p)?)))
}
fn current_link() -> Result<Value> {
    if Path::new(LINK).is_symlink() {
        return Ok(json!(fs::read_link(LINK)?));
    }
    ensure!(!Path::new(LINK).try_exists()?, "技能链接已被替换");
    Ok(Value::Null)
}
fn link_to(target: &Value) -> Result<()> {
    if let Some(path) = target.as_str() {
        let dir = tempfile::tempdir_in(".tmp")?;
        let new = dir.path().join("link");
        symlink(path, &new)?;
        fs::rename(new, LINK)?;
    } else if Path::new(LINK).is_symlink() {
        fs::remove_file(LINK)?;
    }
    Ok(())
}
// Record the intended postimage durably before each atomic replacement.
pub fn intent(name: &str, next: Value) -> Result<()> {
    if !safe(JOURNAL)?.try_exists()? {
        return Ok(());
    }
    let manifest = safe(".tmp/rollback/manifest")?;
    let mut v: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    if name == LINK {
        ensure!(current_link()? == v["link"], "技能链接已更改");
        v["next_link"] = next;
    } else {
        ensure!(
            v["files"].get(name).is_some() && image(name)? == v["files"][name],
            "升级期间目标被更改 {name}"
        );
        v["after"][name] = next;
    }
    let mut out = tempfile::NamedTempFile::new_in(JOURNAL)?;
    serde_json::to_writer(&mut out, &v)?;
    out.as_file().sync_all()?;
    out.persist(manifest)?;
    Ok(())
}
fn may_rollback(now: &Value, old: &Value, next: Option<&Value>) -> bool {
    domain::recovery_safe(now == old, next.is_some(), next == Some(now))
}
// The journal is published by rename before mutating any template or executable.
// Replaying a rollback is idempotent if no other program edits these files.
fn rollback(templates: &Files, history: &BTreeMap<String, Vec<String>>) -> Result<()> {
    if !safe(JOURNAL)?.try_exists()? {
        return Ok(());
    }
    let v: Value = serde_json::from_slice(&fs::read(safe(".tmp/rollback/manifest")?)?)?;
    ensure!(
        v["project"] == "snh48-live-cut" && (v["link"].is_null() || v["link"].is_string()),
        "恢复清单不属于此安装器，原文件已保留"
    );
    let entries = v["files"].as_object().context("恢复清单异常")?;
    // Validate the complete journal before touching any destination. Missing copies
    // never mean that a file should be deleted. Only an explicit null means absent.
    let mut restore = Vec::new();
    for (name, expected) in entries {
        let dst = safe(name)?;
        ensure!(
            templates.contains_key(name)
                || history.contains_key(name)
                || TOOLS.contains(&name.as_str())
                || legacy_path(name)
                || [STATE, OLD, MARKER].contains(&name.as_str()),
            "恢复清单含未知文件"
        );
        let backup = safe(&format!("{JOURNAL}/copy/{name}"))?;
        let exists = backup.try_exists()?;
        ensure!(
            domain::restore(
                expected.is_string(),
                exists,
                exists && backup.is_file() && expected == &hash(&fs::read(&backup)?),
                expected.is_null()
            ),
            "升级备份缺失或已修改，未动原文件"
        );
        ensure!(
            !dst.try_exists()? || dst.is_file() && dst.metadata()?.nlink() == 1,
            "恢复目标已改变，请核对"
        );
        let now = image(name)?;
        ensure!(
            may_rollback(&now, expected, v["after"].get(name)),
            "升级中断后文件发生变更，保留现场 {name}"
        );
        if &now != expected {
            restore.push((name, dst, backup, exists, now));
        }
    }
    let now_link = current_link()?;
    ensure!(
        may_rollback(&now_link, &v["link"], v.get("next_link")),
        "升级中断后技能链接已更改，保留现场"
    );
    for (name, dst, backup, exists, now) in restore {
        ensure!(image(name)? == now, "恢复期间目标被更改 {name}");
        if exists {
            write_raw(
                name,
                &fs::read(&backup)?,
                backup.metadata()?.permissions().mode(),
            )?
        } else if dst.is_file() {
            fs::remove_file(dst)?
        }
    }
    ensure!(current_link()? == now_link, "恢复期间链接被更改");
    if now_link != v["link"] {
        link_to(&v["link"])?;
    }
    finish()?;
    report(json!({"rolled_back":true}));
    println!("升级未完成，文件、工具和技能链接已还原。");
    Ok(())
}
fn finish() -> Result<()> {
    let temp = tempfile::tempdir_in(".tmp")?;
    fs::rename(JOURNAL, temp.path().join("finished"))?;
    Ok(())
}
fn backup(files: &[String]) -> Result<()> {
    let temp = tempfile::tempdir_in(".tmp")?;
    let mut original = BTreeMap::new();
    for name in files {
        let path = safe(name)?;
        if path.try_exists()? {
            ensure!(
                path.is_file() && path.metadata()?.nlink() == 1,
                "需核对独立文件 {name}"
            );
            let saved = temp.path().join("copy").join(name);
            fs::create_dir_all(saved.parent().unwrap())?;
            fs::copy(path, &saved)?;
            original.insert(name, Some(hash(&fs::read(saved)?)));
        } else {
            original.insert(name, None);
        }
    }
    let link = if Path::new(LINK).is_symlink() {
        Some(fs::read_link(LINK)?)
    } else {
        None
    };
    fs::write(
        temp.path().join("manifest"),
        serde_json::to_vec(
            &json!({"project":"snh48-live-cut","files":original,"link":link,"after":{},"format":2}),
        )?,
    )?;
    fs::rename(temp.path(), JOURNAL)?;
    Ok(())
}
pub fn sync(root: &Path, skill: &Path, opt: &Options) -> Result<()> {
    safe(".tools")?;
    let files = templates(skill)?;
    let history: BTreeMap<String, Vec<String>> =
        serde_json::from_slice(include_bytes!("../../../references/history.json"))?;
    rollback(&files, &history)?;
    let marker = safe(MARKER)?;
    let existing = marker.try_exists()?;
    if existing {
        ensure!(fs::read(marker)? == b"snh48-live-cut\n", "项目标识冲突")
    }
    let link = Path::new(LINK);
    ensure!(
        link.is_symlink() || !link.try_exists()?,
        "技能链接位置已有本地文件"
    );
    let relink = link.canonicalize().ok().as_deref() != Some(skill);
    ensure!(
        existing || !link.is_symlink() || !relink,
        "项目已关联另一份技能"
    );
    let state = safe(STATE)?;
    let legacy = safe(OLD)?;
    let old = if state.is_file() { &state } else { &legacy };
    let previous: BTreeMap<String, String> = if existing && old.is_file() {
        serde_json::from_slice(&fs::read(old)?)?
    } else {
        BTreeMap::new()
    };
    let mut incoming = BTreeMap::new();
    // Source freshness is independent of template ownership. Never mark a
    // shared-code update as installed during a files-only or media-only run.
    if let Ok(key) = env::var("IDOLCUT_SOURCES") {
        incoming.insert("shared".into(), hash(key.as_bytes()));
    }
    let mut changes = vec![];
    let mut conflicts = vec![];
    ensure!(
        opt.merged
            .iter()
            .all(|name| existing && files.contains_key(name) && !LOCAL.contains(&name.as_str())),
        "合并路径不是通用模板"
    );
    for (name, data) in &files {
        let dst = safe(name)?;
        let local = LOCAL.contains(&name.as_str());
        let digest = hash(data);
        if !local {
            incoming.insert(name.clone(), digest.clone());
        }
        let present = dst.try_exists()?;
        ensure!(!present || dst.is_file(), "目标不是普通文件 {name}");
        if present && local {
            ensure!(
                existing || name == "biliup.json" || fs::read(dst)? == *data,
                "检测到现有实现 {name}"
            );
            continue;
        }
        let actual = if present {
            hash(&fs::read(&dst)?)
        } else {
            String::new()
        };
        if actual == digest {
            continue;
        }
        let pristine = previous.get(name).map_or_else(
            || history.get(name).is_some_and(|h| h.contains(&actual)),
            |v| *v == actual,
        );
        if domain::replace(present, existing, pristine, local) {
            changes.push(name.clone());
        } else if name.starts_with("README.")
            || name.starts_with("LICENSE.")
            || name == "uploader/ORIGIN.md"
            || previous.get(name) == Some(&digest)
            || opt.merged.contains(name)
        {
            println!("保留本地修改 {name}");
        } else {
            conflicts.push(name.clone())
        }
    }
    if existing {
        for (name, known) in &history {
            if files.contains_key(name)
                || (!previous.is_empty() && !previous.contains_key(name) && !legacy.is_file())
            {
                continue;
            }
            let path = safe(name)?;
            if !path.try_exists()? {
                continue;
            }
            let actual = hash(&fs::read(path)?);
            if previous.get(name).is_some_and(|d| *d == actual) || known.contains(&actual) {
                changes.push(name.clone())
            } else {
                conflicts.push(name.clone())
            }
        }
    }
    let upgrade = opt.build || opt.onboard || !(opt.files || opt.bili || opt.media || opt.palette);
    if existing
        && !upgrade
        && (relink
            || previous.get("shared") != incoming.get("shared")
            || !conflicts.is_empty()
            || changes.iter().any(|n| Path::new(n).exists()))
    {
        println!("本次未升级项目，请用 --build 验证");
        return Ok(());
    }
    if !conflicts.is_empty() {
        let folder = tempfile::Builder::new()
            .prefix("merge")
            .tempdir_in(".tmp")?
            .keep();
        report(json!({"conflicts":conflicts,"comparison_dir":folder}));
        for name in conflicts {
            if let Some(data) = files.get(&name) {
                let p = folder.join(&name);
                fs::create_dir_all(p.parent().unwrap())?;
                fs::write(p, data)?;
                println!("待合并 {name}");
            } else {
                println!("旧副本有本地修改，先迁移定制内容并移出旧入口 {name}")
            }
        }
        bail!(
            "未替换项目代码。对照文件见 {}，由 Codex 合并后用 --build --merged 相对路径验证",
            folder.display()
        )
    }
    let old_tools = if upgrade {
        legacy_uploaders()?
    } else {
        BTreeMap::new()
    };
    ensure!(
        existing || old_tools.is_empty(),
        "未标记项目含旧工具，已保留原件"
    );
    let updating = existing
        && upgrade
        && (relink
            || !old_tools.is_empty()
            || !changes.is_empty()
            || !opt.merged.is_empty()
            || previous != incoming);
    let build = updating || opt.build || opt.onboard;
    let uploader =
        opt.onboard || !old_tools.is_empty() || (updating && safe(".tools/upload")?.exists());
    for name in [
        "Source",
        "Config",
        "data",
        "Export",
        ".tools/bin",
        ".tools/models",
        "live/resources",
    ] {
        fs::create_dir_all(safe(name)?)?
    }
    let mut affected = changes.clone();
    if !existing {
        affected.push(MARKER.into())
    }
    if previous != incoming || !state.exists() {
        affected.push(STATE.into())
    }
    if legacy.is_file() && existing && upgrade {
        affected.push(OLD.into())
    }
    if build {
        affected.extend([".tools/bin/live".into(), ".tools/bin/roster".into()]);
        if uploader {
            affected.push(".tools/upload".into())
        }
    }
    report(
        json!({"changes":changes,"rebuild":build,"relink":relink,"installed":existing,"previous_build":previous.get("shared"),"incoming_build":incoming.get("shared")}),
    );
    affected.extend(old_tools.keys().cloned());
    backup(&affected)?;
    let result = (|| -> Result<()> {
        if relink {
            let target = skill
                .strip_prefix(root)
                .map(|p| Path::new("..").join(p))
                .unwrap_or_else(|_| skill.to_path_buf());
            let next = json!(target);
            intent(LINK, next.clone())?;
            link_to(&next)?;
        }
        for name in &changes {
            if let Some(data) = files.get(name) {
                write(name, data, mode(name))?
            } else {
                intent(name, Value::Null)?;
                fs::remove_file(safe(name)?)?;
            }
        }
        if build {
            tools::build(skill, opt.online, uploader, false)?;
        }
        if upgrade {
            retire(&old_tools)?;
            ensure!(legacy_uploaders()?.is_empty(), "仍有旧投稿入口");
            report(json!({"retired":old_tools.keys().collect::<Vec<_>>()}));
        }
        if !existing {
            write(MARKER, b"snh48-live-cut\n", 0o600)?;
        }
        if previous != incoming || !state.exists() {
            write(STATE, &serde_json::to_vec_pretty(&incoming)?, 0o600)?;
        }
        if existing && upgrade && legacy.exists() {
            intent(OLD, Value::Null)?;
            fs::remove_file(legacy)?
        }
        Ok(())
    })();
    if let Err(e) = result {
        rollback(&files, &history)?;
        return Err(e);
    }
    finish()?;
    if updating {
        println!("已重新编译并核对入口")
    } else {
        println!("已补齐 {} 个模板文件", changes.len())
    }
    Ok(())
}
