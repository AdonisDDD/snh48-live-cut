use super::*;
use rusqlite::{Connection, OptionalExtension, params};

pub struct Member {
    pub id: i64,
    pub name: String,
    pub group: String,
    pub team: Option<String>,
}

pub fn resolve(root: &Path, key: &str) -> Result<Member> {
    let db = members::local(root)?;
    let mut stmt = db.prepare(
        "SELECT id,owner_name,group_name,team FROM members
   WHERE CASE WHEN ?1 IS NULL THEN owner_name=?2 ELSE id=?1 END",
    )?;
    let mut rows = stmt.query(params![key.parse::<i64>().ok(), key])?;
    let row = rows.next()?.context("未找到成员，请先核对本地成员库")?;
    let id: Option<i64> = row.get(0)?;
    let name = row.get(1)?;
    let group = row.get(2)?;
    let team = row.get(3)?;
    ensure!(
        rows.next()?.is_none(),
        "姓名重复，请通过 members find 核对后指定成员 ID"
    );
    Ok(Member {
        id: id.context("缺少稳定成员 ID，保留资料但无法安全绑定")?,
        name,
        group,
        team,
    })
}

pub(crate) fn colors(root: &Path) -> Result<Connection> {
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
    if legacy && !migrated {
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
    if legacy && !migrated {
        let count: i64 = tx.query_row("SELECT count(*) FROM old_colors", [], |r| r.get(0))?;
        let copied=tx.execute("INSERT INTO support_colors SELECT m.id,c.* FROM old_colors c JOIN roster.members m
   ON m.owner_name=c.member WHERE m.id IS NOT NULL AND (SELECT count(*) FROM roster.members WHERE owner_name=c.member)=1",[])?;
        ensure!(copied as i64 == count, "旧配色无法唯一绑定，已取消迁移");
        tx.execute_batch("DROP TABLE old_colors;")?;
    }
    tx.commit()?;
    Ok(db)
}

pub fn palette(root: &Path, m: &Member) -> Result<Option<Value>> {
    let db = colors(root)?;
    Ok(db.query_row("SELECT coalesce(official_hex,on_dark),on_light,on_dark,underline,paper,source FROM support_colors WHERE member_id=?",[m.id],|r|{
 let [main,ink,pink,mark,paper,source]=[0,1,2,3,4,5].map(|i|r.get::<_,String>(i));
 Ok(json!({"main":main?,"ink":ink?,"pink":pink?,"mark":mark?,"paper":paper?,"source":source?}))
 }).optional()?)
}

pub fn set_color(root: &Path, m: &Member, hex: &str, source: &str) -> Result<()> {
    ensure!(
        hex.len() == 7 && hex.starts_with('#') && hex[1..].bytes().all(|c| c.is_ascii_hexdigit()),
        "请提供 #RRGGBB"
    );
    let user = source == "user";
    ensure!(
        user || source.starts_with("https://") && source.len() > 8,
        "来源请填 user 或公开资料 HTTPS 链接"
    );
    let db = colors(root)?;
    let mix = |white: u32, percent: u32| {
        let [r, g, b] = [1, 3, 5].map(|i| {
            (u32::from_str_radix(&hex[i..i + 2], 16).unwrap() * (100 - percent) + white * percent)
                / 100
        });
        format!("#{r:02x}{g:02x}{b:02x}")
    };
    let n=db.execute("INSERT INTO support_colors VALUES(?1,?2,?3,?3,?4,?3,?5,?6,?7)
 ON CONFLICT(member_id) DO UPDATE SET member=excluded.member,color_name=excluded.color_name,official_hex=excluded.official_hex,on_light=excluded.on_light,on_dark=excluded.on_dark,underline=excluded.underline,paper=excluded.paper,source=excluded.source WHERE ?8",
 params![m.id,m.name,hex,mix(0,40),mix(255,65),mix(255,94),if user{"用户指定"}else{source},user])?;
    ensure!(n == 1, "已有配色，网页资料不能覆盖已录入的颜色");
    Ok(())
}

const PREFIX: &str = "window.IdolCut=";
pub fn current(root: &Path) -> Result<Member> {
    let data = fs::read_to_string(root.join("data/current.js")).context("请先用 use 选择成员")?;
    let v: Value = serde_json::from_str(data.strip_prefix(PREFIX).context("成员配置格式有误")?)?;
    resolve(root, v["id"].as_str().context("缺少成员 ID")?)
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
    let color = palette(root, m)?;
    let data = json!({"id":m.id.to_string(),"name":m.name,"group":m.group,"team":m.team,"color":color,"recordings":list,"collection":collection});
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
    #[serde(skip_serializing_if = "Option::is_none")]
    style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    column: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    station: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cover_asset: Option<String>,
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

fn configured(root: &Path) -> Result<serde_json::Map<String, Value>> {
    let path = root.join("Config/member.json");
    if !path.try_exists()? {
        return Ok(serde_json::Map::new());
    }
    serde_json::from_slice(&fs::read(path)?).context("成员专属配置应以成员 ID 为键")
}

fn preferences(root: &Path, id: i64) -> Result<Preferences> {
    match configured(root)?.remove(&id.to_string()) {
        Some(item) => serde_json::from_value(item).context("当前成员的专属配置格式不正确"),
        None => Ok(Preferences::default()),
    }
}

pub fn seed_designs(root: &Path, roster: &Connection, db: &mut Connection) -> Result<()> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    for (key, value) in configured(root)? {
        let uid: i64 = key.parse().context("成员配置的键需要使用稳定 ID")?;
        let known: bool = roster.query_row(
            "SELECT EXISTS(SELECT 1 FROM members WHERE id=?)",
            [uid],
            |r| r.get(0),
        )?;
        if !known || uid <= 0 {
            continue;
        }
        let prefs: Preferences = serde_json::from_value(value)
            .with_context(|| format!("成员 {uid} 的配置格式不正确"))?;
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
pub fn design(root: &Path, id: i64, radio: bool) -> Result<Value> {
    let prefs = preferences(root, id)?;
    let visual = if radio { prefs.radio } else { prefs.live };
    match visual {
        Some(style) => Ok(serde_json::to_value(style)?),
        None => Ok(json!({})),
    }
}

pub fn brief(root: &Path, m: &Member) -> Result<Value> {
    let prefs = preferences(root, m.id)?;
    let color = palette(root, m)?.map(|v| v["main"].clone());
    let db = designs::open(root)?;
    Ok(
        json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"team":m.team,
        "color":color,"preferences":prefs,
        "creatives":{"live":designs::active(&db,m.id,"live")?,
                     "radio":designs::active(&db,m.id,"radio")?}}),
    )
}
