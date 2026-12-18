use super::*;
use rusqlite::{Connection, OpenFlags};

pub fn run(args: &[String]) -> Result<()> {
    let root = Path::new(ROOT);
    let exe = root.join(".tmp/member-build/debug/member-bootstrap");
    let status = Command::new(exe)
        .args(args)
        .current_dir(root)
        .status()
        .context("请用技能的 init_project.py --build 构建成员工具")?;
    ensure!(status.success(), "成员工具未完成操作");
    Ok(())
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
