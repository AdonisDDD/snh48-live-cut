use super::*;
use rusqlite::{Connection, OptionalExtension, params};

pub struct Member {
    pub id: i64,
    pub name: String,
    pub group: String,
    pub team: Option<String>,
}

pub fn resolve(root: &Path, key: &str) -> Result<Member> {
    resolve_in(&members::local(root)?, key)
}
pub(crate) fn resolve_in(db: &Connection, key: &str) -> Result<Member> {
    let plan = domain::boundary::member_query(key, domain::directory::parse_id(key.as_bytes()));
    let mut stmt = db.prepare(plan.sql)?;
    let mut rows = stmt.query(ticket::params(plan.args))?;
    let row = rows.next()?.context("未找到成员，请先核对本地成员库")?;
    let id: Option<i64> = row.get(0)?;
    let name = row.get(1)?;
    let group = row.get(2)?;
    let team = row.get(3)?;
    let id =
        domain::directory::unique_id(id, rows.next()?.is_some()).map_err(anyhow::Error::msg)?;
    Ok(Member {
        id,
        name,
        group,
        team,
    })
}

pub(crate) fn colors(root: &Path) -> Result<Connection> {
    if let Some(db) = control::inspection(root, "data/support_colors.sqlite3")? {
        return Ok(db);
    }
    let mut db = Connection::open(root.join("data/support_colors.sqlite3"))?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let legacy: bool = tx.query_row(
        "SELECT count(*)>0 FROM pragma_table_info('support_colors') WHERE name='member'",
        [],
        |r| r.get(0),
    )?;
    let migrated: bool = tx.query_row(
        "SELECT count(*)>0 FROM pragma_table_info('support_colors') WHERE name='member_id'",
        [],
        |r| r.get(0),
    )?;
    let rename = domain::cast::needs_migration(legacy, migrated);
    if rename {
        // 空项目可先建配色表。只有迁移旧版姓名绑定时才需要真实名册。
        let path = root.join("data/members.sqlite3");
        ensure!(path.is_file(), "旧配色迁移需要先导入成员名册");
        tx.execute(
            "ATTACH DATABASE ? AS roster",
            [path.to_str().context("名册路径无效")?],
        )?;
        tx.execute_batch("ALTER TABLE support_colors RENAME TO old_colors;")?;
    }
    tx.execute_batch("CREATE TABLE IF NOT EXISTS support_colors(
 member_id INTEGER PRIMARY KEY,member TEXT NOT NULL,color_name TEXT NOT NULL,official_hex TEXT,
 on_light TEXT NOT NULL,on_dark TEXT NOT NULL,underline TEXT NOT NULL,paper TEXT NOT NULL,source TEXT NOT NULL);")?;
    tx.execute_batch("CREATE TABLE IF NOT EXISTS palette_order(member_id INTEGER PRIMARY KEY, codes TEXT NOT NULL)")?;
    if rename {
        let mut lookup = tx.prepare(
            "SELECT c.rowid,coalesce(min(m.id),0),count(m.owner_name)
            FROM old_colors c LEFT JOIN roster.members m ON m.owner_name=c.member GROUP BY c.rowid",
        )?;
        let rows = lookup
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, usize>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(lookup);
        for (row, id, count) in rows {
            let exists =
                ledger::exists(&tx, "SELECT 1 FROM support_colors WHERE member_id=?", [id])?;
            ensure!(
                domain::import_member(id, id, count, exists),
                "旧配色无法唯一绑定，已取消迁移"
            );
            ensure!(
                tx.execute(
                    "INSERT INTO support_colors SELECT ?,c.* FROM old_colors c WHERE c.rowid=?",
                    params![id, row]
                )? == 1,
                "旧配色迁移失败"
            );
        }
        tx.execute_batch("DROP TABLE old_colors;")?;
    }
    tx.commit()?;
    Ok(db)
}

pub(crate) use crate::roster::penlight;

pub struct Palette {
    pub value: Option<Value>,
    pub notice: Option<&'static str>,
}

pub fn palette_info(root: &Path, m: &Member) -> Result<Palette> {
    palette_in(&colors(root)?, m)
}
pub(crate) fn palette_in(db: &Connection, m: &Member) -> Result<Palette> {
    let query = domain::cast::palette(m.id);
    let mut value = db
        .query_row(query.sql, ticket::params(query.args), |r| {
            let [main, ink, pink, mark, paper, source] =
                [0, 1, 2, 3, 4, 5].map(|i| r.get::<_, String>(i));
            Ok(json!({"main":main?,"ink":ink?,"pink":pink?,"mark":mark?,"paper":paper?,"source":source?}))
        })
        .optional()?;
    if let Some(v) = &mut value {
        let hex = v["main"].as_str().context("缺少主色")?;
        let ordered = match penlight::ordered(db, m.id, hex)? {
            Ok(colors) => colors,
            Err(notice) => {
                return Ok(Palette {
                    value: None,
                    notice: Some(notice),
                });
            }
        };
        v["ordered"] = Value::Array(
            ordered
                .into_iter()
                .map(|(id, name, hex)| json!({"id":id,"name":name,"hex":hex}))
                .collect(),
        );
    }
    Ok(Palette {
        value,
        notice: None,
    })
}

pub fn choose(root: &Path, m: &Member) -> Result<()> {
    let output = Command::new(
        ledger::tool(root, ".tools/bin/palette")
            .context("请用技能的 install --palette 构建点选工具")?,
    )
    .stderr(Stdio::inherit())
    .output()
    .context("请用技能的 install --palette 构建点选工具")?;
    if !output.status.success() || output.stdout.is_empty() {
        reply::put(
            json!({"status":"cancelled","error":"selection_incomplete","changed":false,"next":"choose_color"}),
        );
        bail!("已取消，配色未变");
    }
    let ids = std::str::from_utf8(&output.stdout)?
        .trim()
        .split(',')
        .map(str::to_owned)
        .collect::<Vec<_>>();
    save_selection(root, m, &ids)
}

pub(crate) fn save_selection(root: &Path, m: &Member, codes: &[String]) -> Result<()> {
    save_colors(root, m, codes, "用户点选")
}

fn named(raw: &str) -> Result<String> {
    ensure!(!raw.trim().is_empty(), "色名为空");
    let rows = SWATCHES
        .lines()
        .skip(1)
        .map(str::as_bytes)
        .collect::<Vec<_>>();
    let id =
        domain::wire::named(&rows, raw.as_bytes()).context("色名未唯一精确匹配，请点选色卡")?;
    Ok(std::str::from_utf8(id)?.to_owned())
}
pub fn by_name(root: &Path, m: &Member, names: &[String]) -> Result<()> {
    let codes = names.iter().map(|s| named(s)).collect::<Result<Vec<_>>>()?;
    save_colors(root, m, &codes, "用户指定色名")
}
fn save_colors(root: &Path, m: &Member, codes: &[String], source: &str) -> Result<()> {
    let hex = penlight::selection(codes).context("请按顺序选择不重复的有效色卡编号")?[0].2;
    let mut db = colors(root)?;
    let tx = db.transaction()?;
    let mix = |white: u8, percent: u8| {
        let [r, g, b] = [1, 3, 5].map(|i| {
            domain::tint(
                u8::from_str_radix(&hex[i..i + 2], 16).unwrap(),
                white,
                percent,
            )
        });
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    tx.execute(
        "INSERT INTO support_colors VALUES(?1,?2,?3,?3,?4,?3,?5,?6,?7)
        ON CONFLICT(member_id) DO UPDATE SET member=excluded.member,color_name=excluded.color_name,
        official_hex=excluded.official_hex,on_light=excluded.on_light,on_dark=excluded.on_dark,
        underline=excluded.underline,paper=excluded.paper,source=excluded.source",
        params![
            m.id,
            m.name,
            hex,
            mix(0, 40),
            mix(255, 65),
            mix(255, 94),
            source
        ],
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO palette_order VALUES(?,?)",
        params![m.id, serde_json::to_string(codes)?],
    )?;
    tx.commit()?;
    Ok(())
}

const PREFIX: &str = "window.IdolCut=";
pub fn current_id(root: &Path) -> Result<String> {
    let data = fs::read_to_string(ledger::safe(root, "data/current.js")?)
        .context("请先用 use 选择成员")?;
    let v: Value = serde_json::from_str(data.strip_prefix(PREFIX).context("成员配置格式有误")?)?;
    Ok(v["id"].as_str().context("缺少成员 ID")?.to_owned())
}
pub fn current(root: &Path) -> Result<Member> {
    resolve(root, &current_id(root)?)
}

pub fn publish(root: &Path, m: &Member, db: &Connection) -> Result<()> {
    let mut stmt=db.prepare("SELECT live_id,started_at,kind,title,status,source_path,edit_status,output_dir FROM recordings WHERE member_id=? ORDER BY started_at DESC")?;
    let mut rows = stmt.query([m.id])?;
    let mut list = Vec::new();
    while let Some(r) = rows.next()? {
        let text = |i| r.get::<_, Option<String>>(i);
        list.push(json!({"id":text(0)?,"date":text(1)?,"kind":text(2)?,"title":text(3)?,"status":text(4)?,"path":text(5)?,"edit":text(6)?,"output":text(7)?}));
    }
    let mut collection = Value::Null;
    if let Ok(bytes) = fs::read(root.join("data/collection.json")) {
        let config: Value = serde_json::from_slice(&bytes)?;
        let find = |k: &str| list.iter().find(|x| x["id"] == config[k]);
        if let (Some(v), Some(r)) = (find("video"), find("radio")) {
            collection = json!({"sources":[v["path"],r["path"]],"dates":[v["date"],r["date"]],"key":config["selectionKey"],"ids":[v["id"],r["id"]]});
        }
    }
    let Palette {
        value: color,
        notice,
    } = palette_info(root, m)?;
    let data = json!({"id":m.id.to_string(),"name":m.name,"group":m.group,"team":m.team,"color":color,"color_notice":notice,"recordings":list,"collection":collection});
    let tmp = root.join(format!("data/.{}.tmp", Uuid::new_v4()));
    fs::write(&tmp, format!("{PREFIX}{data}\n"))?;
    fs::rename(tmp, root.join("data/current.js"))?;
    Ok(())
}

// 只向当前任务返回该成员的制作参考，合集标识仍需按登录账号回读。
// 未配置的成员不能继承其他成员的模板或合集。
#[derive(serde::Deserialize, serde::Serialize, Default)]
#[serde(deny_unknown_fields)]
struct Preferences {
    live: Option<VisualStyle>,
    radio: Option<VisualStyle>,
    season: Option<SeasonHint>,
}
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct VisualStyle {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    chapter_templates: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    motion_templates: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mark_templates: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scenes: Option<std::collections::BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    station: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    assets: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover_rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expressions: Option<String>,
}
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct SeasonHint {
    title: String,
    section: String,
    season_id: String,
    section_id: String,
}

pub fn season_hint(db: &Connection, id: i64) -> Result<Option<(String, [String; 2])>> {
    Ok(preferences(db, id)?.season.map(|v| {
        (
            format!("{}/{}", v.season_id, v.section_id),
            [v.title, v.section],
        )
    }))
}

pub fn mode(db: &Connection, id: i64) -> Result<&'static str> {
    let plan = domain::source::setting(id, domain::source::MemberField::Mode);
    let value: Option<String> = db
        .query_row(plan.sql, ticket::params(plan.args), |r| r.get(0))
        .optional()?;
    domain::source::member_mode(value.as_deref()).context("成员模式无效，请先核对设置")
}

fn preferences(db: &Connection, id: i64) -> Result<Preferences> {
    let plan = domain::source::setting(id, domain::source::MemberField::Preferences);
    let raw: Option<String> = db
        .query_row(plan.sql, ticket::params(plan.args), |r| r.get(0))
        .optional()?;
    serde_json::from_str(domain::source::preferences(raw.as_deref())).context("成员偏好格式不正确")
}

// Import legacy local preferences atomically. Never overwrite a subsequent DB edit.
pub fn import_legacy(root: &Path, roster: &Connection, db: &Connection) -> Result<()> {
    if ledger::exists(db, "SELECT 1 FROM settings_migration WHERE legacy=1", [])? {
        return Ok(());
    }
    let path = ledger::safe(root, "Config/member.json")?;
    if !path.try_exists()? {
        return Ok(());
    }
    let items: serde_json::Map<String, Value> = serde_json::from_slice(&fs::read(path)?)?;
    let tx = db.unchecked_transaction()?;
    for (key, value) in items {
        let id: i64 = key.parse()?;
        ensure!(id > 0 && key == id.to_string(), "旧配置成员 ID 无效");
        let _: Preferences = serde_json::from_value(value.clone())
            .with_context(|| format!("成员 {id} 的配置格式不正确"))?;
        let exists = ledger::exists(&tx, "SELECT 1 FROM member_settings WHERE member_id=?", [id])?;
        let (actual, count): (i64, usize) = roster.query_row(
            "SELECT coalesce(min(id),0),count(*) FROM members WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(count == 1, "旧配置未唯一对应成员");
        if domain::import_member(id, actual, count, exists) {
            tx.execute(
                "INSERT INTO member_settings(member_id,preferences) VALUES(?,?)",
                params![id, value.to_string()],
            )?;
        }
    }
    tx.execute("INSERT INTO settings_migration VALUES(1)", [])?;
    Ok(tx.commit()?)
}

pub fn settings(root: &Path, db: &Connection, key: &str, args: &[&str]) -> Result<()> {
    if let ["keywords", rest @ ..] = args {
        let owner = if key == "global" {
            0
        } else {
            let id = resolve(root, key)?.id;
            ensure!(id > 0, "无效成员 ID");
            id
        };
        if let ["person", person, aliases @ ..] = rest {
            let target = resolve(root, person)?;
            return keywords::person(db, owner, target.id, &target.name, aliases);
        }
        return keywords::settings(db, owner, rest);
    }
    let m = resolve(root, key)?;
    import_legacy(root, &members::local(root)?, db)?;
    match args {
        [] => (),
        [choice @ ("serial" | "direct")] => {
            let tx = db.unchecked_transaction()?;
            let before = serde_json::to_value(preferences(&tx, m.id)?)?;
            let changes = tx.execute(
                "INSERT INTO member_settings(member_id,mode) VALUES(?,?)
                ON CONFLICT(member_id) DO UPDATE SET mode=excluded.mode",
                params![m.id, choice],
            )?;
            ensure!(
                domain::member_write(
                    m.id,
                    resolve(root, key)?.id,
                    changes,
                    mode(&tx, m.id)? == *choice,
                    before == serde_json::to_value(preferences(&tx, m.id)?)?
                ),
                "成员或偏好发生变化"
            );
            tx.commit()?;
        }
        ["update"] => {
            let patch: Value = serde_json::from_reader(std::io::stdin())?;
            let fields = patch.as_object().context("请提供成员偏好 JSON 对象")?;
            ensure!(
                !fields.is_empty()
                    && fields
                        .keys()
                        .all(|k| matches!(k.as_str(), "live" | "radio" | "season")),
                "仅支持 live、radio、season，模式请单独设置"
            );
            let tx = db.unchecked_transaction()?;
            let prior = mode(&tx, m.id)?;
            let text = patch.to_string();
            let merge = domain::source::merge_preferences(m.id, &text);
            let merged: String =
                tx.query_row(merge.sql, ticket::params(merge.args), |r| r.get(0))?;
            let _: Preferences = serde_json::from_str(&merged).context("成员偏好格式不正确")?;
            let write = domain::source::save_preferences(m.id, &merged);
            let changes = tx.execute(write.sql, ticket::params(write.args))?;
            let read = domain::source::setting(m.id, domain::source::MemberField::Preferences);
            let saved: String = tx.query_row(read.sql, ticket::params(read.args), |r| r.get(0))?;
            if fields.contains_key("season") {
                tx.execute(
                    "UPDATE season_routes SET confirmed=0 WHERE member_id=?",
                    [m.id],
                )?;
                if let Some((target, names)) = season_hint(&tx, m.id)? {
                    audit::target(&target)?;
                    if ledger::exists(
                        &tx,
                        "SELECT 1 FROM member_accounts WHERE member_id=?",
                        [m.id],
                    )? {
                        audit::configure(&tx, root, m.id, &target, Some(&names))?;
                    }
                }
            }
            ensure!(
                domain::member_write(
                    m.id,
                    resolve(root, key)?.id,
                    changes,
                    saved == merged,
                    mode(&tx, m.id)? == prior
                ),
                "成员或模式发生变化"
            );
            tx.commit()?;
        }
        _ => bail!("用法：settings 姓名或ID [serial|direct|update]"),
    }
    let value = brief(root, &m)?;
    println!("{}", serde_json::to_string_pretty(&value)?);
    reply::put(json!({"profile":value,"next":"none"}));
    Ok(())
}

pub fn seed_designs(root: &Path, roster: &Connection, db: &mut Connection) -> Result<()> {
    let settings = recordings::open(root)?;
    import_legacy(root, roster, &settings)?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut stmt = settings.prepare("SELECT member_id FROM member_settings")?;
    for uid in stmt.query_map([], |r| r.get::<_, i64>(0))? {
        let uid = uid?;
        let prefs = preferences(&settings, uid)?;
        for (kind, style) in [("live", prefs.live), ("radio", prefs.radio)] {
            let Some(style) = style else { continue };
            let Some(idea) = style
                .style
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let name = if kind == "radio" {
                style.station
            } else {
                style.column
            };
            let name = name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("初始创意");
            designs::seed(&tx, uid, kind, name, idea)?;
        }
    }
    tx.commit()?;
    Ok(())
}

// 渲染器只接收本人的当前节目偏好。没有预设也可以独立设计。
pub fn design(db: &Connection, id: i64, radio: bool) -> Result<Value> {
    let prefs = preferences(db, id)?;
    let visual = domain::source::style(prefs.live, prefs.radio, radio);
    match visual {
        Some(style) => Ok(serde_json::to_value(style)?),
        None => Ok(json!({})),
    }
}

pub fn brief(root: &Path, m: &Member) -> Result<Value> {
    let settings = recordings::open(root)?;
    import_legacy(root, &members::local(root)?, &settings)?;
    let prefs = preferences(&settings, m.id)?;
    let mode = mode(&settings, m.id)?;
    let Palette {
        value: palette,
        notice,
    } = palette_info(root, m)?;
    let color = palette.as_ref().map(|v| v["main"].clone());
    let account: Option<String> = settings
        .query_row(
            "SELECT uid FROM member_accounts WHERE member_id=?",
            [m.id],
            |r| r.get(0),
        )
        .optional()?;
    let db = designs::open(root)?;
    Ok(
        json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"team":m.team,
        "color":color,"palette":palette,"color_notice":notice,"account_uid":account,"preferences":prefs,"mode":mode,"keywords":keywords::list(&settings,m.id)?,
        "creatives":{"live":designs::active(&db,m.id,"live")?,
                     "radio":designs::active(&db,m.id,"radio")?}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_color_migration_rolls_back() -> Result<()> {
        let tmp = tempfile::tempdir_in(Path::new(ROOT).join(".tmp"))?;
        let root = tmp.path();
        fs::create_dir(root.join("data"))?;
        let roster = Connection::open(root.join("data/members.sqlite3"))?;
        roster.execute_batch(
            "CREATE TABLE members(id INTEGER,owner_name TEXT);
            INSERT INTO members VALUES(7,'同名'),(8,'同名');",
        )?;
        let path = root.join("data/support_colors.sqlite3");
        Connection::open(&path)?.execute_batch("CREATE TABLE support_colors(
           member TEXT,color_name TEXT,official_hex TEXT,on_light TEXT,on_dark TEXT,underline TEXT,paper TEXT,source TEXT);
           INSERT INTO support_colors VALUES('同名','蓝色','#0000FF','a','b','c','d','测试');")?;
        assert!(colors(root).is_err());
        assert!(ledger::exists(
            &Connection::open(&path)?,
            "SELECT 1 FROM support_colors WHERE member='同名'",
            []
        )?);
        roster.execute("DELETE FROM members WHERE id=8", [])?;
        assert!(ledger::exists(
            &colors(root)?,
            "SELECT 1 FROM support_colors WHERE member_id=7",
            []
        )?);
        Ok(())
    }
    #[test]
    fn isolated_preferences_and_no_credentials() -> Result<()> {
        let root = tempfile::tempdir_in(Path::new(ROOT).join(".tmp"))?;
        let root = root.path();
        fs::create_dir_all(root.join("Config"))?;
        let path = root.join("Config/member.json");
        let roster = Connection::open_in_memory()?;
        roster.execute_batch("CREATE TABLE members(id INTEGER PRIMARY KEY);INSERT INTO members VALUES(1),(2),(3),(4);")?;
        let db = recordings::open(root)?;
        assert!(preferences(&db, 1)?.season.is_none());
        let mut values = json!({
              "1":{"season":{"title":"示例合集","section":"正片","season_id":"2","section_id":"3"}},
              "3":{"live":{"cover_rule":"保留原色"},"radio":{"style":"留白和手写诗行"}},
              "4":{"cookie":"unexpected"}
        });
        fs::write(&path, serde_json::to_vec(&values)?)?;
        assert!(import_legacy(root, &roster, &db).is_err());
        assert!(preferences(&db, 1)?.season.is_none());
        values.as_object_mut().unwrap().remove("4");
        fs::write(&path, serde_json::to_vec(&values)?)?;
        import_legacy(root, &roster, &db)?;
        assert_eq!(preferences(&db, 1)?.season.unwrap().section_id, "3");
        let other = preferences(&db, 2)?;
        assert!(other.season.is_none() && other.radio.is_none() && other.live.is_none());
        assert_eq!(design(&db, 1, false)?, json!({}));
        assert_eq!(design(&db, 2, true)?, json!({}));
        assert_eq!(design(&db, 3, false)?, json!({"cover_rule":"保留原色"}));
        assert_eq!(design(&db, 3, true)?, json!({"style":"留白和手写诗行"}));
        assert!(
            db.execute("UPDATE member_settings SET mode='auto'", [])
                .is_err()
        );
        db.execute(
            "UPDATE member_settings SET mode='direct',preferences='{}' WHERE member_id=3",
            [],
        )?;
        drop(db);
        let db = recordings::open(root)?;
        import_legacy(root, &roster, &db)?;
        assert_eq!(design(&db, 3, true)?, json!({}));
        assert_eq!(mode(&db, 3)?, "direct");
        assert_eq!(mode(&db, 2)?, "serial");
        assert_eq!(mode(&db, 1)?, "serial");
        Ok(())
    }
}
