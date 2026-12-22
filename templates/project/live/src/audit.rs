use super::*;
use account::{Session, number, uid};
use domain::edition;
#[path = "../../../../scripts/domain/report.rs"]
mod report;
use ledger::{now, rows, safe};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;

pub fn bv(id: &str) -> Result<()> {
    ensure!(
        id.len() == 12 && id.starts_with("BV") && id.bytes().all(|c| c.is_ascii_alphanumeric()),
        "需要完整 BV 号"
    );
    Ok(())
}
pub fn target(value: &str) -> Result<(&str, &str)> {
    let (a, b) = value
        .split_once('/')
        .context("需要 standalone 或 合集ID/小节ID")?;
    Ok((uid(a)?, uid(b)?))
}
pub fn recent(session: &Session) -> Result<BTreeMap<String, Value>> {
    let data =
        session.query("/x/web/archives?status=is_pubing%2Cpubed%2Cnot_pubed&pn=1&ps=20&coop=1")?;
    Ok(data["arc_audits"]
        .as_array()
        .context("无法确认近期稿件")?
        .iter()
        .filter_map(|v| {
            let a = &v["Archive"];
            Some((a["bvid"].as_str()?.to_owned(), a.clone()))
        })
        .collect())
}
fn creator(session: &Session, aid: &str) -> Result<Value> {
    Ok(creator_detail(session, aid)?["archive"].take())
}
fn creator_detail(session: &Session, aid: &str) -> Result<Value> {
    session.query(&format!("/x/vupre/web/archive/view?aid={}", uid(aid)?))
}
fn unattached(detail: &Value, public: &Value) -> bool {
    domain::season::unattached(
        &observe::fields(detail),
        &observe::fields(&detail["archive"]),
        &observe::fields(public),
    )
}
fn view(id: &str, owner: &str) -> Result<Value> {
    bv(id)?;
    let v = account::api(
        &format!("https://api.bilibili.com/x/web-interface/view?bvid={id}"),
        None,
    )?;
    ensure!(
        v["bvid"] == id && number(&v["owner"]["mid"]) == owner,
        "公开稿件账号或 BV 不符"
    );
    Ok(v)
}
fn matches(a: &Value, id: &str, aid: &str, owner: &str, title: &Value) -> Result<()> {
    ensure!(
        a["bvid"] == id && number(&a["aid"]) == aid,
        "稿件 BV 或 AV 号不符"
    );
    ensure!(
        title
            .as_str()
            .is_some_and(|text| domain::headline::matches(&observe::fields(a), text.as_bytes())),
        "稿件与复核时的完整标题不符"
    );
    for mid in [&a["mid"], &a["owner"]["mid"]] {
        ensure!(
            mid.is_null() || number(mid) == owner,
            "稿件账号与复核记录不符"
        )
    }
    Ok(())
}
fn state(a: &Value) -> &'static str {
    edition::label(replacement::moderation(a))
}
pub fn confirm(saved: &Value, id: &str, aid: Option<&str>) -> Result<String> {
    let owner = saved["uid"].as_str().context("缺少登录归属")?;
    let session = Session::open(owner)?;
    let aid = if let Some(a) = aid {
        uid(a)?.to_owned()
    } else {
        let entries = recent(&session)?;
        let a = entries
            .get(id)
            .context("近期 20 条中未找到该 BV，请核实原账号或指定 --aid")?;
        let aid = number(&a["aid"]);
        matches(a, id, &aid, owner, &saved["title"])?;
        aid
    };
    let a = creator(&session, &aid)?;
    matches(&a, id, &aid, owner, &saved["title"])?;
    if state(&a) == "public" {
        ensure!(
            number(&view(id, owner)?["aid"]) == aid,
            "公开稿件 AV 号不符"
        )
    }
    Ok(aid)
}
fn inspect(a: &Value, cfg: &Value, public: Option<&Value>) -> (bool, Option<bool>) {
    let zone = a["tid"] == 137
        && cfg["tid"] == 137
        && cfg["human_type2"] == 1002
        && a["human_type2"]["id"] == 1002
        && public.is_none_or(|p| p["tid"] == 137);
    let decl = &a["creation_statement"];
    let text = decl["content"]
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect::<String>();
    let code = &decl["id"];
    let statement =
        posting::statement(cfg["statement"].as_str().unwrap_or_default()).and_then(|expected| {
            let n = code
                .as_i64()
                .or_else(|| code.as_str()?.parse::<i64>().ok())?;
            Some(
                n == i64::from(expected) && posting::statement(&text).is_none_or(|i| i == expected),
            )
        });
    (zone, statement)
}
fn lookup(root: &Path, s: &Session, t: &str) -> Result<([String; 2], Value)> {
    let (sid, part) = target(t)?;
    let data = s.season(root, &["sections", sid])?;
    let parts = data["sections"]
        .as_array()
        .context("无小节信息")?
        .iter()
        .filter(|v| number(&v["section"]["id"]) == part)
        .collect::<Vec<_>>();
    let row = parts.first().context("未核实目标小节")?;
    let season = &data["season"];
    let section = &row["section"];
    let names = [
        season["title"].as_str().unwrap_or_default().to_owned(),
        section["title"].as_str().unwrap_or_default().to_owned(),
    ];
    ensure!(
        domain::season::verified(
            number(&season["mid"]) == s.owner,
            number(&season["id"]) == sid,
            valid_names(&names),
            parts.len(),
            row["episodes"].is_array(),
            section.get("season_id").is_none_or(|v| number(v) == sid)
        ),
        "无法唯一核实合集、账号和小节"
    );
    Ok((names, data))
}
fn valid_names(names: &[String; 2]) -> bool {
    names
        .iter()
        .all(|s| !s.trim().is_empty() && !s.chars().any(char::is_control))
}
fn section(
    root: &Path,
    s: &Session,
    t: &str,
    id: &str,
    aid: &str,
    title: Option<&str>,
) -> Result<bool> {
    let (sid, part) = target(t)?;
    let (_, data) = lookup(root, s, t)?;
    let mut selected = None;
    let mut others = Vec::new();
    for row in data["sections"].as_array().context("无小节信息")? {
        let info = &row["section"];
        let key = number(&info["id"]);
        uid(&key)?;
        ensure!(
            info.get("season_id").is_none_or(|v| number(v) == sid),
            "小节与合集不符，停止入集操作"
        );
        let episodes = row["episodes"].as_array().context("小节缺少单集列表")?;
        if key == part {
            ensure!(selected.is_none(), "目标小节重复");
            selected = Some(membership(episodes, id, aid, title)?);
        } else {
            others.push(membership(episodes, id, aid, None)?);
        }
    }
    domain::season::placement(selected, &others).context("未找到目标小节或稿件已在其他小节")
}
pub fn default_target(db: &Connection, member: i64) -> Result<String> {
    let preferred = profile::season_hint(db, member)?;
    let mut stmt = db.prepare(
        "SELECT season_id||'/'||section_id FROM season_routes
        WHERE member_id=? AND uid=? AND epoch=? AND confirmed=1",
    )?;
    let routes = stmt
        .query_map(
            params![
                member,
                account::binding(db, member)?,
                posting::epoch(db, member)?
            ],
            |r| r.get::<_, String>(0),
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let cached = routes.iter().map(String::as_str).collect::<Vec<_>>();
    let chosen = domain::season::default_route(preferred.as_ref().map(|v| v.0.as_str()), &cached)
        .context("未能唯一确定成员合集，先核对去向")?;
    target(chosen)?;
    Ok(chosen.to_owned())
}
pub fn cached(db: &Connection, member: i64) -> Result<()> {
    let owner = account::binding(db, member)?;
    let epoch = posting::epoch(db, member)?;
    let routes = rows(
        db,
        "SELECT season_id,section_id,season_title,section_title,checked FROM season_routes
        WHERE member_id=? AND uid=? AND epoch=? AND confirmed=1 ORDER BY checked DESC",
        params![member, owner, epoch],
    )?;
    reply::put(
        json!({"routes":routes,"next":if routes.is_empty(){"configure_season"}else{"select_confirmed_route"}}),
    );
    println!("{}", serde_json::to_string_pretty(&routes)?);
    Ok(())
}
pub fn configure(
    db: &Connection,
    root: &Path,
    member: i64,
    t: &str,
    expected: Option<&[String; 2]>,
) -> Result<()> {
    target(t)?;
    let s = Session::open(&account::binding(db, member)?).inspect_err(|_| {
        reply::put(json!({"error":"identity_unconfirmed","next":"check_original_account"}))
    })?;
    let names = route(db, root, member, &s, t, true, expected).inspect_err(|_| {
        reply::put(json!({"error":"season_unconfirmed","next":"configure_season"}))
    })?;
    reply::put(
        json!({"target":t,"season_title":names[0],"section_title":names[1],"confirmed":true}),
    );
    println!("已核实合集 {} / {} ({t})", names[0], names[1]);
    Ok(())
}
pub fn route(
    db: &Connection,
    root: &Path,
    member: i64,
    s: &Session,
    t: &str,
    refresh: bool,
    expected: Option<&[String; 2]>,
) -> Result<[String; 2]> {
    use domain::season::{Route, reuse};
    let (season, part) = target(t)?;
    let epoch = posting::epoch(db, member)?;
    let owner = account::binding(db, member)?;
    ensure!(owner == s.owner, "合集账号已换绑");
    let cached=db.query_row("SELECT member_id,uid,epoch,season_id,section_id,season_title,section_title,confirmed FROM season_routes
        WHERE member_id=? AND uid=? AND epoch=? AND season_id=? AND section_id=?",
        params![member,owner,epoch,season,part],|r|{
            let names=[r.get("season_title")?,r.get("section_title")?];
            let usable=reuse(Route{member,uid:&owner,epoch,season,part},Route{
                member:r.get("member_id")?,uid:&r.get::<_,String>("uid")?,epoch:r.get("epoch")?,
                season:&r.get::<_,String>("season_id")?,part:&r.get::<_,String>("section_id")?},
                r.get::<_,i64>("confirmed")?==1,valid_names(&names));
            Ok((names,usable))
        }).optional()?;
    if !refresh && let Some((names, true)) = cached {
        return Ok(names);
    }
    if refresh {
        db.execute("UPDATE season_routes SET confirmed=0 WHERE member_id=? AND uid=? AND epoch=? AND season_id=? AND section_id=?",
            params![member,owner,epoch,season,part])?;
    }
    let (names, _) = lookup(root, s, t)?;
    ensure!(
        expected.is_none_or(|n| *n == names),
        "合集或小节名称不符，请核实选择"
    );
    ensure!(db.execute("INSERT INTO season_routes(member_id,uid,epoch,season_id,section_id,season_title,section_title,confirmed,checked)
        SELECT ?1,?2,?3,?4,?5,?6,?7,1,?8 WHERE EXISTS(SELECT 1 FROM member_accounts WHERE member_id=?1 AND uid=?2)
        AND coalesce((SELECT epoch FROM binding_epochs WHERE member_id=?1),0)=?3
        ON CONFLICT(member_id,uid,epoch,season_id,section_id) DO UPDATE SET season_title=excluded.season_title,
        section_title=excluded.section_title,confirmed=1,checked=excluded.checked",
        params![member,owner,epoch,season,part,names[0],names[1],now()])?==1,"合集绑定已变化");
    Ok(names)
}
fn membership(items: &[Value], id: &str, aid: &str, expected: Option<&str>) -> Result<bool> {
    let mut found = false;
    for ep in items {
        let (mut bv, mut av) = (None, None);
        for v in [ep, &ep["arc"], &ep["archive"]] {
            if let Some(value) = v.get("bvid") {
                let b = value.as_str().context("合集 BV 类型不符")?;
                self::bv(b)?;
                ensure!(
                    !b.is_empty() && bv.is_none_or(|prior| prior == b),
                    "合集 BV 冲突"
                );
                bv = Some(b);
            }
            if let Some(value) = v.get("aid") {
                let a = number(value);
                uid(&a)?;
                ensure!(av.as_ref().is_none_or(|prior| *prior == a), "合集 AV 冲突");
                av = Some(a);
            }
        }
        let prior = found;
        found = domain::season::membership(found, bv, av.as_deref(), id, aid)
            .context("合集稿件缺少身份、重复或 BV 与 AV 不匹配")?;
        if !prior
            && found
            && let Some(title) = expected
        {
            ensure!(
                domain::headline::matches(&observe::fields(ep), title.as_bytes()),
                "合集单集标题缺失或与复核时的完整标题不一致"
            );
        }
    }
    Ok(found)
}
fn join(
    db: &Connection,
    root: &Path,
    s: &Session,
    p: &Value,
    t: &str,
    a: &Value,
    addition: Option<bool>,
) -> Result<bool> {
    let id = p["bvid"].as_str().context("缺少 BV")?;
    let aid = number(&a["aid"]);
    uid(&aid)?;
    matches(
        a,
        id,
        &aid,
        p["uid"].as_str().context("缺少 UID")?,
        &p["title"],
    )?;
    ensure!(
        p["target"].is_null() || p["target"] == t,
        "禁止自动移动合集"
    );
    let (_, part) = target(t)?;
    let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少原复核")?)?;
    let expected = if saved.get("title_format").is_some() {
        Some(saved["title"].as_str().context("缺少已审标题")?)
    } else {
        None
    };
    let present = section(root, s, t, id, &aid, expected)?;
    let observed = if !present {
        let Some(free) = addition else {
            println!("目标小节尚无此稿，核实后用 season add 补入，禁止重投");
            return Ok(false);
        };
        let busy = ledger::exists(
            db,
            "SELECT 1 FROM season_tasks WHERE bvid=? AND status!='pending'",
            [id],
        )?;
        ensure!(
            domain::season::add(
                addition.is_some(),
                present,
                free,
                busy,
                p["target"].is_null() || p["target"] == t,
                p["uid"] == s.owner && !aid.is_empty()
            ),
            "合集添加结果待核实或稿件已有合集，禁止重复添加"
        );
        // Persist intent before calling biliup. An ambiguous addition must be reconciled.
        let tx =
            rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
        let member = p["member_id"].as_i64().context("缺少成员")?;
        ensure!(
            account::binding(&tx, member)? == s.owner
                && saved["binding_epoch"] == posting::epoch(&tx, member)?
                && !ledger::exists(&tx, "SELECT 1 FROM season_waivers WHERE bvid=?", [id])?,
            "原账号绑定已变化或此稿已放弃入集"
        );
        if saved.get("season_delay").is_some() {
            let fresh = post(&tx, id)?;
            ensure!(
                domain::season::ready(
                    &observe::fields(&fresh),
                    &observe::fields(p),
                    aid.as_bytes()
                ) && fresh["error"].is_null(),
                "稿件或核验状态变化，停止入集"
            );
            let wake = tx.query_one(
                "SELECT next_at FROM season_wakes WHERE bvid=? AND version=?",
                params![id, fresh["version"].as_str()],
                |r| r.get(0),
            )?;
            check_timer(&tx, root, &fresh, &saved, wake)?;
        }
        ensure!(tx.execute("UPDATE posts SET season_ok=0,target=?1 WHERE bvid=?2 AND (target IS NULL OR target=?1) AND uid=?3",
            params![t,id,s.owner])?==1,"原稿去向变化");
        ensure!(tx.execute("INSERT INTO season_tasks(bvid,target,status) VALUES(?1,?2,'adding')
            ON CONFLICT(bvid) DO UPDATE SET status='adding',reason=NULL WHERE target=?2 AND status='pending'",params![id,t])?==1,"已有合集操作待核实");
        tx.commit()?;
        if let Err(error) = s.season(root, &["add", part, "--vid", id]) {
            let fault = error.downcast_ref::<account::SeasonFault>();
            let reason = domain::season::failure(
                matches!(fault, Some(account::SeasonFault::Timeout)),
                matches!(fault, Some(account::SeasonFault::Exit)),
            );
            ensure!(db.execute("UPDATE season_tasks SET status='uncertain',reason=? WHERE bvid=? AND target=? AND status='adding'",
                [reason,id,t])?==1,"入集记录变化，请先对账");
        }
        section(root, s, t, id, &aid, expected)?
    } else {
        present
    };
    let status = domain::season::resolve(observed, !present, p["season_ok"] == 1);
    ensure!(status == "verified", "未核实目标合集，先保留文件");
    let tx = db.unchecked_transaction()?;
    ensure!(tx.execute("UPDATE posts SET season_ok=1,target=?1 WHERE bvid=?2 AND (target IS NULL OR target=?1) AND uid=?3",
        params![t,id,s.owner])?==1,"原稿身份或去向变化");
    ensure!(
        tx.execute(
            "INSERT INTO season_tasks(bvid,target,status) VALUES(?1,?2,?3)
        ON CONFLICT(bvid) DO UPDATE SET status=excluded.status,reason=NULL WHERE target=?2",
            params![id, t, status]
        )? == 1,
        "合集目标冲突"
    );
    tx.commit()?;
    Ok(true)
}
const SELECT: &str = "SELECT p.*,s.snapshot FROM posts p JOIN review_seals s USING(version) JOIN candidates c ON c.clip_id=p.clip_id";
fn post(db: &Connection, id: &str) -> Result<Value> {
    bv(id)?;
    rows(db, &format!("{SELECT} WHERE p.bvid=?"), [id])?
        .pop()
        .context("未找到该稿件")
}

fn latest_edit(
    db: &Connection,
    root: &Path,
    p: &Value,
    reconcile: bool,
) -> Result<Option<replacement::Receipt>> {
    if p["aid"].is_null() {
        return Ok(None);
    }
    let id = p["bvid"].as_str().context("缺少 BV")?;
    bv(id)?;
    Ok(replacement::latest(
        db,
        &safe(root, "data")?,
        id,
        p["uid"].as_str().context("缺少原投稿账号")?,
        number(&p["aid"]).parse()?,
        reconcile,
    )?)
}

// Look up a later, explicitly authorized addition independently of the seal.
fn with_binding(db: &Connection, p: &Value, r: &Value) -> Result<Value> {
    use rusqlite::OptionalExtension;
    let mut post = p.clone();
    if db.table_exists(None, "edit_bindings")?
        && let Some((target, episode)) = db
            .query_row(
                "SELECT target,episode_id FROM edit_bindings WHERE bvid=? AND cid=?",
                params![p["bvid"].as_str(), number(&r["new_cid"])],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()?
    {
        ensure!(
            r["target"].is_null() && p["target"] == target,
            "后补合集与登记去向不符"
        );
        post["binding"] =
            json!({"target":target,"episode_id":episode.map(|s|s.parse::<u64>()).transpose()?});
    }
    Ok(post)
}

// Include pre-upgrade sidecars even when the initial public flags are all true.
// Invalid evidence protects the affected clip without stopping unrelated jobs.
pub fn edit_state(db: &Connection, root: &Path, p: &Value) -> (Option<String>, bool) {
    match latest_edit(db, root, p, false) {
        Err(_) => (None, domain::edit_current(false, false, false)),
        Ok(None) => (None, domain::edit_current(true, false, false)),
        Ok(Some(r)) => {
            let valid = with_binding(db, p, &r).is_ok_and(|post| {
                let linked = post.get("binding").is_some();
                (post["target"].is_null()
                    || (if linked { &post["binding"] } else { &r.data })["episode_id"]
                        .as_u64()
                        .is_some_and(|v| v > 0))
                    && (r.get("target").is_none() || r["target"] == post["target"] || linked)
            });
            (Some(r.stamp), domain::edit_current(valid, true, r.verified))
        }
    }
}

// A pending edit can coexist with a perfectly usable public page for the old part.
// Never substitute the creator state, season membership flag or HTTP success for
// the part identity actually served to a viewer.
fn edition(p: &Value, r: &Value, detail: &Value, public: &Value, cfg: &Value) -> Result<Value> {
    fn document(value: &Value) -> edition::Doc<'_> {
        plan::project(value, |s| (s, s.as_bytes()))
    }
    let a = &detail["archive"];
    let f = edition::Evidence {
        archive: &observe::fields(a),
        detail: &observe::fields(detail),
        public: &observe::fields(public),
        config: &document(cfg),
    };
    let verdict = edition::check(
        &document(p),
        &document(r),
        &document(detail),
        &document(public),
        &f,
    )
    .context("创作中心、公开页、合集或换片记录未一致，禁止重复上传")?;
    let cover = std::str::from_utf8(verdict.cover)?;
    Ok(serde_json::to_value(report::output(
        verdict,
        cover,
        &r["video_hash"],
    ))?)
}

fn check_edit(db: &Connection, s: &Session, p: &Value, r: &Value) -> Result<Value> {
    check_edit_for(db, s, p, r, false)
}
fn check_edit_for(
    db: &Connection,
    s: &Session,
    p: &Value,
    r: &Value,
    adding: bool,
) -> Result<Value> {
    let id = p["bvid"].as_str().context("缺少 BV")?;
    let owner = p["uid"].as_str().context("缺少原投稿账号")?;
    let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少原复核记录")?)?;
    ensure!(
        saved["uid"] == owner && saved["title"] == p["title"] && saved["version"] == p["version"],
        "初投快照与原稿不符"
    );
    ensure!(
        saved["target"] == "standalone"
            || saved["target"] == "awaiting-season"
            || saved["target"] == p["target"],
        "原合集和登记去向不符"
    );
    let aid = number(&p["aid"]);
    let detail = s.query(&format!("/x/vupre/web/archive/view?aid={}", uid(&aid)?))?;
    let a = &detail["archive"];
    match state(a) {
        "pending" => {
            ensure!(
                a["bvid"] == id && number(&a["aid"]) == aid && number(&a["mid"]) == owner,
                "创作中心稿件身份不符"
            );
            reply::put(json!({"next":"wait_for_review","verified":false,"bvid":id}));
            bail!("换片仍在审核，尚未核实公开版本，不重复上传");
        }
        "public" => (),
        _ => bail!("换片未确认公开，请在原稿核实平台状态"),
    }
    let public = view(id, owner)?;
    ensure!(
        !adding || unattached(&detail, &public),
        "换片稿件合集归属不明或冲突，禁止添加"
    );
    edition(
        &with_binding(db, p, r)?,
        r,
        &detail,
        &public,
        &saved["config"],
    )
}

fn report_edit(checked: Value) {
    if checked["verified"] != true {
        println!("未核实原单集身份，请对照换片前的证据");
        reply::append("replacements", checked);
        return;
    }
    println!(
        "{} 已公开换片，原 CID {}，现 CID {}，已核对标题、封面与去向",
        checked["bvid"], checked["old_cid"], checked["cid"]
    );
    reply::append("replacements", checked);
}

fn record_binding(
    db: &Connection,
    original: &Value,
    r: &replacement::Receipt,
    t: &str,
) -> Result<()> {
    target(t)?;
    ensure!(
        original["target"].is_null() && r["target"].is_null() && r["bv"] == original["bvid"],
        "只能对未入合集的原稿登记补入"
    );
    let id = original["bvid"].as_str().context("缺少 BV")?;
    let tx = db.unchecked_transaction()?;
    let member = original["member_id"].as_i64().context("缺少成员")?;
    let saved: Value = serde_json::from_str(original["snapshot"].as_str().context("缺少快照")?)?;
    ensure!(
        original["uid"] == account::binding(&tx, member)?
            && saved["binding_epoch"] == posting::epoch(&tx, member)?
            && !ledger::exists(&tx, "SELECT 1 FROM season_waivers WHERE bvid=?", [id])?,
        "换片稿件账号绑定已变化或已放弃入集"
    );
    tx.execute(
        "INSERT INTO edit_bindings(bvid,cid,target) VALUES(?,?,?)",
        params![id, number(&r["new_cid"]), t],
    )?;
    ensure!(
        tx.execute(
            "UPDATE posts SET public_ok=0,season_ok=0,target=?
        WHERE bvid=? AND version=? AND target IS NULL",
            params![t, id, original["version"].as_str()]
        )? == 1,
        "合集登记已变化"
    );
    tx.commit()?;
    Ok(())
}

fn commit_edit(
    db: &Connection,
    p: &Value,
    r: &replacement::Receipt,
    checked: &mut Value,
) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    store_edit(&tx, p, r, checked)?;
    tx.commit()?;
    Ok(())
}
fn store_edit(
    tx: &rusqlite::Transaction<'_>,
    p: &Value,
    r: &replacement::Receipt,
    checked: &mut Value,
) -> Result<()> {
    let id = p["bvid"].as_str().context("缺少 BV")?;
    ensure!(
        checked["verified"] == true
            && checked["bvid"] == id
            && checked["cid"] == r["new_cid"]
            && checked["video_hash"] == r["video_hash"]
            && checked["target"] == p["target"],
        "换片核验与原稿不符"
    );
    if let Some(t) = p["target"].as_str() {
        let bound = with_binding(tx, p, r)?;
        let adding = bound.get("binding").is_some();
        let plan = if adding { &bound["binding"] } else { &r.data };
        ensure!(
            plan["target"] == t
                && domain::boundary::episode_verified(
                    plan["episode_id"].as_u64(),
                    checked["episode_id"].as_u64().unwrap_or(0),
                    adding
                ),
            "缺少原单集证据或单集变化"
        );
        if adding {
            let episode = checked["episode_id"]
                .as_u64()
                .filter(|i| *i > 0)
                .context("缺少公开单集编号")?
                .to_string();
            ensure!(
                tx.execute(
                    "UPDATE edit_bindings SET episode_id=?1 WHERE bvid=?2 AND cid=?3 AND target=?4
             AND (episode_id IS NULL OR episode_id=?1)",
                    params![episode, id, number(&r["new_cid"]), t]
                )? == 1,
                "后补单集编号变化"
            );
            checked["episode_bound"] = json!(true);
        }
    }
    tx.execute(
        "INSERT INTO edit_checks VALUES(?,?,1) ON CONFLICT(bvid,receipt) DO UPDATE SET verified=1",
        params![id, r.stamp],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO edition_proofs(bvid,receipt) VALUES(?,?)",
        params![id, r.stamp],
    )?;
    ensure!(
        tx.execute(
            "UPDATE posts SET zone_ok=1,statement_ok=1,season_ok=1,public_ok=1,
         state='public',description='开放浏览',last_check=?,error=NULL
         WHERE bvid=? AND version=? AND target IS ?",
            params![now(), id, p["version"].as_str(), p["target"].as_str()]
        )? == 1,
        "原投稿版本或去向变化"
    );
    Ok(())
}

pub fn replacement_status(db: &Connection, root: &Path, id: &str) -> Result<()> {
    let p = post(db, id)?;
    let r = latest_edit(db, root, &p, false)?.context("未找到已受理的换片记录")?;
    let s = Session::open(p["uid"].as_str().context("缺少原账号")?)?;
    report_edit(check_edit(db, &s, &p, &r)?);
    Ok(())
}

// The operator supplies the pre-edit number. Neither a current page nor an
// unbound receipt may invent it. Roll back the binding on any mismatch.
pub fn historical_episode(db: &Connection, root: &Path, id: &str, original: u64) -> Result<()> {
    let p = post(db, id)?;
    let r = latest_edit(db, root, &p, true)?.context("未找到换片记录")?;
    let target = p["target"].as_str().context("原稿未登记合集")?;
    ensure!(
        original > 0
            && r.get("target").is_none()
            && r.get("episode_id").is_none()
            && with_binding(db, &p, &r)?.get("binding").is_none(),
        "只允许补录缺少原单集身份的历史回执"
    );
    let session = Session::open(p["uid"].as_str().context("缺少原账号")?)?;
    let mut requested = p.clone();
    requested["binding"] = json!({"target":target,"episode_id":original});
    let mut checked = check_edit(db, &session, &requested, &r)?;
    let tx = db.unchecked_transaction()?;
    ensure!(
        latest_edit(&tx, root, &p, true)?.is_some_and(|tip| tip.stamp == r.stamp),
        "最新换片已变化"
    );
    tx.execute(
        "INSERT INTO edit_bindings(bvid,cid,target,episode_id) VALUES(?,?,?,?)",
        params![id, number(&r["new_cid"]), target, original.to_string()],
    )?;
    store_edit(&tx, &p, &r, &mut checked)?;
    tx.commit()?;
    report_edit(checked);
    Ok(())
}

#[test]
fn only_a_unique_accepted_chain_can_supersede_the_seal() -> Result<()> {
    let d = tempfile::tempdir()?;
    let db = Connection::open_in_memory()?;
    let save = |old: u64, new: u64, code: &str| -> Result<_> {
        let mut r = json!({"cid":old,"bv":"test","uid":"7","aid":21,"parts":1,
            "title":"原稿","edit":{"aid":21,"title":"已确认标题"},"video_hash":integrity::hash(b"file")});
        let hash = integrity::hash(&serde_json::to_vec(&r)?);
        r["new_cid"] = json!(new);
        r["uploaded"] = json!({"cid":new});
        r["new_cover"] = json!("poster.jpg");
        let path = d.path().join(format!("replace-test-{old}-{hash}.json"));
        fs::write(&path, serde_json::to_vec(&r)?)?;
        fs::write(path.with_extension("status"), code)?;
        Ok(path)
    };
    let load = || replacement::latest(&db, d.path(), "test", "7", 21, false);
    assert!(load()?.is_none());
    let first = save(9, 3, "0")?;
    let last = save(3, 5, "0")?;
    let failed = save(5, 6, "-1")?;
    assert_eq!(load()?.unwrap()["new_cid"], 5);
    assert!(replacement::latest(&db, d.path(), "test", "8", 21, false).is_err());
    assert!(replacement::latest(&db, d.path(), "test", "7", 29, false).is_err());
    fs::write(failed.with_extension("status"), "")?;
    assert!(load().is_err());
    fs::write(failed.with_extension("status"), "-1")?;
    let orphan = d.path().join(format!(
        "replace-test-8-{}.status",
        integrity::hash(b"orphan")
    ));
    fs::write(&orphan, "0")?;
    assert!(load().is_err());
    fs::remove_file(orphan)?;
    fs::write(first.with_extension("status"), "0\n")?;
    let mut changed: Value = serde_json::from_slice(&fs::read(&last)?)?;
    changed["edit"]["title"] = json!("另一个标题");
    fs::write(last, serde_json::to_vec(&changed)?)?;
    assert!(load().is_err());
    save(3, 5, "0")?;
    save(6, 8, "0")?;
    assert!(load().is_err());
    Ok(())
}

#[test]
fn ambiguous_edit_requires_reconciliation_and_binds_the_observed_episode() -> Result<()> {
    let d = tempfile::tempdir()?;
    let root = d.path();
    let (db, _) = ledger::sample_post(root)?;
    let bv = db.query_row("SELECT bvid FROM posts", [], |r| r.get::<_, String>(0))?;
    let bv = bv.as_str();
    let p = post(&db, bv)?;
    let preview = cleanup::preview_id(&db, root, 7, "B")?;
    assert!(edit_state(&db, root, &p).1);
    let mut r = json!({"cid":8,"bv":bv,"uid":"7","aid":21,"parts":1,"target":null,
        "title":"原稿","edit":{"aid":21,"title":"新版"},"video_hash":integrity::hash(b"video")});
    let hash = integrity::hash(&serde_json::to_vec(&r)?);
    r["uploaded"] = json!({"cid":9});
    r["new_cid"] = json!(9);
    r["new_cover"] = json!("pic.jpg");
    let file = root.join(format!("data/replace-{bv}-8-{hash}.json"));
    fs::write(&file, serde_json::to_vec(&r)?)?;
    assert!(latest_edit(&db, root, &p, false).is_err());
    assert!(!edit_state(&db, root, &p).1);
    assert_ne!(cleanup::preview_id(&db, root, 7, "B")?, preview);
    let receipt = latest_edit(&db, root, &p, true)?.unwrap();
    db.execute(
        "INSERT INTO edit_checks VALUES(?,?,0)",
        params![bv, receipt.stamp],
    )?;
    let mut checked =
        json!({"bvid":bv,"verified":true,"cid":9,"target":null,"video_hash":r["video_hash"]});
    let mut stale = p.clone();
    stale["version"] = json!("other");
    assert!(commit_edit(&db, &stale, &receipt, &mut checked).is_err());
    assert!(!latest_edit(&db, root, &p, true)?.unwrap().verified);
    commit_edit(&db, &p, &receipt, &mut checked)?;
    assert!(edit_state(&db, root, &p).1);
    db.execute("DELETE FROM edition_proofs", [])?;
    assert!(!edit_state(&db, root, &p).1);
    commit_edit(&db, &p, &receipt, &mut checked)?;
    assert!(edit_state(&db, root, &p).1);
    assert!(!file.with_extension("status").exists());
    assert!(record_binding(&db, &stale, &receipt, "3/4").is_err());
    record_binding(&db, &p, &receipt, "3/4")?;
    assert!(record_binding(&db, &p, &receipt, "3/5").is_err());
    let linked = post(&db, bv)?;
    assert!(!edit_state(&db, root, &linked).1);
    checked["target"] = json!("3/4");
    checked["episode_id"] = json!(6);
    commit_edit(&db, &linked, &receipt, &mut checked)?;
    assert_eq!(with_binding(&db, &linked, &r)?["binding"]["episode_id"], 6);
    assert!(edit_state(&db, root, &linked).1);
    checked["episode_id"] = json!(7);
    assert!(commit_edit(&db, &linked, &receipt, &mut checked).is_err());
    fs::remove_file(file)?;
    assert!(!edit_state(&db, root, &linked).1);
    Ok(())
}

// The only command entry. Hold the original binding and task until the whole
// selection has been checked, written and read back. No remote mutation.
pub fn confirm_waiver(
    db: &Connection,
    root: &Path,
    member: i64,
    t: &str,
    ids: &[&str],
) -> Result<()> {
    target(t)?;
    ensure!(!ids.is_empty(), "需要逐条指定 BV 号");
    let tx = rusqlite::Transaction::new_unchecked(db, rusqlite::TransactionBehavior::Immediate)?;
    let owner = account::binding(&tx, member)?;
    let epoch = posting::epoch(&tx, member)?;
    let s = Session::open(&owner)?;
    for &id in ids {
        let p = post(&tx, id)?;
        let seal: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少原复核记录")?)?;
        let version = p["version"].as_str().context("缺少原版本")?;
        let aid = p["aid"].as_str().context("缺少原回执")?;
        let timed = seal.get("season_delay").is_some();
        let due = if timed {
            ensure!(
                domain::season::timed(&observe::fields(&seal), t.as_bytes()),
                "原定时入集依据不符"
            );
            tx.query_one(
                "SELECT next_at FROM season_wakes WHERE bvid=? AND version=?",
                params![id, version],
                |r| r.get(0),
            )?
        } else {
            p["submitted"].as_i64().context("缺少原提交时间")?
        };
        let archive = observe::fields(&p);
        let original = observe::fields(&seal);
        let bound = p["target"] == t
            && s.owner == owner
            && if timed {
                domain::season::current(
                    &archive,
                    &original,
                    member,
                    owner.as_bytes(),
                    epoch,
                    due,
                    now(),
                )
            } else {
                domain::season::bound_snapshot(&archive, &original, member, owner.as_bytes(), epoch)
            };
        ensure!(
            bound && latest_edit(&tx, root, &p, false)?.is_none(),
            "原账号、版本、去向或等待期未核实，或存在换片"
        );
        let detail = creator_detail(&s, aid)?;
        let a = &detail["archive"];
        let public = view(id, &owner)?;
        matches(a, id, aid, &owner, &p["title"])?;
        matches(&public, id, aid, &owner, &p["title"])?;
        let visible = state(a) == "public"
            && inspect(a, &seal["config"], Some(&public)) == (true, Some(true));
        let present = section(root, &s, t, id, aid, None)?;
        let checked = now();
        ensure!(
            domain::season::may_waive(
                bound,
                visible,
                present,
                unattached(&detail, &public),
                due,
                checked
            ),
            "未确认稿件公开且未入集，保留原待办"
        );
        let q = domain::season::absence(&archive, version, id, t, &owner, epoch, checked)
            .context("查缺依据与原稿身份不符")?;
        ensure!(
            tx.execute(q.sql, ticket::params(q.args))? == 1,
            "写入查缺依据失败"
        );
    }
    waive(&tx, root, member, t, ids)?;
    for &id in ids {
        ensure!(ledger::exists(&tx,"SELECT 1 FROM season_waiver_checks k JOIN season_waivers w USING(version,bvid,target)
            JOIN posts p USING(version,bvid) WHERE k.bvid=? AND k.target=? AND k.uid=? AND k.epoch=?
            AND k.checked<=w.decided AND k.missing=1 AND p.uid=k.uid AND p.member_id=? AND p.target IS NULL AND p.season_ok=1",
            params![id,t,owner,epoch,member])?,"查缺依据与放弃记录不一致");
    }
    Ok(tx.commit()?)
}

// Local ledger writer. The command owns the enclosing evidence transaction.
fn waive(db: &Connection, root: &Path, member: i64, t: &str, ids: &[&str]) -> Result<()> {
    target(t)?;
    ensure!(!ids.is_empty(), "需要逐条指定 BV 号");
    let standalone = db
        .is_autocommit()
        .then(|| db.unchecked_transaction())
        .transpose()?;
    let tx = db;
    let owner = account::binding(tx, member)?;
    for &id in ids {
        let p = post(tx, id)?;
        ensure!(
            p["member_id"] == member
                && p["uid"] == owner
                && p["target"] == t
                && p["aid"].is_string()
                && latest_edit(tx, root, &p, false)?.is_none(),
            "账号、成员、去向不符或存在换片记录"
        );
        let saved = tx.execute(
            "INSERT INTO season_waivers(version,bvid,target,prior_status,prior_reason,decided)
             SELECT p.version,p.bvid,p.target,t.status,t.reason,?1 FROM posts p
             JOIN season_tasks t ON t.bvid=p.bvid AND t.target=p.target
             JOIN review_seals s ON s.version=p.version AND s.uid=p.uid
             JOIN candidates c ON c.clip_id=p.clip_id AND c.member_id=p.member_id AND c.live_id=p.live_id
             WHERE p.bvid=?2 AND p.target=?3 AND t.status IN ('pending','uncertain')
             AND p.state='public' AND p.public_ok=1 AND p.zone_ok=1 AND p.statement_ok=1
             AND p.error IS NULL AND p.last_check IS NOT NULL AND p.season_ok=0 AND c.state='posted'
             AND json_extract(s.snapshot,'$.target')=p.target AND json_extract(s.snapshot,'$.title')=p.title
             AND json_extract(s.snapshot,'$.version')=p.version AND json_extract(s.snapshot,'$.clip_id')=p.clip_id
             AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE version=p.version)
             AND NOT EXISTS(SELECT 1 FROM rejection_decisions WHERE version=p.version)",
            params![now(), id, t],
        )?;
        ensure!(saved == 1, "仅支持已核验公开、仍有原合集待办的稿件 {id}");
        // Same representation as a standalone post in domain::sql::record.
        let changed = tx.execute(
            "UPDATE posts SET target=NULL,season_ok=1 WHERE bvid=? AND target=?",
            [id, t],
        )?;
        let deleted = tx.execute(
            "DELETE FROM season_tasks WHERE bvid=? AND target=?",
            [id, t],
        )?;
        let recorded = ledger::exists(
            tx,
            "SELECT 1 FROM season_waivers w JOIN posts p USING(version,bvid)
            WHERE p.bvid=? AND w.target=? AND p.target IS NULL AND p.season_ok=1
            AND NOT EXISTS(SELECT 1 FROM season_tasks WHERE bvid=p.bvid)",
            [id, t],
        )?;
        ensure!(
            domain::season::waived(saved, changed, deleted, recorded),
            "稿件去向或合集待办已变化"
        );
    }
    if let Some(tx) = standalone {
        tx.commit()?;
    }
    Ok(())
}

#[test]
fn waive_only_public_posts_and_roll_back_the_whole_selection() -> Result<()> {
    let root = tempfile::tempdir()?;
    let (db, _) = ledger::sample_post(root.path())?;
    db.execute_batch("INSERT INTO member_accounts VALUES(7,'7');
        UPDATE review_seals SET snapshot=json_object('target','3/4','title','原稿','version','v','clip_id','a');
        UPDATE posts SET target='3/4',season_ok=0,last_check=2,public_ok=0;
        INSERT INTO season_tasks SELECT bvid,target,'uncertain','unconfirmed' FROM posts;")?;
    let run = |ids: &[&str]| waive(&db, root.path(), 7, "3/4", ids);
    let sample: String =
        db.query_one("SELECT bvid FROM posts WHERE version='v'", [], |r| r.get(0))?;
    let id = sample.as_str();
    assert!(run(&[id]).is_err());
    db.execute("UPDATE posts SET public_ok=1", [])?;
    let absent: String = db.query_one("SELECT printf('BV%010d',1)", [], |r| r.get(0))?;
    assert!(run(&[id, &absent]).is_err());
    assert_eq!(post(&db, id)?["target"], "3/4");
    run(&[id])?;
    let p = post(&db, id)?;
    assert!(p["target"].is_null() && p["season_ok"] == 1);
    assert!(ledger::exists(
        &db,
        "SELECT 1 FROM season_waivers WHERE bvid=? AND prior_status='uncertain' AND target='3/4'",
        [id]
    )?);
    assert!(run(&[id]).is_err());
    Ok(())
}

pub fn add(db: &Connection, root: &Path, id: &str, t: &str) -> Result<()> {
    target(t)?;
    let mut p = post(db, id)?;
    ensure!(
        !ledger::exists(db, "SELECT 1 FROM season_waivers WHERE bvid=?", [id])?,
        "此稿已明确保留单投，禁止自动补入"
    );
    ensure!(
        p["target"].is_null() || p["target"] == t,
        "禁止自动移动合集"
    );
    p["target"] = json!(t);
    p["season_ok"] = json!(0);
    let owner = p["uid"].as_str().context("缺少 UID")?;
    let rejected = record_error(
        db,
        id,
        Session::open(owner).and_then(|s| check(db, root, &s, &p, None, true)),
    )?;
    ensure!(!rejected, "已退稿，不补入合集");
    Ok(())
}

pub fn recover(db: &Connection, root: &Path, id: &str, aid: &str) -> Result<()> {
    uid(aid)?;
    let mut p = post(db, id)?;
    ensure!(p["aid"].is_null(), "已有 AV 号，禁止改写");
    let owner = p["uid"].as_str().context("缺少原账号")?.to_owned();
    let s = Session::open(&owner)?;
    let a = creator(&s, aid)?;
    matches(&a, id, aid, &owner, &p["title"])?;
    let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少原锁定信息")?)?;
    ensure!(
        domain::recover_aid(
            p["version"] == saved["version"],
            !p["aid"].is_null(),
            a["bvid"] == id,
            saved["uid"] == owner,
            saved["title"] == a["title"],
            number(&a["aid"]) == aid
        ),
        "回执身份冲突"
    );
    p["aid"] = json!(aid);
    record_error(db, id, check(db, root, &s, &p, None, false))?;
    reply::put(json!({"bvid":id,"aid":aid,"next":"queue"}));
    Ok(())
}
fn check(
    db: &Connection,
    root: &Path,
    s: &Session,
    p: &Value,
    summary: Option<&Value>,
    add: bool,
) -> Result<bool> {
    let owner = p["uid"].as_str().context("缺少 UID")?;
    let id = p["bvid"].as_str().context("缺少 BV")?;
    bv(id)?;
    if let Some(r) = latest_edit(db, root, p, !add)? {
        let original = post(db, id)?;
        if add
            && original["target"].is_null()
            && let Some(t) = p["target"].as_str()
        {
            let (_, part) = target(t)?;
            let present = section(root, s, t, id, &number(&p["aid"]), None)?;
            if present {
                // A manual addition must already match the requested public episode.
                let mut requested = p.clone();
                requested["binding"] = json!({"target":t,"episode_id":null});
                ensure!(
                    check_edit(db, s, &requested, &r)?["verified"] == true,
                    "原单集身份不明"
                );
            } else {
                ensure!(
                    check_edit_for(db, s, &original, &r, true)?["verified"] == true,
                    "换片或合集归属未核实"
                );
            }
            record_binding(db, &original, &r, t)?;
            if !present {
                // On an ambiguous response the recorded intent allows only reconciliation.
                s.season(root, &["add", part, "--vid", id])?;
            }
        }
        let mut checked = check_edit(db, s, p, &r)?;
        if checked["verified"] != true {
            report_edit(checked);
            bail!("旧回执须按换片前的证据核对原单集编号");
        }
        commit_edit(db, p, &r, &mut checked)?;
        report_edit(checked);
        return Ok(false);
    }
    let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少复核记录")?)?;
    ensure!(
        saved["uid"] == owner && saved["title"] == p["title"] && saved["version"] == p["version"],
        "复核记录与稿件不符"
    );
    let mut aid = number(&p["aid"]);
    if let Some(a) = summary {
        if aid.is_empty() {
            aid = number(&a["aid"])
        }
        matches(a, id, &aid, owner, &p["title"])?;
        // Summaries identify an item. Only full current details can authorize actions.
    }
    let detail = creator_detail(s, &aid)?;
    let a = detail["archive"].clone();
    matches(&a, id, &aid, owner, &p["title"])?;
    let empty = Value::Null;
    let summary = summary.unwrap_or(&empty);
    let info = &a;
    let verdict = state(info);
    let public = if verdict == "public" {
        let v = view(id, owner)?;
        ensure!(number(&v["aid"]) == aid, "公开回执不符");
        if saved.get("title_format").is_some() {
            matches(&v, id, &aid, owner, &p["title"])?;
        }
        Some(v)
    } else {
        None
    };
    let (zone, statement) = inspect(&a, &saved["config"], public.as_ref());
    let (visible, rejected, pending) = domain::audit_result(
        saved["uid"] == owner && saved["title"] == a["title"],
        verdict == "pending",
        verdict == "public",
        verdict == "rejected",
        public.is_some(),
        zone,
        statement == Some(true),
    );
    let reason = a["reject_reason"]
        .as_str()
        .or(summary["reject_reason"].as_str())
        .or(p["reason"].as_str());
    let error = match verdict {
        "unknown" => Some("未能识别平台状态"),
        "rejected" => None,
        _ if !zone || statement != Some(true) => Some("分区或创作声明不一致或缺失"),
        _ => None,
    };
    let tx = db.unchecked_transaction()?;
    tx.execute("UPDATE posts SET aid=?,zone_ok=?,statement_ok=?,state=?,description=?,reason=?,last_check=?,public_ok=?,error=? WHERE bvid=?",params![aid,zone,statement,verdict,info["state_desc"].as_str(),reason,now(),visible,error,id])?;
    if rejected {
        rejection::defer(&tx, id)?;
        tx.commit()?;
        println!(
            "{id} 已退稿，{}。处理进度见 queue 和 posts",
            reason.unwrap_or("平台未提供原因")
        );
        return Ok(true);
    }
    let target = p["target"]
        .as_str()
        .filter(|_| p["season_ok"] != 1 || public.is_some());
    if let Some(t) = target {
        tx.execute(
            "UPDATE posts SET season_ok=0 WHERE bvid=? AND target=?",
            params![id, t],
        )?;
    }
    tx.commit()?;
    if let Some(error) = error {
        bail!(error)
    }
    if let Some(t) = target {
        ensure!(
            domain::collection_action(
                saved["uid"] == owner,
                pending,
                verdict == "public",
                visible,
                zone,
                statement == Some(true),
                saved["target"] == "standalone"
                    || saved["target"] == "awaiting-season"
                    || saved["target"] == t
            ),
            "禁止变更原合集"
        );
        let timed = saved.get("season_delay").is_some();
        let due = if timed {
            ensure!(
                domain::season::timed(&observe::fields(&saved), t.as_bytes()),
                "定时入集依据不符"
            );
            let wake: i64 = db.query_one(
                "SELECT next_at FROM season_wakes WHERE bvid=? AND version=?",
                params![id, p["version"].as_str()],
                |r| r.get(0),
            )?;
            if wake > now() || pending {
                reply::append(
                    "season_pending",
                    json!({"bvid":id,"target":t,"next_at":wake,
                    "next":if pending{"await_public"}else{"wait"}}),
                );
                return Ok(false);
            }
            if add {
                check_timer(db, root, p, &saved, wake)?;
            }
            true
        } else {
            false
        };
        let allowed = domain::season::permit(add, timed, due, visible, pending);
        let addition = allowed.then(|| public.as_ref().is_some_and(|v| unattached(&detail, v)));
        let joined = join(db, root, s, p, t, &a, addition);
        if !matches!(joined, Ok(true)) {
            if post(db, id)?["target"] != t {
                reply::put(json!({"error":"season_target_unconfirmed","next":"configure_season"}));
                return Err(SeasonPending.into());
            }
            // Keep the archive verdict. A collection failure cannot erase a
            // receipt, revoke public verification or make a clip uploadable.
            let tx = db.unchecked_transaction()?;
            tx.execute("UPDATE season_routes SET confirmed=0 WHERE member_id=? AND uid=? AND season_id=? AND section_id=?",
                params![p["member_id"].as_i64(),owner,self::target(t)?.0,self::target(t)?.1])?;
            let prior: Option<String> = tx
                .query_row("SELECT status FROM season_tasks WHERE bvid=?", [id], |r| {
                    r.get(0)
                })
                .optional()?;
            let status = domain::season::resolve(
                false,
                matches!(prior.as_deref(), Some("adding" | "uncertain")),
                prior.as_deref() == Some("verified") || p["season_ok"] == 1,
            );
            let reason = if joined.is_err() {
                "season_query_or_verification_failed"
            } else {
                "season_missing"
            };
            tx.execute("INSERT INTO season_tasks(bvid,target,status,reason) VALUES(?1,?2,?4,?3)
                ON CONFLICT(bvid) DO UPDATE SET status=excluded.status,
                reason=CASE WHEN status='uncertain' THEN coalesce(reason,?3) WHEN status='adding' THEN 'season_verify_failed' ELSE ?3 END WHERE target=?2",
                params![id,t,reason,status])?;
            let detail: String = tx.query_one(
                "SELECT reason FROM season_tasks WHERE bvid=? AND target=?",
                params![id, t],
                |r| r.get(0),
            )?;
            tx.commit()?;
            reply::append(
                "season_pending",
                json!({"bvid":id,"target":t,"status":status,"error":detail,"next":"check_season"}),
            );
            println!("{id} 已保留稿件回执，合集待核实 ({detail})，禁止重投");
            if joined.is_err() {
                return Err(SeasonPending.into());
            }
        }
    }
    if domain::remind(saved["target"]=="awaiting-season",!p["target"].is_null(),pending||visible,
        !ledger::exists(db,"SELECT 1 FROM season_reminders r JOIN candidates c USING(member_id,batch)
          WHERE c.clip_id=? AND r.uid=?",params![p["clip_id"].as_str(),owner])?)
       && db.execute("INSERT OR IGNORE INTO season_reminders SELECT p.uid,p.member_id,c.batch,p.bvid FROM posts p JOIN candidates c USING(clip_id) WHERE p.bvid=?",[id])?==1{
        reply::append("season_reminders",json!({"bvid":id,"uid":owner,"member_id":p["member_id"],"next":"create_season"}));
        println!("本批首条核验完成 {id}，请在创作中心建好合集后告知，可继续制作");
    }
    println!(
        "{id} {}，已核对稿件、分区和声明",
        info["state_desc"].as_str().unwrap_or_default()
    );
    Ok(false)
}
#[derive(Debug)]
struct SeasonPending;
impl std::fmt::Display for SeasonPending {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("稿件已核实，合集待处理。先查小节，不要重投")
    }
}
impl std::error::Error for SeasonPending {}
fn record_error(db: &Connection, id: &str, result: Result<bool>) -> Result<bool> {
    if result.as_ref().is_err_and(|e| e.is::<SeasonPending>()) {
        reply::put(json!({"delivery":"season_pending","next":"check_season"}));
    } else if result.is_err() {
        db.execute(
            "UPDATE posts SET public_ok=0,last_check=?,error=coalesce(error,'本次回查未确认') WHERE bvid=?",
            params![now(), id],
        )?;
    }
    result
}
// The child owns no session or workflow lock while sleeping. Only a committed,
// newly scheduled version can pass check_timer after the lock is reacquired.
pub fn arm(root: &Path, id: &str, wake: i64) {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let result = env::current_exe().and_then(|exe| {
        Command::new(exe)
            .args(["--season-due", id, &wake.to_string()])
            .current_dir(root)
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    let started = result.is_ok();
    if let Ok(mut child) = result {
        let _ = std::thread::Builder::new().spawn(move || child.wait());
    } else {
        println!("{id} 入集待办已保存，需恢复计时");
    }
    reply::append(
        "season_timers",
        json!({"bvid":id,"next_at":wake,"started":started,
        "next":if started{"wait"}else{"resume_season"}}),
    );
}
pub fn resume_timers(db: &Connection, root: &Path, member: i64) -> Result<()> {
    let mut count = 0usize;
    for row in rows(
        db,
        "SELECT p.bvid,w.next_at FROM posts p JOIN season_wakes w USING(version,bvid)
        JOIN season_tasks t ON t.bvid=p.bvid AND t.target=p.target
        WHERE p.member_id=? AND p.season_ok=0 AND p.state!='rejected' AND t.status='pending'
        AND NOT EXISTS(SELECT 1 FROM season_waivers x WHERE x.version=p.version)",
        [member],
    )? {
        let id = row["bvid"].as_str().context("缺少稿件")?;
        bv(id)?;
        arm(root, id, row["next_at"].as_i64().context("缺少到期时间")?);
        count += 1;
    }
    reply::put(json!({"timers":count}));
    Ok(())
}
fn check_timer(db: &Connection, root: &Path, p: &Value, saved: &Value, wake: i64) -> Result<()> {
    let member = p["member_id"].as_i64().context("缺少成员")?;
    let t = p["target"].as_str().context("缺少原合集")?;
    let id = p["bvid"].as_str().context("缺少稿件")?;
    let active = ledger::exists(
        db,
        "SELECT 1 FROM season_wakes w JOIN posts p USING(version,bvid)
        JOIN season_tasks t ON t.bvid=p.bvid AND t.target=p.target
        JOIN review_seals s ON s.version=p.version AND s.uid=p.uid
        WHERE w.bvid=? AND w.next_at=? AND w.version=? AND t.status='pending'
          AND p.season_ok=0 AND p.target=? AND p.state!='rejected'",
        params![id, wake, p["version"].as_str(), t],
    )?;
    let waived = ledger::exists(db, "SELECT 1 FROM season_waivers WHERE bvid=?", [id])?;
    let fields = observe::fields(saved);
    ensure!(
        domain::season::wake_allowed(
            domain::season::timed(&fields, t.as_bytes()),
            domain::season::current(
                &observe::fields(p),
                &fields,
                member,
                account::binding(db, member)?.as_bytes(),
                posting::epoch(db, member)?,
                wake,
                now()
            ),
            active,
            waived,
            latest_edit(db, root, p, false)?.is_some(),
            p["state"] == "rejected"
        ),
        "入集未到期、依据变化、已有操作或已取消"
    );
    Ok(())
}
fn postpone(
    db: &Connection,
    root: &Path,
    id: &str,
    old: i64,
    next: i64,
    reason: &str,
) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    ensure!(
        next > old
            && tx.execute(
                "UPDATE season_wakes SET next_at=? WHERE bvid=? AND next_at=?",
                params![next, id, old]
            )? == 1
            && tx.execute(
                "UPDATE season_tasks SET reason=? WHERE bvid=? AND status='pending'",
                [reason, id]
            )? == 1,
        "入集待办已变化"
    );
    tx.commit()?;
    arm(root, id, next);
    Ok(())
}
pub fn timer(root: &Path, id: &str, wake: i64, args: &[String]) -> Result<()> {
    bv(id)?;
    ensure!(wake > 0, "无效计时");
    while let Some(n) = wake.checked_sub(now()).filter(|v| *v > 0) {
        std::thread::sleep(std::time::Duration::from_secs(n.min(60) as u64));
    }
    control::lock(root, args)?;
    let db = Connection::open_with_flags(
        safe(root, "data/recordings.sqlite3")?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    let p = post(&db, id)?;
    let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少原复核")?)?;
    check_timer(&db, root, &p, &saved, wake)?;
    let owner = p["uid"].as_str().context("缺少原账号")?;
    let last: Option<i64> = db.query_one(
        "SELECT max(checked) FROM account_queries WHERE uid=?",
        [owner],
        |r| r.get(0),
    )?;
    let time = now();
    if let Some(t) = last
        && !domain::query_schedule(false, true, time, t).0
    {
        return postpone(
            &db,
            root,
            id,
            wake,
            t.checked_add(300).context("回查时间无效")?,
            "account_cooldown",
        );
    }
    db.execute(
        "INSERT OR REPLACE INTO account_queries VALUES(?,?)",
        params![owner, time],
    )?;
    let result = (|| -> Result<bool> {
        let s = Session::open(owner)?;
        let recent = if p["aid"].is_null() {
            recent(&s)?
        } else {
            BTreeMap::new()
        };
        check(&db, root, &s, &p, recent.get(id), true)
    })();
    if result.is_err() {
        db.execute(
            "UPDATE season_tasks SET reason='timer_check_failed' WHERE bvid=? AND status='pending'",
            [id],
        )?;
    }
    if record_error(&db, id, result)? {
        return Ok(());
    }
    let fresh = post(&db, id)?;
    if fresh["state"] == "pending" && fresh["season_ok"] == 0 {
        let next = domain::season::deadline(now()).context("等待公开时间无效")?;
        postpone(&db, root, id, wake, next, "await_public")?;
    }
    Ok(())
}

pub fn after_submit(db: &Connection, root: &Path, s: &Session, id: &str) -> Result<bool> {
    let p = post(db, id)?;
    record_error(
        db,
        id,
        (|| {
            let entries = if p["aid"].is_null() {
                recent(s)?
            } else {
                BTreeMap::new()
            };
            let saved: Value =
                serde_json::from_str(p["snapshot"].as_str().context("复核记录缺失")?)?;
            match check(
                db,
                root,
                s,
                &p,
                entries.get(id),
                saved.get("title_format").is_none(),
            ) {
                Err(e) if e.is::<SeasonPending>() => Ok(false),
                result => result,
            }
        })(),
    )
}
pub fn pending(
    db: &Connection,
    root: &Path,
    member: Option<i64>,
    batch: Option<&str>,
    id: Option<&str>,
) -> Result<()> {
    let manual = id.is_some();
    if !manual {
        for row in rows(db,
            "SELECT p.* FROM posts p JOIN candidates c USING(clip_id) WHERE p.public_ok=1 AND p.state='public'
             AND (?1 IS NULL OR p.member_id=?1) AND (?2 IS NULL OR c.batch=?2)", params![member,batch])? {
            if !edit_state(db,root,&row).1 {
                db.execute("UPDATE posts SET public_ok=0 WHERE bvid=?",[row["bvid"].as_str()])?;
            }
        }
    }
    let items = if let Some(id) = id {
        vec![post(db, id)?]
    } else {
        rows(
            db,
            &format!(
                "{SELECT} WHERE p.uid IN (SELECT q.uid FROM posts q JOIN candidates k ON k.clip_id=q.clip_id WHERE (?1 IS NULL OR q.member_id=?1) AND (?2 IS NULL OR k.batch=?2) AND (q.public_ok=0 OR q.error IS NOT NULL OR q.season_ok IS NOT 1) AND q.state!='rejected') AND (p.public_ok=0 OR p.error IS NOT NULL OR p.season_ok IS NOT 1) AND p.state!='rejected' ORDER BY p.uid,p.submitted DESC"
            ),
            params![member, batch],
        )?
    };
    let mut groups: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for p in &items {
        groups
            .entry(p["uid"].as_str().context("缺少 UID")?)
            .or_default()
            .push(p);
    }
    let mut failures = 0;
    for (owner, group) in groups {
        let last: Option<i64> = db.query_row(
            "SELECT max(checked) FROM account_queries WHERE uid=?",
            [owner],
            |r| r.get(0),
        )?;
        let time = now();
        let (query, record) =
            domain::query_schedule(manual, last.is_some(), time, last.unwrap_or_default());
        if !query {
            for p in group {
                let bv = p["bvid"].as_str().context("缺少稿号")?;
                let covered = ledger::exists(
                    db,
                    "SELECT 1 FROM query_coverage WHERE uid=? AND bvid=? AND checked=?",
                    params![owner, bv, last],
                )?;
                reply::append(
                    "results",
                    json!({"bvid":bv,"uid":owner,"outcome":if covered{"cached"}else{"not_covered"},"eligible_at":last.map(|t|t.saturating_add(300)),"next":"wait"}),
                );
                println!(
                    "{bv} {}",
                    if covered {
                        "复用自动回查"
                    } else {
                        "未覆盖，等待本账号下一次允许回查"
                    }
                );
            }
            continue;
        }
        if record {
            db.execute(
                "INSERT OR REPLACE INTO account_queries VALUES(?,?)",
                params![owner, time],
            )?;
        }
        let session = Session::open(owner).and_then(|s| {
            let summaries = if group.len() > 1 || group[0]["aid"].is_null() {
                recent(&s)?
            } else {
                BTreeMap::new()
            };
            Ok((s, summaries))
        });
        let (s, summaries) = match session {
            Ok(x) => x,
            Err(e) => {
                for p in group {
                    let bv = p["bvid"].as_str().context("缺少稿号")?;
                    db.execute(
                        "UPDATE posts SET public_ok=0,error='原账号查询失败' WHERE bvid=?",
                        [bv],
                    )?;
                    reply::append(
                        "results",
                        json!({"bvid":bv,"uid":owner,"outcome":"unknown","next":"check_original_account"}),
                    );
                    failures += 1;
                }
                if manual || e.to_string().contains("停止本轮") {
                    return Err(e);
                }
                continue;
            }
        };
        for p in group {
            let bv = p["bvid"].as_str().context("缺少稿号")?;
            let result = record_error(db, bv, check(db, root, &s, p, summaries.get(bv), false));
            let flags = rows(
                db,
                "SELECT state,zone_ok,statement_ok,season_ok,public_ok FROM posts WHERE bvid=?",
                [bv],
            )?
            .pop()
            .unwrap_or_default();
            let only_season = result.as_ref().is_err_and(|e| e.is::<SeasonPending>());
            let next = if only_season {
                "check_season"
            } else if result.is_err() {
                "reconcile"
            } else if flags["state"] == "rejected" {
                "rejection_decision"
            } else if flags["season_ok"] != 1 {
                "check_season"
            } else if flags["zone_ok"] != 1 || flags["statement_ok"] != 1 {
                "review_settings"
            } else {
                "queue"
            };
            reply::append(
                "results",
                json!({"bvid":bv,"uid":owner,"outcome":if only_season{"season_pending"}else if result.is_ok(){"checked"}else{"unknown"},"checks":flags,"next":next}),
            );
            if let Err(e) = result {
                if manual || e.to_string().contains("停止本轮") {
                    return Err(e);
                }
                failures += 1;
                println!("{bv} 未核验，保留进度");
            } else if record {
                db.execute(
                    "INSERT OR REPLACE INTO query_coverage VALUES(?,?,?)",
                    params![owner, bv, time],
                )?;
            }
        }
    }
    ensure!(failures == 0, "{failures} 条未核验，保留文件");
    Ok(())
}
pub fn fill(db: &Connection, root: &Path, member: i64, batch: &str, t: &str) -> Result<()> {
    target(t)?;
    let entries = rows(
        db,
        &format!(
            "{SELECT} WHERE p.member_id=? AND c.batch=? AND json_extract(s.snapshot,'$.target')='awaiting-season' AND (p.target IS NULL OR (p.target=? AND p.season_ok IS NOT 1)) AND p.state IN ('pending','public')"
        ),
        params![member, batch, t],
    )?;
    let owners: HashSet<_> = entries.iter().map(|v| v["uid"].as_str()).collect();
    ensure!(owners.len() <= 1, "涉及多个原账号，请分别核实原稿");
    for entry in &entries {
        let saved: Value =
            serde_json::from_str(entry["snapshot"].as_str().context("缺少锁定范围")?)?;
        ensure!(
            domain::fill_scope(
                entry["uid"] == saved["uid"],
                entry["member_id"] == member,
                ledger::exists(
                    db,
                    "SELECT 1 FROM candidates WHERE clip_id=? AND batch=? AND member_id=?",
                    params![entry["clip_id"].as_str(), batch, member]
                )?,
                saved["target"] == "awaiting-season",
                entry["target"].is_null() || entry["target"] == t,
                entry["target"] == t && entry["season_ok"] == 1
            ),
            "补入范围变化"
        );
        add(db, root, entry["bvid"].as_str().context("缺少稿号")?, t)?;
    }
    println!("已核实 {} 条待补入稿件", entries.len());
    Ok(())
}
pub fn zone(db: &Connection, root: &Path, id: &str, words: &[&str]) -> Result<()> {
    bv(id)?;
    let mut supplied = None;
    let mut owner = None;
    for chunk in words.chunks(2) {
        match chunk {
            ["--aid", a] => supplied = Some(uid(a)?),
            ["--uid", u] => owner = Some(uid(u)?),
            _ => bail!("仅支持 --uid 和 --aid"),
        }
    }
    let previous = rows(db, &format!("{SELECT} WHERE p.bvid=?"), [id])?.pop();
    let (cfg, aid) = if let Some(p) = &previous {
        let saved: Value = serde_json::from_str(p["snapshot"].as_str().context("缺少复核设置")?)?;
        ensure!(
            owner.is_none() || owner == p["uid"].as_str(),
            "不能用其他账号查询历史稿件"
        );
        owner = p["uid"].as_str();
        (saved["config"].clone(), p["aid"].as_str())
    } else {
        (
            serde_json::from_slice(&fs::read(safe(root, "biliup.json")?)?)?,
            None,
        )
    };
    let owner = owner.context("请明确指定 --uid")?;
    let s = Session::open(owner)?;
    if let Some(p) = &previous
        && let Some(r) = latest_edit(db, root, p, false)?
    {
        ensure!(supplied.is_none_or(|n| Some(n) == aid), "历史回执不一致");
        report_edit(check_edit(db, &s, p, &r)?);
        return Ok(());
    }
    let public = if supplied.is_some() {
        None
    } else {
        Some(view(id, owner)?)
    };
    let av = supplied
        .map(str::to_owned)
        .unwrap_or_else(|| number(&public.as_ref().unwrap()["aid"]));
    ensure!(aid.is_none_or(|a| a == av), "历史回执不一致");
    let a = creator(&s, &av)?;
    ensure!(
        a["bvid"] == id && number(&a["aid"]) == av,
        "创作中心稿件与回执不一致"
    );
    matches(
        &a,
        id,
        &av,
        owner,
        previous.as_ref().map_or(&a["title"], |p| &p["title"]),
    )?;
    let public = if state(&a) == "public" && public.is_none() {
        Some(view(id, owner)?)
    } else {
        public
    };
    ensure!(
        public.as_ref().is_none_or(|v| number(&v["aid"]) == av),
        "公开回执不符"
    );
    let (zone, statement) = inspect(&a, &cfg, public.as_ref());
    println!(
        "{id} {} {} {}",
        a["state_desc"],
        if zone { "分区一致" } else { "分区异常" },
        if statement == Some(true) {
            "声明一致"
        } else {
            "声明缺失或不一致"
        }
    );
    if statement.is_none() {
        std::process::exit(2)
    }
    ensure!(zone && statement == Some(true), "投稿设置不一致");
    Ok(())
}
