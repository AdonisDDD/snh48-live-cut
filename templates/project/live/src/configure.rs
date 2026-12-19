use super::*;
use account::prompt;
use ledger::safe;
use rustix::termios::{self, LocalModes, OptionalActions, Termios};
use std::io::{IsTerminal, Write};
struct Echo(Termios);
impl Drop for Echo {
    fn drop(&mut self) {
        let _ = termios::tcsetattr(std::io::stdin(), OptionalActions::Now, &self.0);
    }
}
fn present(path: &Path) -> Result<bool> {
    if !path.try_exists()? {
        return Ok(false);
    }
    ledger::identity(path)?;
    Ok(path.metadata()?.len() > 0)
}
pub(crate) fn credential(value: &str) -> Result<&str> {
    ensure!(
        domain::credential_text(value.as_bytes()),
        "凭据应为不含空格的单行文本"
    );
    Ok(value)
}

#[test]
fn inputs() {
    assert_eq!(credential("test").unwrap(), "test");
    assert!(credential("a\nb").is_err());
    assert!(credential("").is_err());
    assert!(credential(" ").is_err());
    assert!(component("../a").is_err());
}

fn token(root: &Path) -> Result<()> {
    let path = safe(root, TOKEN)?;
    if root.ancestors().any(|d| d.join(".git").exists()) {
        ensure!(
            Command::new("git")
                .args([
                    "-c",
                    "core.fsmonitor=false",
                    "check-ignore",
                    "-q",
                    "--",
                    TOKEN
                ])
                .output()?
                .status
                .success(),
            "Git 未忽略直播凭据或已跟踪，请先用 --protect-git 核查"
        );
    }
    if present(&path)? {
        println!("已有直播凭据，保留原文件。");
        return Ok(());
    }
    let dir = path.parent().context("配置目录无效")?;
    fs::create_dir_all(dir)?;
    let value = {
        let stdin = std::io::stdin();
        let saved = Echo(termios::tcgetattr(&stdin)?);
        let mut hidden = saved.0.clone();
        hidden
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ISIG);
        termios::tcsetattr(&stdin, OptionalActions::Now, &hidden)?;
        let s = prompt("请粘贴自己的直播 Token，输入隐藏。直接回车可稍后配置。")?;
        println!();
        s
    };
    if value.is_empty() {
        println!("已跳过直播凭据。");
        return Ok(());
    }
    credential(&value)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(file, "{value}")?;
    file.as_file().sync_all()?;
    if path.try_exists()? {
        ensure!(!present(&path)?, "已有凭据，跳过写入");
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    println!("直播凭据已保存在本机，未发起直播请求。");
    Ok(())
}
fn login(root: &Path) -> Result<()> {
    let old = present(&safe(&account::directory()?, "cookies.json")?)?;
    if !account::available()?.is_empty() || old {
        println!("已有 B 站登录，保留原文件。增加或更新请使用 BilibiliLogin.command。");
        if old {
            println!("旧登录可用 ./idolcut account import-legacy 导入，保留原件。")
        }
        return Ok(());
    }
    let choice = prompt("输入 y 开始 B 站扫码登录，m 连续添加多个，回车跳过。")?.to_lowercase();
    while matches!(choice.as_str(), "y" | "m") {
        account::login(root, None)?;
        if choice == "y" || !prompt("输入 y 继续添加账号，回车结束。")?.eq_ignore_ascii_case("y")
        {
            break;
        }
    }
    Ok(())
}
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    ensure!(
        std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        "请在本机交互式终端操作，禁止通过管道传递凭据"
    );
    ensure!(
        matches!(args, [] | ["--token-only"] | ["--bili-only"]),
        "仅支持 --token-only 或 --bili-only"
    );
    println!("本机首次配置。不会投稿、下载回放或改写已有非空凭据。");
    let mut ok = true;
    for (skip, step) in [
        ("--bili-only", token as fn(&Path) -> Result<()>),
        ("--token-only", login),
    ] {
        if args != [skip]
            && let Err(e) = step(root)
        {
            ok = false;
            eprintln!("{e}")
        }
    }
    println!("回到 Codex 回复已完成的项目和普通设置。请勿发送 Token、Cookie 或二维码。");
    ensure!(ok, "部分配置未完成，已保存的设置仍有效");
    Ok(())
}
