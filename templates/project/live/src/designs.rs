// 按成员和节目类型管理可复用的创意。只保存名称与构思，不保存单条时间轴。
use super::*;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

pub fn open(root: &Path) -> Result<Connection> {
    if let Some(db) = control::inspection(root, "data/designs.sqlite3")? {
        return Ok(db);
    }
    fs::create_dir_all(root.join("data"))?;
    let db = Connection::open(root.join("data/designs.sqlite3"))?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS member_designs(
            member_id INTEGER NOT NULL CHECK(member_id>0),
            kind TEXT NOT NULL CHECK(kind IN ('live','radio')),
            name TEXT NOT NULL CHECK(length(trim(name))>0),
            idea TEXT NOT NULL CHECK(length(trim(idea))>0),
            is_default INTEGER NOT NULL CHECK(is_default IN (0,1)),
            PRIMARY KEY(member_id,kind,name)
        );
        CREATE TABLE IF NOT EXISTS portrait_templates(
            member_id INTEGER PRIMARY KEY CHECK(member_id>0),
            name TEXT NOT NULL CHECK(length(trim(name))>0),
            fingerprint TEXT NOT NULL CHECK(length(fingerprint)=64)
        );
        CREATE UNIQUE INDEX IF NOT EXISTS one_default_design
            ON member_designs(member_id,kind) WHERE is_default=1;",
    )?;
    Ok(db)
}

// 第一次从已有项目的风格说明建档。以后重新初始化不会覆盖创意或切换默认项。
pub fn seed(db: &Connection, uid: i64, kind: &str, name: &str, idea: &str) -> Result<()> {
    db.execute(
        "INSERT INTO member_designs(member_id,kind,name,idea,is_default)
         SELECT ?1,?2,?3,?4,1 WHERE NOT EXISTS
         (SELECT 1 FROM member_designs WHERE member_id=?1 AND kind=?2)",
        params![uid, kind, name, idea],
    )?;
    Ok(())
}

fn save(db: &Connection, uid: i64, kind: &str, name: &str, idea: &str) -> Result<()> {
    ensure!(
        !name.is_empty() && !idea.is_empty(),
        "创意名称和说明不能为空"
    );
    db.execute(
        "INSERT INTO member_designs(member_id,kind,name,idea,is_default)
         VALUES (?1,?2,?3,?4,NOT EXISTS (
            SELECT 1 FROM member_designs WHERE member_id=?1 AND kind=?2))
         ON CONFLICT(member_id,kind,name) DO UPDATE SET idea=excluded.idea",
        params![uid, kind, name, idea],
    )?;
    Ok(())
}

fn select(db: &mut Connection, uid: i64, kind: &str, name: &str) -> Result<()> {
    choose(db, uid, kind, name, None)
}

fn choose(db: &mut Connection, uid: i64, kind: &str, name: &str, pin: Option<&str>) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if kind == "live" && pin.is_none() {
        ensure!(
            !tx.prepare("SELECT 1 FROM portrait_templates WHERE member_id=? AND name<>?")?
                .exists(params![uid, name])?,
            "竖屏模板已经固定，不能用 design use 更换。先预览并核对新版"
        );
    }
    tx.execute(
        "UPDATE member_designs SET is_default=0 WHERE member_id=? AND kind=? AND is_default=1",
        params![uid, kind],
    )?;
    let changed = tx.execute(
        "UPDATE member_designs SET is_default=1 WHERE member_id=? AND kind=? AND name=?",
        params![uid, kind, name],
    )?;
    let (actual, ty, n, selected): (i64, String, usize, String) = tx.query_row(
        "SELECT coalesce(min(member_id),0),coalesce(min(kind),''),count(*),coalesce(min(name),'')
         FROM member_designs WHERE member_id=? AND kind=? AND is_default=1",
        params![uid, kind],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    ensure!(
        domain::default_design(uid, actual, ty == kind, n, changed == 1 && selected == name),
        "该成员在当前类型下没有这项创意，已保留原选择"
    );
    if let Some(digest) = pin {
        ensure!(kind == "live", "竖屏模板仅适用于直播");
        tx.execute("INSERT INTO portrait_templates VALUES(?,?,?)
            ON CONFLICT(member_id) DO UPDATE SET name=excluded.name,fingerprint=excluded.fingerprint",
            params![uid,name,digest])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn active(db: &Connection, uid: i64, kind: &str) -> Result<Option<Value>> {
    let (design, portrait) = domain::source::designs(uid, kind);
    let mut selected = db
        .query_row(design.sql, ticket::params(design.args), |r| {
            Ok(json!({"name":r.get::<_,String>(0)?, "idea":r.get::<_,String>(1)?}))
        })
        .optional()?;
    if let Some(query) = portrait
        && let Some(pin) = db
            .query_row(query.sql, ticket::params(query.args), |r| {
                Ok(json!({"name":r.get::<_,String>(0)?,"fingerprint":r.get::<_,String>(1)?}))
            })
            .optional()?
    {
        let design = selected.as_mut().context("固定的竖屏模板缺少默认创意")?;
        ensure!(design["name"] == pin["name"], "默认创意与固定模板不一致");
        design["portrait_template"] = pin;
    }
    Ok(selected)
}

fn list(db: &Connection, uid: i64) -> Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT kind,name,idea,is_default FROM member_designs
         WHERE member_id=? ORDER BY kind,is_default DESC,name",
    )?;
    let rows = query.query_map([uid], |r| {
        Ok(
            json!({"kind":r.get::<_,String>(0)?, "name":r.get::<_,String>(1)?,
            "idea":r.get::<_,String>(2)?, "default":r.get::<_,bool>(3)?}),
        )
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

fn kind(value: &str) -> Result<&'static str> {
    match value {
        "live" | "直播" => Ok("live"),
        "radio" | "电台" => Ok("radio"),
        _ => bail!("创意类型请选择 live 或 radio"),
    }
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let m = profile::current(root)?;
    let mut db = open(root)?;
    match args {
        [action, ty, name, rest @ ..]
            if ty == "live"
                && (action == "inspect" && rest.is_empty()
                    || action == "pin" && rest.len() == 1) =>
        {
            let info = profile::brief(root, &m)?;
            let meta = json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,
                "design":info["preferences"]["live"],"color":info["palette"]});
            let actual = render::portrait_signature(root, &meta, name)?;
            if let [expected] = rest {
                ensure!(expected == &actual, "待固定模板和预览不一致，请重新核对");
                choose(&mut db, m.id, "live", name, Some(&actual))?;
            }
            let current = active(&db, m.id, "live")?;
            let pin = &current.as_ref().unwrap_or(&Value::Null)["portrait_template"];
            println!(
                "{}",
                json!({"member_id":m.id.to_string(),"name":name,"fingerprint":actual,
                "pinned":pin["name"] == *name && pin["fingerprint"] == actual})
            );
            return Ok(());
        }
        [action] if action == "list" => {}
        [action, ty, name, idea] if action == "save" => {
            save(&db, m.id, kind(ty)?, name.trim(), idea.trim())?
        }
        [action, ty, name] if action == "use" => select(&mut db, m.id, kind(ty)?, name.trim())?,
        _ => bail!(
            "用法：design list | design save live或radio 名称 说明 | design use live或radio 名称 | design inspect live 名称 | design pin live 名称 预览指纹"
        ),
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"member_id":m.id.to_string(), "name":m.name, "designs":list(&db,m.id)?})
        )?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn different_members_and_programs_keep_their_own_choices() -> Result<()> {
        let root = Path::new(ROOT)
            .join(".tmp")
            .join(Uuid::new_v4().to_string());
        let mut db = open(&root)?;
        seed(&db, 7, "live", "初版", "原始")?;
        seed(&db, 7, "live", "重读", "不应覆盖")?;
        save(&db, 7, "radio", "初版", "电台版")?;
        save(&db, 8, "live", "初版", "其他成员")?;
        save(&db, 7, "live", "新作", "新方向")?;
        assert_eq!(active(&db, 7, "live")?.unwrap()["idea"], "原始");
        select(&mut db, 7, "live", "新作")?;
        save(&db, 7, "live", "新作", "更新")?;
        assert!(select(&mut db, 7, "live", "不存在").is_err());
        assert!(save(&db, 7, "live", "", "空名").is_err());
        assert!(kind("other").is_err());
        drop(db);
        let db = open(&root)?;
        assert_eq!(active(&db, 7, "live")?.unwrap()["idea"], "更新");
        assert_eq!(active(&db, 7, "radio")?.unwrap()["idea"], "电台版");
        assert_eq!(active(&db, 8, "live")?.unwrap()["idea"], "其他成员");
        assert!(active(&db, 8, "radio")?.is_none());
        assert_eq!(list(&db, 7)?.len(), 3);
        let mut db = db;
        let hash = "a".repeat(64);
        choose(&mut db, 7, "live", "新作", Some(&hash))?;
        assert!(select(&mut db, 7, "live", "初版").is_err());
        assert!(choose(&mut db, 7, "live", "不存在", Some(&hash)).is_err());
        select(&mut db, 7, "radio", "初版")?;
        select(&mut db, 8, "live", "初版")?;
        let current = active(&db, 7, "live")?.unwrap();
        assert_eq!(current["name"], "新作");
        assert_eq!(current["portrait_template"]["fingerprint"], hash);
        assert!(active(&db, 7, "radio")?.unwrap()["portrait_template"].is_null());
        assert!(active(&db, 8, "live")?.unwrap()["portrait_template"].is_null());
        db.execute(
            "DELETE FROM member_designs WHERE member_id=7 AND kind='live'",
            [],
        )?;
        assert!(active(&db, 7, "live").is_err());
        drop(db);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
