//! 建库和更新分开。仅显式选择 --online 才允许从公开名册站读取。
#[path = "../../../scripts/domain/mod.rs"]
pub(crate) mod domain;
pub(crate) mod penlight;
pub(crate) mod snapshot;
pub(crate) const PALETTE: &str = include_str!("../../../references/palette.csv");
const _: Option<&str> = option_env!("IDOLCUT_SOURCES");
use anyhow::{Context, Result, bail, ensure};
use domain::directory::{self, LIMIT, Offline};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::BufReader,
    path::{Path, PathBuf},
    process::Command,
};

const DIRECTORY: &str = "https://data.gnz.hk/members.json";
const MANIFEST: &str = "https://data.gnz.hk/data-version.json";

// 仅在用户选择缓存导入时定位文件。反序列化时跳过名册以外的所有条目。
#[derive(serde::Deserialize)]
struct MemberCache {
    yaya_member_data_cache_v1: Option<Value>,
}

fn yaya_cache_path() -> Result<PathBuf> {
    let home = || env::home_dir().context("无法确定本机用户目录");
    let base = match env::consts::OS {
        "macos" => home()?.join("Library/Application Support"),
        "windows" => env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(home()?.join("AppData/Roaming")),
        "linux" => env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(home()?.join(".local/share")),
        _ => bail!("当前系统暂不支持定位牙牙消息缓存，请使用完整名册快照"),
    };
    ensure!(base.is_absolute(), "应用数据目录无效");
    Ok(base.join("牙牙消息/runtime-cache.json"))
}

fn yaya_directory() -> Result<Value> {
    let file = fs::File::open(yaya_cache_path()?)
        .context("无法读取牙牙消息缓存，请先打开客户端并等待成员列表加载完成")?;
    let cache: MemberCache = serde_json::from_reader(BufReader::new(file))
        .map_err(|_| anyhow::anyhow!("牙牙消息缓存格式异常或尚未写完，请稍后重试"))?;
    cache
        .yaya_member_data_cache_v1
        .context("牙牙消息缓存中暂无成员名册，请核实客户端能否显示成员列表")
}

fn cloudflare_block(code: &[u8], body: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&body[..body.len().min(16384)]).to_ascii_lowercase();
    let text = head.trim_start();
    !text.starts_with(['{', '['])
        && ((matches!(code, b"403" | b"429") && text.contains("cloudflare"))
            || text.contains("attention required! | cloudflare")
            || text.contains("/cdn-cgi/challenge-platform/")
            || text.contains("cf-chl-"))
}

fn get(url: &str, refreshing: bool) -> Result<Vec<u8>> {
    let out = Command::new("curl")
        .args([
            "-q",
            "-sS",
            "--proto",
            "=https",
            "--max-time",
            "20",
            "--max-filesize",
            &LIMIT.to_string(),
            "-H",
            "Cache-Control: no-cache",
            "-w",
            "%{http_code}",
            url,
        ])
        .output()
        .context("需要 curl 读取公开名册")?;
    ensure!(
        out.status.success() && out.stdout.len() >= 3,
        "公开数据请求失败 {url}，请检查网络或导入完整快照"
    );
    let mut body = out.stdout;
    let code = body.split_off(body.len() - 3);
    if url == DIRECTORY && cloudflare_block(&code, &body) {
        if refreshing {
            bail!("Cloudflare 拦截了名册更新，已保留现有成员库。可稍后重试或导入可信的完整快照。");
        }
        bail!(
            "Cloudflare 拦截了公开名册。请安装并打开牙牙消息，已有客户端直接打开。等待成员列表显示后，可从本机缓存建库。"
        );
    }
    ensure!(
        code == b"200",
        "{url} 返回 HTTP {}，请使用可信的离线快照",
        String::from_utf8_lossy(&code)
    );
    Ok(body)
}

fn version(bytes: &[u8]) -> Result<String> {
    let manifest: Value = serde_json::from_slice(bytes)?;
    ensure!(manifest["version"] == 1, "无法识别版本清单");
    let digest = manifest["files"]["members.json"]
        .as_str()
        .context("未列出名册版本")?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit()),
        "版本摘要无效"
    );
    Ok(digest.to_ascii_lowercase())
}

fn online(refreshing: bool) -> Result<Vec<u8>> {
    let digest = get(MANIFEST, refreshing).and_then(|bytes| version(&bytes));
    let bytes = get(DIRECTORY, refreshing)?;
    match digest {
        Ok(expected) => ensure!(
            Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                == expected,
            "名册与清单版本不一致，未写入数据库"
        ),
        Err(_) => eprintln!("版本清单不可用，本次只能校验 HTTPS 响应和名册结构"),
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<Value> {
    ensure!(directory::within_limit(bytes.len()), "名册为空或过大");
    serde_json::from_slice(bytes).context("未收到有效 JSON，请检查是否为站点拦截页面")
}

fn summary(db: &Connection) -> Result<bool> {
    let (count, usable): (i64, i64) =
        db.query_row("SELECT count(*),count(id) FROM members", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    if count > 0 {
        println!("项目名册共 {count} 条，其中 {usable} 条有成员 ID");
        ensure!(usable > 0, "现有名册缺少成员 ID，已保留原库");
    }
    Ok(count > 0)
}

fn import(
    root: &Path,
    source: &[String],
    refresh: Option<bool>,
    bundled: Option<&[u8]>,
    removed: &[i64],
) -> Result<()> {
    let path = root.join(domain::boundary::MEMBERS);
    let path = path.as_path();
    ensure!(
        !path.is_symlink() && !path.parent().context("数据库目录无效")?.is_symlink(),
        "名册路径含符号链接，未写入"
    );
    let mut populated = false;
    if path.try_exists()? && path.metadata()?.len() > 0 {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        populated = summary(&db).context("请核实现有名册，程序不会覆盖原库")?;
    }
    let refresh = match domain::roster_action(populated, refresh.unwrap_or(populated)) {
        domain::RosterAction::Reuse => {
            println!("沿用已有名册，未发起请求或替换数据。需要更新时请使用 refresh 加来源参数");
            return Ok(());
        }
        domain::RosterAction::Initialize => false,
        domain::RosterAction::Refresh => true,
        domain::RosterAction::Reject => bail!("尚未建库，请先执行 members init"),
    };
    let input = match source {
        [] => match directory::offline(bundled) {
            Offline::Embedded(bytes) => decode(bytes)?,
            Offline::Project(file) => decode(
                &fs::read(root.join(file))
                    .context("缺少项目快照，请选择 init --online 或 init --from 完整名册.json")?,
            )?,
        },
        [flag] if flag == "--online" => decode(&online(refresh)?)?,
        [flag] if flag == "--yaya-cache" => yaya_directory()?,
        [flag, file] if flag == "--from" => decode(&fs::read(file).context("无法读取指定名册")?)?,
        _ => bail!("来源可选 --online、--from 完整名册.json 或 --yaya-cache"),
    };
    let (date, rows) = snapshot::parse(input)?;
    fs::create_dir_all(path.parent().context("名册路径无效")?)?;
    let mut db = if refresh {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?
    } else {
        Connection::open(path)?
    };
    snapshot::store(&mut db, date, &rows, !refresh, removed)?;
    if refresh {
        println!("已更新成员名册，共 {} 条", rows.len());
    } else {
        summary(&db)?;
    }
    Ok(())
}

fn color_description(id: Option<i64>) -> Result<String> {
    let path = env::current_dir()?.join("data/support_colors.sqlite3");
    if !path.is_file() || id.is_none() {
        return Ok("应援色 未设置".into());
    }
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut stmt =
        db.prepare("SELECT coalesce(official_hex,on_dark) FROM support_colors WHERE member_id=?")?;
    let value = stmt
        .query_map([id], |r| r.get::<_, String>(0))?
        .next()
        .transpose()?;
    let Some(hex) = value else {
        return Ok("应援色 未设置".into());
    };
    Ok(match penlight::ordered(&db, id.unwrap(), &hex)? {
        Ok(_) => format!("应援色 {hex}"),
        Err(notice) => notice.into(),
    })
}

fn namesakes(db: &Connection, name: &str) -> Result<Vec<(directory::Candidate, String, bool)>> {
    let mut query = db.prepare(
        "SELECT id,team,CASE WHEN json_type(profile,'$.generation')='text'
         THEN json_extract(profile,'$.generation') END,group_name,is_in_group
         FROM members WHERE owner_name=? ORDER BY is_in_group DESC,source_row",
    )?;
    let rows = query.query_map([name], |row| {
        let candidate = directory::Candidate {
            id: row.get(0)?,
            team: row.get(1)?,
            generation: row.get(2)?,
        };
        Ok((candidate, row.get(3)?, row.get(4)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn find(
    path: &Path,
    name: &str,
    require_unique: bool,
    qualifiers: Option<(&str, &str)>,
) -> Result<bool> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let found = namesakes(&db, name)?;
    if found.is_empty() {
        return Ok(false);
    }
    if let Some((team, generation)) = qualifiers {
        let candidates: Vec<_> = found.into_iter().map(|(row, _, _)| row).collect();
        let (_, id) = directory::qualify(&candidates, team, generation)
            .context("姓名、队伍和期数未能唯一确认有效 ID，请核实名册资料")?;
        println!(
            "{name} {team} 期数 {generation} ID {id}  {}",
            color_description(Some(id))?
        );
        return Ok(true);
    }
    for (row, group, active) in &found {
        let team = row.team.as_deref().unwrap_or("队伍未知");
        let generation = row.generation.as_deref().unwrap_or("未知");
        let status = if *active { "在团" } else { "非在团" };
        println!(
            "{name} {group} {team} 期数 {generation} {status} ID {}  {}",
            row.id
                .map(|v| v.to_string())
                .unwrap_or_else(|| "未提供".into()),
            color_description(row.id)?
        );
    }
    if require_unique || found.len() > 1 {
        directory::unique_id(found[0].0.id, found.len() > 1).map_err(anyhow::Error::msg)?;
    } else {
        println!("共 {} 条记录", found.len());
    }
    Ok(true)
}

#[allow(dead_code)]
pub fn run(root: &Path, args: &[String]) -> Result<()> {
    run_with(root, args, None)
}

pub fn run_with(root: &Path, args: &[String], bundled: Option<&[u8]>) -> Result<()> {
    let path = root.join(domain::boundary::MEMBERS);
    match args {
        [action, rest @ ..] if action == "init" => import(root, rest, Some(false), bundled, &[]),
        [action, rest @ ..] if action == "refresh" => import(root, rest, Some(true), bundled, &[]),
        [action, file, rest @ ..] if action == "import" => {
            let (refresh, removed) = match rest {
                [] => (None, Vec::new()),
                [flag, ids] if flag == "--allow-removed" => (
                    Some(true),
                    ids.split(',')
                        .map(str::parse)
                        .collect::<Result<Vec<i64>, _>>()?,
                ),
                _ => bail!(
                    "用法为 members import 完整快照.json [--allow-removed 已确认移除的ID列表]"
                ),
            };
            import(
                root,
                &["--from".into(), file.clone()],
                refresh,
                bundled,
                &removed,
            )
        }
        [action] if action == "sync" => {
            if !yaya_cache_path()?.try_exists()? {
                println!("没有可用的牙牙消息缓存，未执行更新，使用本地名册。");
                return import(root, &[], Some(false), bundled, &[]);
            }
            import(root, &["--yaya-cache".into()], None, bundled, &[])
        }
        [action, name, source @ ..] if action == "find" => {
            let name = name.trim();
            ensure!(!name.is_empty(), "请输入姓名");
            let qualifiers = match source {
                [t, team, g, generation] if t == "--team" && g == "--generation" => {
                    ensure!(
                        !team.trim().is_empty() && !generation.trim().is_empty(),
                        "队伍和期数均不能为空"
                    );
                    Some((team.trim(), generation.trim()))
                }
                [] => None,
                [flag] if flag == "--online" || flag == "--yaya-cache" => None,
                [flag, _] if flag == "--from" => None,
                _ => bail!("重名时请同时指定 --team 队伍 --generation 期数，单独查询本地名册"),
            };
            if find(&path, name, bundled.is_none(), qualifiers)? {
                return Ok(());
            }
            ensure!(
                qualifiers.is_none() && !source.is_empty(),
                "名册未匹配，需核实姓名或名册日期"
            );
            import(root, source, Some(true), bundled, &[])?;
            ensure!(
                find(&path, name, bundled.is_none(), None)?,
                "更新后仍未匹配，请核实姓名"
            );
            Ok(())
        }
        _ => bail!(
            "用法为 init、refresh、find 姓名（重名时加 --team 队伍 --generation 期数，缺人时可指定 --online、--from 完整名册.json 或 --yaya-cache）、import 完整名册.json 或 sync"
        ),
    }
}
