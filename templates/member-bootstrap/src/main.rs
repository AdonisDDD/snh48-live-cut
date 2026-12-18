//! 建库和更新分开。仅显式选择 --online 才允许从公开名册站读取。
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    env, fs,
    io::BufReader,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 16 * 1024 * 1024;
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
        bail!("Cloudflare 拦截了公开名册。请安装并打开牙牙消息，已有客户端直接打开。等待成员列表显示后，可从本机缓存建库。");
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
            format!("{:x}", Sha256::digest(&bytes)) == expected,
            "名册与清单版本不一致，未写入数据库"
        ),
        Err(_) => eprintln!("版本清单不可用，本次只能校验 HTTPS 响应和名册结构"),
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> Result<Value> {
    ensure!(!bytes.is_empty() && bytes.len() <= LIMIT, "名册为空或过大");
    serde_json::from_slice(bytes).context("未收到有效 JSON，请检查是否为站点拦截页面")
}

fn parse(input: Value) -> Result<(i64, Vec<Value>)> {
    let data = input.get("data").unwrap_or(&input);
    let date = if input.get("data").is_some() {
        input["updatedAt"]
            .as_i64()
            .filter(|v| *v > 0)
            .context("项目快照缺少有效 updatedAt")?
    } else {
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64
    };
    let mut raw = vec![];
    if let Some(array) = data.as_array() {
        raw.extend(array);
    } else {
        for key in ["roomId", "members", "retired"] {
            if let Some(v) = data.get(key) {
                raw.extend(v.as_array().context("名册分组不是数组")?);
            }
        }
    }
    let mut ids = HashSet::new();
    let mut rows = Vec::with_capacity(raw.len());
    for (index, row) in raw.into_iter().enumerate() {
        let n = index + 1;
        let field = |k: &str| {
            row[k]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .with_context(|| format!("第 {n} 条缺少 {k}"))
        };
        let id = match &row["id"] {
            Value::Null => None,
            v => {
                let id = v
                    .as_i64()
                    .or_else(|| v.as_str()?.parse().ok())
                    .filter(|id| *id > 0)
                    .with_context(|| format!("第 {n} 条成员 ID 无效"))?;
                ensure!(ids.insert(id), "第 {n} 条成员 ID 重复，请核实来源");
                Some(id)
            }
        };
        let active = match row["isInGroup"].as_bool() {
            Some(b) => b,
            None => match row["isInGroup"].as_i64() {
                Some(v @ 0..=1) => v == 1,
                _ => bail!("第 {n} 条在团状态无效"),
            },
        };
        ensure!(
            row["team"].is_null() || row["team"].is_string(),
            "第 {n} 条队伍格式错误"
        );
        rows.push(json!({"id": id, "ownerName": field("ownerName")?,
            "groupName": field("groupName")?, "team":row["team"], "isInGroup":active}));
    }
    ensure!(!ids.is_empty(), "名册中没有可用成员 ID");
    Ok((date, rows))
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

fn import(path: &Path, source: &[String], refresh: bool) -> Result<()> {
    ensure!(
        !path.is_symlink() && !path.parent().context("数据库目录无效")?.is_symlink(),
        "名册路径含符号链接，未写入"
    );
    let mut populated = false;
    if path.try_exists()? && path.metadata()?.len() > 0 {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        populated = summary(&db).context("请核实现有名册，程序不会覆盖原库")?;
    }
    if populated && !refresh {
        println!("沿用已有名册，未发起请求或替换数据。需要更新时请使用 refresh 加来源参数");
        return Ok(());
    }
    ensure!(populated || !refresh, "尚未建库，请先执行 members init");
    let input = match source {
        [] => decode(
            &fs::read("live/resources/members.json")
                .context("缺少项目快照，请选择 init --online 或 init --from 完整名册.json")?,
        )?,
        [flag] if flag == "--online" => decode(&online(refresh)?)?,
        [flag] if flag == "--yaya-cache" => yaya_directory()?,
        [flag, file] if flag == "--from" => decode(&fs::read(file).context("无法读取指定名册")?)?,
        _ => bail!("来源可选 --online、--from 完整名册.json 或 --yaya-cache"),
    };
    let (date, rows) = parse(input)?;
    fs::create_dir_all(path.parent().context("名册路径无效")?)?;
    let mut db = if refresh {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?
    } else {
        Connection::open(path)?
    };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if refresh {
        // 取得写锁后再核对最新的版本和成员，避免过期或残缺响应抹掉已有绑定。
        let (previous, count): (i64, usize) = tx
            .query_row(
                "SELECT updated_ms, row_count FROM member_snapshot WHERE singleton=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("现有成员库缺少快照信息，未覆盖")?;
        ensure!(date >= previous, "快照时间早于本地记录，保留现有成员库");
        let actual: usize = tx.query_row("SELECT count(*) FROM members", [], |r| r.get(0))?;
        ensure!(count > 0 && count == actual, "原名册条数异常，未覆盖");
        let next_ids: HashSet<_> = rows.iter().filter_map(|row| row["id"].as_i64()).collect();
        let mut stmt = tx.prepare("SELECT id FROM members WHERE id IS NOT NULL")?;
        for id in stmt.query_map([], |r| r.get::<_, i64>(0))? {
            ensure!(
                next_ids.contains(&id?),
                "新名册缺少已有成员 ID，请核实是否为完整快照，原库已保留"
            );
        }
        tx.execute("DELETE FROM members", [])?;
    } else {
        tx.execute_batch(include_str!("members.sql"))?;
        ensure!(!summary(&tx)?, "其他进程已经完成初始化，未覆盖");
    }
    {
        let mut stmt = tx.prepare("INSERT INTO members(source_row, profile) VALUES (?,?)")?;
        for (i, row) in rows.iter().enumerate() {
            stmt.execute(params![i + 1, row.to_string()])?;
        }
    }
    tx.execute(
        "INSERT INTO member_snapshot(singleton,updated_ms,row_count) VALUES(1,?,?)
         ON CONFLICT(singleton) DO UPDATE SET updated_ms=excluded.updated_ms,row_count=excluded.row_count",
        params![date, rows.len()],
    )?;
    tx.commit()?;
    if refresh {
        println!("已更新成员名册，共 {} 条", rows.len());
    } else {
        summary(&db)?;
    }
    Ok(())
}

fn find(path: &Path, name: &str) -> Result<bool> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let mut query = db.prepare("SELECT owner_name,group_name,team,id,is_in_group FROM members WHERE owner_name=? ORDER BY source_row")?;
    let mut rows = query.query([name.trim()])?;
    let mut found = vec![];
    while let Some(row) = rows.next()? {
        let id = row.get::<_, Option<i64>>(3)?;
        let team = row
            .get::<_, Option<String>>(2)?
            .unwrap_or_else(|| "队伍未知".into());
        let status = if row.get::<_, bool>(4)? {
            "在团"
        } else {
            "非在团"
        };
        println!(
            "{} {} {} {} ID {}",
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            team,
            status,
            id.map(|v| v.to_string()).unwrap_or_else(|| "未提供".into())
        );
        found.push(id);
    }
    if found.is_empty() {
        return Ok(false);
    }
    ensure!(found.len() == 1, "存在同名成员，需按团体或队伍消歧");
    ensure!(found[0].is_some_and(|v| v > 0), "成员缺少稳定 ID，无法绑定");
    Ok(true)
}

fn main() -> Result<()> {
    let root = env::current_dir()?.canonicalize()?;
    ensure!(
        root.join("tools/member-bootstrap")
            .canonicalize()
            .ok()
            .as_deref()
            == Some(Path::new(env!("CARGO_MANIFEST_DIR"))),
        "请先将模板复制到目标项目 tools/member-bootstrap 并在项目根目录运行"
    );
    let path = root.join("data/members.sqlite3");
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [action, rest @ ..] if action == "init" => import(&path, rest, false),
        [action, rest @ ..] if action == "refresh" => import(&path, rest, true),
        [action, name, source @ ..] if action == "find" => {
            ensure!(!name.trim().is_empty(), "请输入姓名");
            if find(&path, name)? {
                return Ok(());
            }
            ensure!(!source.is_empty(), "名册未匹配，需核实姓名或名册日期");
            import(&path, source, true)?;
            ensure!(find(&path, name)?, "更新后仍未匹配，请核实姓名");
            Ok(())
        }
        _ => bail!("用法为 init、refresh 或 find 姓名，均可指定 --online、--from 完整名册.json 或 --yaya-cache"),
    }
}
