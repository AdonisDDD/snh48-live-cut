use super::*;
#[path = "../../../../scripts/login.rs"]
pub(crate) mod login_data;
#[path = "../../../../scripts/domain/nav.rs"]
mod nav;
#[path = "sections.rs"]
mod sections;
use ledger::{exists, identity, safe};
use rusqlite::{Connection, params};
use std::{
    io::{IsTerminal, Write},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
};

pub fn uid(s: &str) -> Result<&str> {
    ensure!(
        domain::identifier(s.as_bytes()),
        "需要有效的 UID 或正整数编号"
    );
    Ok(s)
}
pub fn number(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .or_else(|| v.as_u64().map(|n| n.to_string()))
        .unwrap_or_default()
}
pub fn directory() -> Result<PathBuf> {
    safe(
        &env::home_dir().context("无法确定主目录")?.canonicalize()?,
        ".config/IdolCut",
    )
}
fn path(owner: &str) -> Result<PathBuf> {
    safe(&directory()?, format!("{}.json", uid(owner)?))
}
pub fn available() -> Result<Vec<String>> {
    let base = directory()?;
    let mut result = vec![];
    if base.try_exists()? {
        for entry in fs::read_dir(base)? {
            let p = entry?.path();
            if let Some(s) = p.file_stem().and_then(|s| s.to_str())
                && uid(s).is_ok()
                && p.extension().is_some_and(|e| e == "json")
                && identity(&p).is_ok()
            {
                result.push(s.to_owned())
            }
        }
    }
    result.sort();
    Ok(result)
}
fn fields(raw: &[u8]) -> Result<(String, String)> {
    let data = login_data::decode(raw).context("登录文件字段重复或格式无效")?;
    let (owner, session) = login_data::identity(&data).context("登录字段缺失、重复或无效")?;
    Ok((uid(owner)?.into(), session.into()))
}
fn read(p: &Path) -> Result<Vec<u8>> {
    file_io::read(p, u64::MAX).context("登录文件无效或不可读，请在本机扫码")
}
fn private() -> Result<PathBuf> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    Ok(dir)
}
pub fn store(raw: &[u8], expected: Option<&str>) -> Result<String> {
    let (owner, _) = fields(raw)?;
    let target = path(&owner)?;
    let mut tmp = tempfile::NamedTempFile::new_in(private()?)?;
    tmp.write_all(raw)?;
    tmp.as_file().sync_all()?;
    if let Some(id) = expected {
        ensure!(owner == uid(id)?, "扫码账号与待更新 UID 不符，原登录未改变");
        identity(&target)?;
        tmp.persist(target)?;
    } else {
        tmp.persist_noclobber(target)
            .context("账号已存在，更新时请明确指定 UID")?;
    }
    Ok(owner)
}
pub fn login(root: &Path, expected: Option<&str>) -> Result<()> {
    if let Some(id) = expected {
        ensure!(available()?.iter().any(|v| v == id), "请选择已保存的 UID")
    }
    let tmp = tempfile::tempdir_in(private()?)?;
    let file = tmp.path().join("cookies.json");
    println!("请选择扫码登录并在手机客户端确认。");
    let status = Command::new(ledger::tool(root, ".tools/biliup")?)
        .arg("--user-cookie")
        .arg(&file)
        .arg("login")
        .current_dir(tmp.path())
        .status()
        .context("请准备本机登录工具")?;
    ensure!(status.success(), "登录未成功，原登录未改变");
    let owner = store(&read(&file)?, expected)?;
    println!("已保存 UID {owner} 的本机登录，使用前仍需核验账号");
    Ok(())
}
pub fn prompt(label: &str) -> Result<String> {
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "仅允许在本机交互式终端管理登录"
    );
    print!("{label} ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    ensure!(std::io::stdin().read_line(&mut line)? > 0, "已取消");
    Ok(line.trim().to_owned())
}
fn interactive(db: &Connection, root: &Path, manage: bool) -> Result<()> {
    loop {
        let saved = available()?;
        println!("已保存 UID {}", saved.join(", "));
        let choice = prompt(if manage {
            "回车新增，输入已有 UID 更新，d 删除本机共享登录，q 退出"
        } else {
            "回车新增，输入已有 UID 更新，q 退出"
        })?;
        if choice == "q" {
            return Ok(());
        }
        if manage && choice.eq_ignore_ascii_case("d") {
            let id = prompt("输入要删除的 UID，回车取消")?;
            if id.is_empty() {
                return Ok(());
            }
            ensure!(saved.contains(&id), "请选择已保存的 UID");
            println!(
                "删除 UID {id} 的共享登录会影响本机当前用户的所有项目。只能检查当前项目，请先核对其他项目的绑定和未结稿件。"
            );
            if prompt("再次输入 UID 确认删除，回车取消")? != id {
                println!("已取消，保留原登录");
                return Ok(());
            }
            ensure!(
                !exists(db, "SELECT 1 FROM member_accounts WHERE uid=?", [&id])?,
                "请先调整该账号的成员绑定"
            );
            ensure!(
                !exists(
                    db,
                    "SELECT 1 FROM review_seals JOIN cut_progress USING(version) WHERE uid=? AND phase IN ('posted','submitting') UNION ALL SELECT 1 FROM posts p LEFT JOIN rejection_decisions d USING(version) WHERE p.uid=? AND (p.public_ok=0 OR p.season_ok IS NOT 1 OR p.error IS NOT NULL) AND (d.version IS NULL OR (d.action='revise' AND d.replacement IS NULL))",
                    params![id, id]
                )?,
                "该账号仍有未结稿件"
            );
            let p = path(&id)?;
            identity(&p)?;
            fs::remove_file(p)?;
            println!("已删除 UID {id} 的本机共享登录");
            return Ok(());
        }
        login(root, (!choice.is_empty()).then_some(choice.as_str()))?;
        if !prompt("继续添加账号？输入 y 继续")?.eq_ignore_ascii_case("y") {
            return Ok(());
        }
    }
}
// Send authentication via a private pipe, never argv. No redirects, retries or curlrc.
fn response(url: &str, session: Option<&str>) -> Result<(u16, Vec<u8>)> {
    let mut request = Command::new("curl")
        .args([
            "-q",
            "-s",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "-A",
            "Mozilla/5.0",
            "-H",
            "@-",
            "-w",
            "\n%{http_code}",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(secret) = session {
        writeln!(
            request.stdin.as_mut().context("请求管道不可用")?,
            "Cookie: SESSDATA={secret}\nReferer: https://member.bilibili.com/"
        )?;
    }
    let out = request.wait_with_output()?;
    let (status, body) = std::str::from_utf8(&out.stdout)?
        .rsplit_once('\n')
        .map(|(a, b)| (b, a))
        .context("平台响应异常，暂停本轮查询")?;
    ensure!(
        out.status.success() && status == "200",
        "账号或稿件查询失败或访问受限，停止本轮"
    );
    Ok((status.parse()?, body.as_bytes().to_vec()))
}
pub fn api(url: &str, session: Option<&str>) -> Result<Value> {
    let (_, body) = response(url, session)?;
    let mut v: Value =
        serde_json::from_slice(&body).map_err(|_| anyhow::anyhow!("平台响应异常"))?;
    ensure!(
        v["code"] == 0 && v["data"].is_object(),
        "平台限制或登录失效，停止本轮查询"
    );
    Ok(v["data"].take())
}
pub struct Session {
    pub(super) checked: domain::session::Checked<String>,
    pub(super) owner: String,
    frozen: Vec<u8>,
}
pub struct LoginCopy {
    pub file: PathBuf,
    _dir: tempfile::TempDir,
}
impl Session {
    pub fn open(owner: &str) -> Result<Self> {
        let raw = read(&path(owner)?)?;
        let (actual, secret) = fields(&raw)?;
        ensure!(actual == owner, "登录文件与账号不符");
        let (http, body) = response(domain::session::endpoint(), Some(&secret))?;
        let checked = domain::session::verify(
            secret,
            owner.as_bytes(),
            actual.as_bytes(),
            nav::decode(http, &body),
        )
        .context("登录失效、身份不明或实际 UID 不符")?;
        Ok(Self {
            checked,
            owner: owner.to_owned(),
            frozen: raw,
        })
    }
    fn fresh(&self, root: &Path, role: domain::season::Role) -> Result<LoginCopy> {
        use std::os::unix::fs::OpenOptionsExt;
        let dir = tempfile::tempdir_in(safe(root, ".tmp")?)?;
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
        let file = dir.path().join(domain::season::filename(role));
        let mut out = fs::File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&file)?;
        out.write_all(&domain::season::isolate(&self.frozen))?;
        out.sync_all()?;
        Ok(LoginCopy { file, _dir: dir })
    }
    pub fn for_upload(&self, root: &Path) -> Result<LoginCopy> {
        self.fresh(root, domain::season::Role::Upload)
    }
    pub fn login_digest(&self) -> String {
        integrity::hash(&self.frozen)
    }
    pub fn intact(&self, login: &LoginCopy) -> bool {
        read(&login.file).is_ok_and(|bytes| bytes == self.frozen)
    }
    pub fn query(&self, path: &str) -> Result<Value> {
        api(
            &format!("https://member.bilibili.com{path}"),
            Some(self.checked.get()),
        )
    }
    pub fn season(&self, root: &Path, args: &[&str]) -> Result<Value> {
        use domain::season::Role;
        let add = match args {
            ["list"] => false,
            ["sections", sid] => {
                uid(sid)?;
                false
            }
            ["add", part, "--vid", bv] => {
                uid(part)?;
                audit::bv(bv)?;
                true
            }
            _ => bail!("不支持的合集操作"),
        };
        // biliup may rewrite its --user-cookie even during a read. A fresh
        // directory per invocation prevents any operation sharing that file.
        let copy = self.fresh(root, if add { Role::Add } else { Role::Lookup })?;
        let dir = copy._dir.path();
        let mut cmd = Command::new(ledger::tool(root, ".tools/biliup")?);
        cmd.arg("--user-cookie")
            .arg(&copy.file)
            .arg("season")
            .args(args);
        if !add {
            cmd.arg("--json");
        }
        let output = tempfile::tempfile_in(dir)?;
        let mut child = cmd
            .current_dir(dir)
            .env("HOME", dir)
            .env("TMPDIR", dir)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(Stdio::null())
            .spawn()?;
        let begin = std::time::Instant::now();
        loop {
            if let Some(status) = child.try_wait()? {
                if !status.success() {
                    return Err(SeasonFault::Exit.into());
                }
                break;
            }
            if begin.elapsed().as_secs() >= if add { 45 } else { 35 } {
                let _ = child.kill();
                let _ = child.wait();
                return Err(SeasonFault::Timeout.into());
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        if add {
            return Ok(Value::Null);
        }
        use std::io::{Read, Seek};
        let mut output = output;
        output.rewind()?;
        let mut bytes = Vec::new();
        output.read_to_end(&mut bytes)?;
        sections::decode(&bytes).context("合集响应不完整或包含多项结果")
    }
}

// Keep only the failure class. A CLI diagnostic may contain account data.
#[derive(Debug)]
pub enum SeasonFault {
    Exit,
    Timeout,
}
impl std::fmt::Display for SeasonFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Exit => "合集命令退出失败，先核实结果，禁止重复添加",
            Self::Timeout => "合集操作超时，先对账",
        })
    }
}
impl std::error::Error for SeasonFault {}
pub fn binding(db: &Connection, member: i64) -> Result<String> {
    let owner: String = db
        .query_row(
            "SELECT uid FROM member_accounts WHERE member_id=?",
            [member],
            |r| r.get(0),
        )
        .context("该成员尚未关联投稿账号，可继续剪辑。请先 account bind 成员ID UID")?;
    uid(&owner)?;
    Ok(owner)
}
pub fn run(db: &Connection, root: &Path, args: &[&str]) -> Result<()> {
    match args {
        ["list"] => {
            reply::put(json!({"accounts":[]}));
            for id in available()? {
                let mut q = db.prepare(
                    "SELECT member_id FROM member_accounts WHERE uid=? ORDER BY member_id",
                )?;
                let members = q
                    .query_map([&id], |r| r.get::<_, i64>(0))?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                reply::append(
                    "accounts",
                    json!({"uid":id,"members":members.iter().map(ToString::to_string).collect::<Vec<_>>()}),
                );
                println!("UID {id} 成员 {members:?}");
            }
        }
        ["login"] | ["manage"] => interactive(db, root, args[0] == "manage")?,
        ["import-legacy"] => println!(
            "已导入 UID {}",
            store(&read(&safe(&directory()?, "cookies.json")?)?, None)?
        ),
        ["bind", member, owner] | ["bind", member, owner, _] => {
            let member = member.parse::<i64>()?;
            ensure!(fields(&read(&path(owner)?)?)?.0 == *owner, "账号身份异常");
            ensure!(
                exists(
                    &members::local(root)?,
                    "SELECT 1 FROM members WHERE id=?",
                    [member]
                )?,
                "未找到成员"
            );
            let tx = db.unchecked_transaction()?;
            tx.execute("INSERT INTO member_accounts VALUES(?,?) ON CONFLICT(member_id) DO UPDATE SET uid=excluded.uid",params![member,owner])?;
            if let Some(target) = args.get(3) {
                audit::configure(&tx, root, member, target, None)?;
            } else if let Some((target, names)) = profile::season_hint(&tx, member)? {
                audit::configure(&tx, root, member, &target, Some(&names))?;
            }
            tx.commit()?;
            println!("成员 {member} 已绑定 UID {owner}，历史稿件保持原归属");
        }
        ["unbind", member] => {
            db.execute(
                "DELETE FROM member_accounts WHERE member_id=?",
                [member.parse::<i64>()?],
            )?;
        }
        ["check", id] => {
            Session::open(id)?;
            println!("登录核实 UID {id}");
        }
        ["recent", id] => {
            for (bv, a) in audit::recent(&Session::open(id)?)? {
                println!("{bv} {} {} {}", a["aid"], a["title"], a["state_desc"])
            }
        }
        ["--help"] => println!(
            "account list | login | import-legacy | check UID | recent UID | bind 成员ID UID [合集ID/小节ID] | unbind 成员ID"
        ),
        _ => bail!("请用 account --help 查看账号命令"),
    }
    Ok(())
}
