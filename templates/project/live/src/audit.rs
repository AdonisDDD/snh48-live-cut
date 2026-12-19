use super::*;
use account::{Session, number, uid};
use ledger::{now, rows, safe};
use rusqlite::{Connection, params};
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
    Ok(session.query(&format!("/x/vupre/web/archive/view?aid={}", uid(aid)?))?["archive"].take())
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
        title.is_string() && &a["title"] == title,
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
    let s = a["state_desc"].as_str().unwrap_or_default();
    if ["退回", "退稿", "未通过"].iter().any(|k| s.contains(k)) {
        "rejected"
    } else if matches!(s, "开放浏览" | "已公开" | "已发布" | "已通过") {
        "public"
    } else if [
        "审核中",
        "待审核",
        "转码中",
        "处理中",
        "发布中",
        "待发布",
        "定时发布",
    ]
    .iter()
    .any(|k| s.contains(k))
    {
        "pending"
    } else {
        "unknown"
    }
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
pub fn section(root: &Path, s: &Session, t: &str) -> Result<Vec<Value>> {
    let (sid, part) = target(t)?;
    let data = s.season(root, &["sections", sid])?;
    let mut parts = data["sections"]
        .as_array()
        .context("无小节信息")?
        .iter()
        .filter(|v| number(&v["section"]["id"]) == part);
    let items = parts
        .next()
        .and_then(|p| p["episodes"].as_array())
        .context("未核实目标小节")?;
    ensure!(
        number(&data["season"]["id"]) == sid && parts.next().is_none(),
        "无法唯一核实目标合集和小节"
    );
    Ok(items.clone())
}
fn contains(items: &[Value], id: &str, aid: &str) -> Result<bool> {
    let mut found = false;
    for ep in items {
        let mut matched = false;
        let a = ep
            .get("arc")
            .filter(|v| v.is_object())
            .or_else(|| ep.get("archive"))
            .unwrap_or(ep);
        let mut seen = false;
        for v in [a, ep] {
            let b = v["bvid"].as_str().unwrap_or_default();
            let av = number(&v["aid"]);
            seen |= !b.is_empty() || !av.is_empty();
            if b == id || av == aid {
                ensure!(
                    (b.is_empty() || b == id) && (av.is_empty() || av == aid),
                    "合集稿件的 BV 与 AV 不匹配"
                );
                matched = true;
            }
        }
        ensure!(seen, "合集稿件缺少身份");
        if matched {
            ensure!(!found, "合集重复稿件，需核实");
            found = true;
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
    allow_add: bool,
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
    if !contains(&section(root, s, t)?, id, &aid)? {
        if !allow_add {
            println!("目标小节尚无此稿，核实后用 season add 补入，禁止重投");
            return Ok(false);
        }
        ensure!(
            a["season_id"].is_null() || number(&a["season_id"]) == "0",
            "稿件已有合集，请人工核对"
        );
        // Persist intent before calling biliup. An ambiguous addition must be reconciled.
        db.execute(
            "UPDATE posts SET season_ok=0,target=? WHERE bvid=?",
            params![t, id],
        )?;
        s.season(root, &["add", part, "--vid", id])?;
        ensure!(
            contains(&section(root, s, t)?, id, &aid)?,
            "未核实目标合集，先保留文件"
        );
    }
    db.execute(
        "UPDATE posts SET season_ok=1,target=? WHERE bvid=?",
        params![t, id],
    )?;
    Ok(true)
}
const SELECT: &str = "SELECT p.*,s.snapshot FROM posts p JOIN review_seals s USING(version) JOIN candidates c ON c.clip_id=p.clip_id";
fn post(db: &Connection, id: &str) -> Result<Value> {
    bv(id)?;
    rows(db, &format!("{SELECT} WHERE p.bvid=?"), [id])?
        .pop()
        .context("未找到该稿件")
}
pub fn add(db: &Connection, root: &Path, id: &str, t: &str) -> Result<()> {
    target(t)?;
    let mut p = post(db, id)?;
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
    let a = creator(s, &aid)?;
    matches(&a, id, &aid, owner, &p["title"])?;
    let empty = Value::Null;
    let summary = summary.unwrap_or(&empty);
    let info = &a;
    let verdict = state(info);
    let public = if verdict == "public" {
        let v = view(id, owner)?;
        ensure!(number(&v["aid"]) == aid, "公开回执不符");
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
    if target.is_some() {
        tx.execute("UPDATE posts SET season_ok=0 WHERE bvid=?", [id])?;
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
        join(db, root, s, p, t, &a, add)?;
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
fn record_error(db: &Connection, id: &str, result: Result<bool>) -> Result<bool> {
    if result.is_err() {
        db.execute(
            "UPDATE posts SET public_ok=0,last_check=?,error=coalesce(error,'本次回查未确认') WHERE bvid=?",
            params![now(), id],
        )?;
    }
    result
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
            check(db, root, s, &p, entries.get(id), true)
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
            let next = if result.is_err() {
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
                json!({"bvid":bv,"uid":owner,"outcome":if result.is_ok(){"checked"}else{"unknown"},"checks":flags,"next":next}),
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
