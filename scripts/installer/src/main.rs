#[path = "../../integrity.rs"]
mod integrity;
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    env, fs,
    io::Write,
    os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

use serde_json::{Value, json};
#[path = "../../domain/mod.rs"]
mod domain;
#[path = "../../model.rs"]
mod model;
fn structured() -> bool {
    env::args().any(|s| s == "--json")
}
macro_rules! println {($($t:tt)*)=>{if !structured(){std::println!($($t)*)}}}
mod tools;
mod upgrade;
const LINK: &str = ".tools/snh48-live-cut";
const PRIVATE: [&str; 9] = [
    "Config/",
    "Designs/",
    "data/",
    "Source/",
    "Export/",
    ".tmp/",
    ".tools/",
    "biliup.json",
    "live/resources/",
];
fn safe(name: &str) -> Result<PathBuf> {
    let mut path = PathBuf::new();
    for part in Path::new(name).components() {
        ensure!(matches!(part, Component::Normal(_)), "项目相对路径无效");
        path.push(part);
        ensure!(!path.is_symlink(), "路径含符号链接，已停止 {name}");
    }
    Ok(path)
}
fn write(name: &str, data: &[u8], mode: u32) -> Result<()> {
    upgrade::intent(name, json!(integrity::hash(data)))?;
    write_raw(name, data, mode)
}
fn write_raw(name: &str, data: &[u8], mode: u32) -> Result<()> {
    let path = safe(name)?;
    let dir = path.parent().context("缺少父目录")?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    })?;
    file.write_all(data)?;
    file.as_file()
        .set_permissions(fs::Permissions::from_mode(mode))?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
fn git(args: &[&str]) -> Result<Vec<u8>> {
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()?;
    ensure!(
        out.status.success()
            || (args.first() == Some(&"check-ignore") && out.status.code() == Some(1)),
        "Git 无法核实本地资料的忽略状态"
    );
    Ok(out.stdout)
}
fn protect() -> Result<()> {
    let path = safe(".gitignore")?;
    let original = if path.try_exists()? {
        ensure!(
            path.is_file() && path.metadata()?.nlink() == 1,
            ".gitignore 不是独立普通文件"
        );
        fs::read_to_string(&path)?
    } else {
        String::new()
    };
    ensure!(!original.contains('\0'), "忽略规则包含空字节");
    let repo = env::current_dir()?
        .ancestors()
        .any(|p| p.join(".git").exists());
    let eol = if original.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut updated = original.clone();
    let mut probes = vec![];
    for dir in PRIVATE {
        let test = if dir == "Config/" {
            "Config/livetoken.config".to_owned()
        } else if dir.ends_with('/') {
            format!("{dir}probe")
        } else {
            dir.to_owned()
        };
        let rule = format!("/{dir}");
        if !original
            .lines()
            .rev()
            .take_while(|s| repo || !s.starts_with('!'))
            .any(|s| s == rule)
            || (repo && git(&["check-ignore", "--no-index", "--", &test])?.is_empty())
        {
            if !updated.is_empty() && !updated.ends_with('\n') {
                updated += eol
            }
            updated += &rule;
            updated += eol;
        }
        probes.push(test);
    }
    if updated != original {
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?
            .write_all(&updated.as_bytes()[original.len()..])?;
    }
    if repo {
        ensure!(
            git(&[&["ls-files", "--cached", "-z", "--"][..], &PRIVATE].concat())?.is_empty(),
            "隐私路径中已有 Git 跟踪或暂存的文件，请检查索引和历史，暂勿填写凭据"
        );
        for p in probes {
            ensure!(
                !git(&["check-ignore", "--", &p])?.is_empty(),
                "仍有未忽略的本地资料"
            );
        }
        ensure!(
            git(&[
                &["ls-files", "--others", "--exclude-standard", "-z", "--"][..],
                &PRIVATE
            ]
            .concat())?
            .is_empty(),
            "本地资料未完全忽略"
        );
    }
    Ok(())
}
#[derive(Default)]
struct Options {
    online: bool,
    build: bool,
    files: bool,
    protect: bool,
    onboard: bool,
    media: bool,
    palette: bool,
    roster: bool,
    bili: bool,
    archive: Option<PathBuf>,
    merged: Vec<String>,
}
static OUT: std::sync::OnceLock<std::sync::Mutex<Value>> = std::sync::OnceLock::new();
fn report(properties: Value) {
    if let Some(out) = OUT.get()
        && let Value::Object(properties) = properties
    {
        out.lock()
            .unwrap()
            .as_object_mut()
            .unwrap()
            .extend(properties);
    }
}
fn main() -> Result<()> {
    if !structured() {
        return run();
    }
    let out=OUT.get_or_init(||std::sync::Mutex::new(json!({"schema":1,"version":domain::VERSION,"build":option_env!("IDOLCUT_SOURCES"),"intent":"install"})));
    let result = run();
    let pending = Path::new(".tmp/rollback").exists();
    let mut data = out.lock().unwrap();
    data["status"] = json!(if result.is_ok() { "ok" } else { "blocked" });
    data["next"] = json!(if pending {
        "inspect_rollback"
    } else if data["conflicts"].is_array() {
        "merge_local_changes"
    } else if result.is_ok() && data["roster"].is_string() {
        "members_init"
    } else if result.is_ok() {
        "setup"
    } else {
        "check_installation"
    });
    std::println!("{data}");
    if result.is_err() {
        std::process::exit(1);
    }
    Ok(())
}
fn run() -> Result<()> {
    let mut opt = Options::default();
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--json" => (),
            "--files-only" => opt.files = true,
            "--build" | "--upgrade" => opt.build = true,
            "--online" => opt.online = true,
            "--protect-git" => opt.protect = true,
            "--onboard" => opt.onboard = true,
            "--bili" => opt.bili = true,
            "--media" => opt.media = true,
            "--palette" => opt.palette = true,
            "--roster" => opt.roster = true,
            "--bili-archive" => {
                opt.bili = true;
                opt.archive = Some(args.next().context("需要本机工具包路径")?.into())
            }
            "--merged" => opt
                .merged
                .push(args.next().context("需要已合并的相对路径")?),
            "--help" => {
                println!(
                    "sh scripts/install [--build | --upgrade | --onboard | --media | --palette | --bili | --bili-archive 路径] [--merged 文件] [--online]，或单独 --files-only / --protect-git / --roster"
                );
                return Ok(());
            }
            _ => bail!("未知安装参数，见 --help"),
        }
    }
    ensure!(
        !(opt.protect || opt.files || opt.roster)
            || env::args().len() == 2 + usize::from(opt.online) + usize::from(structured()),
        "--files-only、--protect-git 和 --roster 不能与其他安装任务混用"
    );
    ensure!(
        opt.merged.is_empty() || opt.build || opt.onboard,
        "--merged 需配合 --build 或 --onboard"
    );
    let skill = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let root = env::current_dir()?.canonicalize()?;
    ensure!(
        !root.starts_with(&skill) && skill.parent() != Some(&root) && !root.ends_with(".agents"),
        "请在目标项目根目录执行"
    );
    let lock = fs::File::options()
        .create(true)
        .append(true)
        .open(safe(".tmp/install.lock")?)?;
    lock.lock()?;
    protect()?;
    if opt.protect {
        return Ok(());
    }
    if opt.roster {
        ensure!(!safe(".tmp/rollback")?.try_exists()?, "请先处理安装中断");
        return tools::roster_only(&skill, opt.online);
    }
    let development = root.join(".agents/skills/snh48-live-cut") == skill
        && root.join("live/src/download.rs").is_file();
    let mut pending = vec![];
    let core = if !development {
        upgrade::sync(&root, &skill, &opt)
    } else if opt.build || opt.onboard {
        tools::build(
            &skill,
            opt.online,
            opt.onboard || safe(".tools/upload")?.exists(),
            true,
        )
    } else {
        Ok(())
    };
    if let Err(err) = core {
        if !opt.onboard || !root.join(".idolcut-project").is_file() && !development {
            return Err(err);
        }
        pending.push(format!("项目构建未完成，{err}"));
    }
    if opt.onboard || opt.media {
        for bin in ["ffmpeg", "ffprobe"] {
            if !Command::new(bin)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                pending.push(format!("缺少 {bin}"))
            }
        }
    }
    if (opt.onboard || opt.bili)
        && let Err(e) = tools::bili(&opt)
    {
        pending.push(format!("登录工具待补齐，{e}"))
    }
    if (opt.onboard || opt.palette)
        && let Err(e) = tools::palette(&skill, opt.online)
    {
        pending.push(format!("色卡待补齐，{e}"))
    }
    if opt.media
        && let Err(e) = tools::media(&skill, opt.online)
    {
        pending.push(format!("转录待补齐，{e}"))
    }
    if structured() {
        report(
            json!({"incomplete":pending.iter().map(|s|s.split('，').next().unwrap_or("未完成")).collect::<Vec<_>>()}),
        );
    }
    ensure!(pending.is_empty(), "{}", pending.join("\n"));
    if opt.onboard {
        println!(
            "基础工具已准备。核实名册和回放接入后用 ./idolcut setup 汇总用户缺项。凭据仅在本机 Setup.command 输入。"
        )
    }
    Ok(())
}
