use super::*;
use rusqlite::{Connection, OpenFlags};

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if args.first().is_some_and(|x| x == "find") && BUNDLED.is_some() {
        local(root)?;
    }
    roster::run_with(root, args, BUNDLED)
}

pub fn local(root: &Path) -> Result<Connection> {
    if let Some(db) = control::inspection(root, domain::boundary::MEMBERS)? {
        return Ok(db);
    }
    let path = ledger::safe(root, domain::boundary::MEMBERS)?;
    if path.try_exists()? && path.metadata()?.len() > 0 {
        let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let populated: bool = db
            .query_row("SELECT EXISTS(SELECT 1 FROM members)", [], |r| r.get(0))
            .context("现有成员库无法读取，已保留原文件，请先排查")?;
        if populated {
            return Ok(db);
        }
    }
    // The importer uses the same source selection for init without flags.
    if let domain::directory::Offline::Project(file) = domain::directory::offline(BUNDLED) {
        ensure!(root.join(file).is_file(), "请先按名册指南建库");
    }
    roster::run_with(root, &["init".into()], BUNDLED)?;
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

pub fn readonly(root: &Path, key: &str) -> Result<profile::Member> {
    let path = ledger::safe(root, domain::boundary::MEMBERS)?;
    let db = if path.try_exists()? {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?
    } else {
        let mut db = Connection::open_in_memory()?;
        let (date, rows) =
            roster::snapshot::parse(serde_json::from_slice(BUNDLED.context("尚未建库")?)?)?;
        roster::snapshot::store(&mut db, date, &rows, true, &[])?;
        db
    };
    profile::resolve_in(&db, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(time: i64) -> Value {
        json!({"updatedAt":time,"data":{"roomId":[
            {"id":10,"ownerName":"甲","groupName":"A","team":"X","isInGroup":true},
            {"ownerName":"甲","groupName":"B","isInGroup":false}
        ]}})
    }

    #[test]
    fn fresh_install_uses_minimal_directory_without_external_app() -> Result<()> {
        let data: Value = if let Some(bytes) = BUNDLED {
            serde_json::from_slice(bytes)?
        } else {
            json!({"updatedAt":1,"data":{"roomId":[
                {"id":7,"ownerName":"甲","groupName":"A","isInGroup":true}
            ]}})
        };
        let rows = data["data"]["roomId"].as_array().unwrap();
        assert!(
            rows.iter()
                .all(|row| row.as_object().unwrap().keys().all(|key| matches!(
                    key.as_str(),
                    "id" | "ownerName" | "groupName" | "team" | "isInGroup"
                )))
        );
        let root = Path::new(super::super::ROOT)
            .join(".tmp")
            .join(uuid::Uuid::new_v4().to_string());
        let file = root.join("live/resources/members.json");
        fs::create_dir_all(file.parent().unwrap())?;
        if BUNDLED.is_none() {
            fs::write(&file, serde_json::to_vec(&data)?)?;
        }
        let import = |input: Value| -> Result<()> {
            fs::write(&file, serde_json::to_vec(&input)?)?;
            run(&root, &["import".into(), file.to_str().unwrap().into()])
        };
        let db = local(&root)?;
        assert_eq!(
            db.query_row("SELECT count(*) FROM members", [], |r| r.get::<_, usize>(0))?,
            rows.len()
        );
        let name:String=db.query_row("SELECT owner_name FROM members WHERE id IS NOT NULL GROUP BY owner_name HAVING count(*)=1 LIMIT 1",[],|r|r.get(0))?;
        assert_eq!(super::super::profile::resolve(&root, &name)?.name, name);
        drop(db);
        let mut newer = sample(data["updatedAt"].as_i64().unwrap() + 1);
        newer["data"]["roomId"][0]["ownerName"] = json!("新资料");
        assert!(import(newer).is_err());
        assert_eq!(
            local(&root)?
                .query_row("SELECT count(*) FROM members", [], |r| r.get::<_, usize>(0))?,
            rows.len()
        );
        let mut full = data.clone();
        full["updatedAt"] = json!(data["updatedAt"].as_i64().unwrap() + 1);
        let changed = full["data"]["roomId"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|r| r["id"].is_number())
            .unwrap();
        let expected = changed["id"].as_i64().unwrap();
        changed["ownerName"] = json!("新资料");
        import(full)?;
        assert!(import(data).is_err());
        assert_eq!(
            super::super::profile::resolve(&root, "新资料")?.id,
            expected
        );
        std::fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn import_requires_exact_removed_ids() -> Result<()> {
        let tmp = tempfile::tempdir_in(Path::new(ROOT).join(".tmp"))?;
        let root = tmp.path();
        let file = root.join("roster.json");
        fs::write(&file, serde_json::to_vec(&sample(1))?)?;
        let mut args = vec!["import".into(), file.to_str().unwrap().to_owned()];
        run(root, &args)?;
        let mut changed = sample(2);
        changed["data"]["roomId"][0]["id"] = json!(11);
        fs::write(&file, serde_json::to_vec(&changed)?)?;
        assert!(run(root, &args).is_err());
        args.extend(["--allow-removed".into(), "12".into()]);
        assert!(run(root, &args).is_err());
        assert_eq!(readonly(root, "10")?.id, 10);
        args[3] = "10".into();
        run(root, &args)?;
        assert_eq!(readonly(root, "11")?.id, 11);
        assert!(readonly(root, "10").is_err());
        Ok(())
    }

    #[test]
    fn broken_existing_db_is_not_silently_replaced() -> Result<()> {
        let root = Path::new(super::super::ROOT)
            .join(".tmp")
            .join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(root.join("data"))?;
        let path = root.join("data/members.sqlite3");
        std::fs::write(&path, b"invalid database")?;
        assert!(local(&root).is_err());
        assert_eq!(std::fs::read(&path)?, b"invalid database");
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
