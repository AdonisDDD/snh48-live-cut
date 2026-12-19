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
    tx.execute_batch("CREATE TABLE IF NOT EXISTS palette_order(member_id INTEGER PRIMARY KEY, codes TEXT NOT NULL)")?;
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

pub mod penlight {
    include!("../../../roster/src/penlight.rs");
}

pub struct Palette {
    pub value: Option<Value>,
    pub notice: Option<&'static str>,
}

// 旧项目的 setup.rs 仍调用此入口，沿用原返回类型。
#[allow(dead_code)]
pub fn palette(root: &Path, m: &Member) -> Result<Option<Value>> {
    Ok(palette_info(root, m)?.value)
}

pub fn palette_info(root: &Path, m: &Member) -> Result<Palette> {
    let db = colors(root)?;
    let mut value=db.query_row("SELECT coalesce(official_hex,on_dark),on_light,on_dark,underline,paper,source FROM support_colors WHERE member_id=?",[m.id],|r|{
 let [main,ink,pink,mark,paper,source]=[0,1,2,3,4,5].map(|i|r.get::<_,String>(i));
 Ok(json!({"main":main?,"ink":ink?,"pink":pink?,"mark":mark?,"paper":paper?,"source":source?}))
 }).optional()?;
    if let Some(v) = &mut value {
        let hex = v["main"].as_str().context("缺少主色")?;
        let primary = match penlight::primary_id(SWATCHES, hex) {
            Ok(id) => id,
            Err(notice) => {
                return Ok(Palette {
                    value: None,
                    notice: Some(notice),
                });
            }
        };
        let codes: Option<String> = db
            .query_row(
                "SELECT codes FROM palette_order WHERE member_id=?",
                [m.id],
                |r| r.get(0),
            )
            .optional()?;
        let selected = match codes {
            Some(raw) => serde_json::from_str::<Vec<String>>(&raw)?,
            None => vec![primary.to_owned()],
        };
        if selected.is_empty() {
            return Ok(Palette {
                value: None,
                notice: None,
            });
        }
        let (_, colors) = selection(&selected)?;
        ensure!(
            colors[0]["hex"] == v["main"],
            "应援色与色卡不一致，请重新点选"
        );
        v["ordered"] = json!(colors);
    }
    Ok(Palette {
        value,
        notice: None,
    })
}

fn selection(codes: &[String]) -> Result<(&'static str, Vec<Value>)> {
    let mut seen = HashSet::new();
    ensure!(!codes.is_empty() && codes.len() <= 24, "仅允许点选24色色卡");
    let mut colors = Vec::new();
    let mut main = "";
    for code in codes {
        ensure!(seen.insert(code), "重复颜色");
        let (_, name, color) = penlight::swatches(SWATCHES)
            .find(|(id, _, _)| *id == code)
            .context("色卡编号不存在")?;
        if colors.is_empty() {
            main = color;
        }
        colors.push(json!({"id":code,"name":name,"hex":color}));
    }
    Ok((main, colors))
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
    let (hex, _) = selection(codes)?;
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
    tx.execute("INSERT INTO support_colors VALUES(?1,?2,?3,?3,?4,?3,?5,?6,'用户点选')
 ON CONFLICT(member_id) DO UPDATE SET member=excluded.member,color_name=excluded.color_name,official_hex=excluded.official_hex,on_light=excluded.on_light,on_dark=excluded.on_dark,underline=excluded.underline,paper=excluded.paper,source=excluded.source",
        params![m.id,m.name,hex,mix(0,40),mix(255,65),mix(255,94)])?;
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
    let Palette {
        value: palette,
        notice,
    } = palette_info(root, m)?;
    let color = palette.as_ref().map(|v| v["main"].clone());
    let account: Option<String> = recordings::open(root)?
        .query_row(
            "SELECT uid FROM member_accounts WHERE member_id=?",
            [m.id],
            |r| r.get(0),
        )
        .optional()?;
    let db = designs::open(root)?;
    Ok(
        json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"team":m.team,
        "color":color,"palette":palette,"color_notice":notice,"account_uid":account,"preferences":prefs,
        "creatives":{"live":designs::active(&db,m.id,"live")?,
                     "radio":designs::active(&db,m.id,"radio")?}}),
    )
}
