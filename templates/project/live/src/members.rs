use super::*;
use rusqlite::{Connection, OpenFlags};

pub fn run(args: &[String]) -> Result<()> {
    roster::run(Path::new(ROOT), args)
}

pub fn local(root: &Path) -> Result<Connection> {
    let path = root.join("data/members.sqlite3");
    if !path.try_exists()? && root.join("live/resources/members.json").is_file() {
        run(&["init".to_owned()])?;
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .context("请先按名册指南建库")?;
    let ok: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM members)", [], |r| r.get(0))?;
    ensure!(ok, "成员库为空，请核实名册来源");
    Ok(db)
}

pub fn readonly(root: &Path, key: &str) -> Result<profile::Member> {
    let db = Connection::open_with_flags(
        ledger::safe(root, "data/members.sqlite3")?,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    profile::resolve_in(&db, key)
}
