//! User rules live only in the workspace ledger. Never send evidence to the uploader.
use super::*;
use domain::{Keyword, codec, fields, json, names, sql, topics, tree};
#[path = "../../../../scripts/domain/rulebook.rs"]
mod rulebook;
#[path = "../../../../scripts/domain/ruleflow.rs"]
mod ruleflow;
#[path = "../../../../scripts/domain/ruleoutput.rs"]
mod ruleoutput;
#[path = "../../../../scripts/domain/rulequery.rs"]
mod rulequery;
#[path = "../../../../scripts/domain/signals.rs"]
mod signals;
use rulebook::{Action, Row, Rule, Rules};
#[cfg(test)]
use rusqlite::params;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

fn lower(c: char) -> String {
    c.to_lowercase().collect()
}

fn normalized(raw: &str) -> String {
    rulebook::normalized(raw, &lower)
}

impl Rule {
    fn validate(&self) -> Result<String> {
        let (_, storage) = rulebook::inspect(self, &lower)
            .context("关键词需为非空单行文字，限定词须配合相关词，人员 ID 须为正数")?;
        Ok(storage)
    }
}
fn load(db: &Connection, member: i64) -> Result<Vec<Row>> {
    rulequery::select(db, member, |db, request, member| {
        let mut stmt = db.prepare(request.sql)?;
        let rows = stmt.query(ticket::params(request.args))?;
        rulequery::scan(rows, member, next_rule)
    })?
    .context("关键词范围无效")
}

fn next_rule(
    mut rows: rusqlite::Rows<'_>,
    member: i64,
) -> Result<Option<(rusqlite::Rows<'_>, Row)>> {
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let entry = rulebook::read(
        row,
        member,
        |row, key| Ok::<_, anyhow::Error>(row.get(key)?),
        |row, key| Ok(row.get(key)?),
        |body| Ok(serde_json::from_str(&body)?),
        &lower,
    )?
    .context("关键词范围或内容无效")?;
    Ok(Some((rows, entry)))
}
fn rules(db: &Connection, member: i64) -> Result<Rules> {
    Ok(rulebook::rules(load(db, member)?))
}
fn listed(rows: &[Row], member: i64) -> Result<Value> {
    ruleoutput::listing(rows, member, serde_json::to_value, serde_json::to_value)?
        .context("关键词范围无效")
}
pub fn list(db: &Connection, member: i64) -> Result<Value> {
    listed(&load(db, member)?, member)
}
pub fn person(db: &Connection, owner: i64, id: i64, name: &str, aliases: &[&str]) -> Result<()> {
    use ruleflow::PersonError;
    let edit = ruleflow::PersonEdit {
        owner,
        id,
        name,
        aliases,
    };
    match ruleflow::associate(
        db,
        edit,
        &lower,
        |db| Ok(db.unchecked_transaction()?),
        |tx, owner| load(tx, owner),
        apply,
    ) {
        Ok(()) => Ok(()),
        Err(PersonError::Id) => bail!("人员 ID 无效"),
        Err(PersonError::Name) => bail!("关键词需为非空单行文字"),
        Err(PersonError::Aliases) => bail!("同一范围人员规则重复或别名无效"),
        Err(PersonError::Driver(e)) => Err(e),
    }
}
pub fn settings(db: &Connection, owner: i64, args: &[&str]) -> Result<()> {
    use ruleflow::Command;
    let (action, changes): (Action, Vec<Rule>) = match ruleflow::command(args) {
        Some(Command::List) => (Action::Add, vec![]),
        Some(Command::Update) => (
            Action::Update,
            serde_json::from_reader(std::io::stdin()).context("请提供关键词规则数组")?,
        ),
        Some(Command::Terms(action, changes)) => (action, changes),
        None => bail!("用法为 settings global或成员 keywords [add 词…|remove 词…|update]"),
    };
    ensure!(args.is_empty() || !changes.is_empty(), "未提供关键词");
    let tx = db.unchecked_transaction()?;
    let read = |tx: &rusqlite::Transaction<'_>, scope| load(tx, scope);
    ruleflow::configure(tx, owner, action, changes, read, apply)
}

fn response(owner: i64, rows: &[Row]) -> Result<(Value, String)> {
    ruleoutput::prepare(
        rows,
        owner,
        serde_json::to_value,
        serde_json::to_value,
        serde_json::to_string_pretty,
        anyhow::Error::from,
        || anyhow::anyhow!("关键词范围无效"),
    )
}

fn apply(
    tx: rusqlite::Transaction<'_>,
    owner: i64,
    before: Vec<Row>,
    action: Action,
    changes: Vec<Rule>,
) -> Result<()> {
    use ruleflow::Fault;
    let io = ruleflow::Access {
        encode: |rule: &Rule| Ok::<_, anyhow::Error>(serde_json::to_string(rule)?),
        execute: |tx: &rusqlite::Transaction<'_>, plan: sql::Plan<'_>| {
            Ok(tx.execute(plan.sql, ticket::params(plan.args))?)
        },
        read: |tx: &rusqlite::Transaction<'_>, member| load(tx, member),
    };
    let edits = ruleflow::Edits {
        owner,
        action,
        changes: &changes,
    };
    let saved = ruleflow::save(tx, before, edits, &lower, io, response, |tx| {
        Ok(tx.commit()?)
    });
    match ruleoutput::deliver(
        saved,
        reply::enabled,
        |rendered| std::println!("{rendered}"),
        reply::put,
    ) {
        Ok(()) => Ok(()),
        Err(Fault::Target) => {
            bail!("规则无效、主题缺失或重名，请用 person:成员ID 或 term:主题 指定删除对象")
        }
        Err(Fault::Duplicate) => bail!("同批关键词重复"),
        Err(Fault::Mismatch) => bail!("关键词变更影响的记录数或回读内容不符"),
        Err(Fault::Driver(err)) => Err(err),
    }
}

fn seconds(nanos: i64) -> f64 {
    nanos as f64 / 1e9
}
fn serialize_time<S: serde::Serializer>(
    time: &Option<i64>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    time.map(seconds).serialize(s)
}

struct Text(signals::Track);
impl Default for Text {
    fn default() -> Self {
        Self(signals::empty())
    }
}
impl Text {
    fn push(&mut self, text: &str, start: i64, end: i64) {
        self.0.push(normalized(text).as_bytes(), start, end);
    }
    fn hits(
        &self,
        rules: &Rules,
        source: &str,
        parts: &[(i64, i64)],
        out: &mut Vec<Value>,
    ) -> Result<()> {
        for (owner, rule) in rules {
            let id = topics::scoped(*owner, &rule.validate()?);
            let person = rule.person_id.map(|x| x.to_string());
            let q = signals::Query {
                term: &rule.term,
                needle: normalized(&rule.term).into_bytes(),
                owner: *owner,
                source,
                topic_id: &id,
                person_id: person.as_deref(),
                aliases: rule
                    .aliases
                    .iter()
                    .map(|s| (s.as_str(), normalized(s).into_bytes()))
                    .collect(),
                context: rule
                    .context
                    .iter()
                    .map(|s| normalized(s).into_bytes())
                    .collect(),
            };
            signals::record(
                &self.0,
                &q,
                parts,
                out,
                |hit| serde_json::to_value(hit),
                Value::eq,
            )
            .context("匹配区间缺少原句")??;
        }
        Ok(())
    }
}

fn speech(row: &Value) -> signals::Doc<'_> {
    plan::project(row, |s| normalized(s).into_bytes())
}

// Prefer recognizer timecodes only when they reconstruct exactly the same
// normalized text. Missing, misaligned or non-monotone tokens lose precision,
// never the signal.
pub fn aligned_tokens(
    row: &Value,
    text: &str,
    start: i64,
    end: i64,
) -> Option<Vec<(usize, i64, i64)>> {
    signals::aligned(&speech(row), normalized(text).as_bytes(), start, end)
}

fn transcript(text: &str, count: usize) -> Result<Text> {
    let mut body = Text::default();
    for line in text.lines() {
        let row: Value = serde_json::from_str(line)?;
        body.0
            .accept(&speech(&row))
            .context("转录区间异常或缺少转录文字")?;
    }
    ensure!(body.0.complete(count), "转录条数变化");
    Ok(body)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    basis: String,
    verdict: String,
    topics: Vec<String>,
    reason: String,
}
impl Review {
    fn validate(&self, rules: &Rules) -> Result<()> {
        let valid = ruleflow::validate(rules, &self.topics, &self.verdict, &self.reason, &lower)
            .context("关键词规则无效")?;
        ensure!(
            valid,
            "判断须为 related、uncertain 或 unrelated，相关或存疑时列出对应的已配置主题"
        );
        Ok(())
    }
}

pub struct Scan<'a> {
    db: &'a Connection,
    member: i64,
    live: String,
    input: String,
    rules: Rules,
    speech: Option<Text>,
    digest: Option<String>,
    visual: Value,
    root: std::path::PathBuf,
}
impl<'a> Scan<'a> {
    pub fn load(db: &'a Connection, root: &Path, member: i64, live: &str) -> Result<Self> {
        let rules = rules(db, member)?;
        let mut scan = Self {
            db,
            member,
            live: live.to_owned(),
            input: String::new(),
            rules,
            speech: None,
            digest: None,
            visual: Value::Null,
            root: root.to_owned(),
        };
        if scan.rules.is_empty() {
            return Ok(scan);
        }
        let host = profile::resolve(root, &member.to_string())?;
        scan.visual = pipeline::visual(root, db, &host, live)?;
        let source = &scan.visual["digest"];
        let input = (member, live, source, &scan.rules);
        scan.input = ruleflow::scan_input(&input, serde_json::to_vec, integrity::hash)?;
        let query = domain::source::speech(member, live);
        let prior: Result<Option<(String, String, usize)>> = db
            .query_row(query.sql, ticket::params(query.args), |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .map_err(anyhow::Error::from);
        let selected = domain::source::load_selected(prior, |row| {
            domain::source::read_track(
                row,
                |rel| {
                    let path = ledger::safe(root, rel)?;
                    if !path.try_exists()? {
                        return Ok(None);
                    }
                    ledger::identity(&path)?;
                    Ok(Some(fs::read_to_string(path)?))
                },
                |text| integrity::hash(text.as_bytes()),
                transcript,
                || anyhow::anyhow!("转录内容变化，停止投稿，请先核实"),
            )
        })?;
        if let Some((body, digest)) = selected {
            scan.speech = Some(body);
            scan.digest = Some(digest);
        }
        Ok(scan)
    }
    pub fn enabled(&self) -> bool {
        !self.rules.is_empty()
    }
    pub(super) fn approved_visual(&mut self, visual: &Value) -> Result<()> {
        if self.enabled() {
            self.visual["renderer"] = visual["renderer"].clone();
            ensure!(self.visual == *visual, "画面依据在核对期间变化");
        }
        Ok(())
    }
    fn evidence(&self, clip: &Value) -> Result<[String; 7]> {
        let host = profile::resolve(&self.root, &self.member.to_string())?;
        let mut issue = Value::Null;
        let inspected =
            guests::inspect(&self.root, &host, std::slice::from_ref(clip), 1, &mut issue)
                .map(|c| json!([c.host, c.speakers]));
        let cast = domain::cast::evidence(inspected, (!issue.is_null()).then_some(issue))?;
        topics::collect(
            (
                self.digest.clone().unwrap_or_default(),
                self.visual["digest"].as_str().unwrap_or_default().into(),
                self.input.clone(),
            ),
            || plan::signature(clip),
            || Ok(integrity::hash(&serde_json::to_vec(&self.visual)?)),
            || pipeline::title(&self.visual, clip),
            || Ok(integrity::hash(&serde_json::to_vec(&cast)?)),
        )
    }
    fn bytes(evidence: &[String]) -> Vec<&[u8]> {
        evidence.iter().map(String::as_bytes).collect()
    }
    fn stamp(evidence: &[String]) -> String {
        domain::raw::stamp(&Self::bytes(evidence), integrity::hash)
    }
    fn basis(&self, clip: &Value) -> Result<String> {
        Ok(Self::stamp(&self.evidence(clip)?))
    }
    fn review(&self, basis: &str, evidence: &[String]) -> Result<Option<Review>> {
        topics::recover(
            self.db,
            topics::ReviewKey {
                member: self.member,
                live: &self.live,
                basis,
            },
            &Self::bytes(evidence),
            |db, p| {
                Ok(db
                    .query_row(p.sql, ticket::params(p.args), |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })
                    .optional()?)
            },
            |db, q| {
                Ok(db
                    .query_row(q.sql, ticket::params(q.args), |r| r.get::<_, String>(0))
                    .optional()?
                    .map(String::into_bytes))
            },
            || anyhow::anyhow!("关键词复核记录不是本项目写入的规范字符串数组"),
            |basis, (verdict, topics, reason)| {
                let review = Review {
                    basis: basis.into(),
                    verdict,
                    topics: serde_json::from_str(&topics)?,
                    reason,
                };
                review.validate(&self.rules)?;
                Ok(review)
            },
        )
    }

    pub fn check(&self, clip: &Value, direct: bool) -> Result<Check> {
        let mut hits = vec![];
        let mut parts = vec![];
        if self.enabled() {
            for pair in clip["parts"].as_array().context("缺少原片区间")? {
                parts.push(plan::range(pair, i64::MAX)?);
            }
            ensure!(!parts.is_empty(), "缺少原片区间");
            let mut captions = Text::default();
            for line in clip["lines"].as_array().into_iter().flatten() {
                captions.push(
                    line[2].as_str().context("缺少字幕")?,
                    plan::nanos(&line[0])?,
                    plan::nanos(&line[1])?,
                );
            }
            captions.hits(&self.rules, "subtitle", &parts, &mut hits)?;
            self.fields(
                "published_title",
                &json!(pipeline::title(&self.visual, clip)?),
                &mut hits,
            )?;
            self.fields("design", &self.visual["design"], &mut hits)?;
            self.fields("creative", &self.visual["creative"], &mut hits)?;
            for (source, value) in [
                ("title", &clip["title"]),
                ("art", &clip["art"]),
                ("observations", &clip["observations"]),
                ("cover", &clip["cover"]),
            ] {
                self.fields(source, value, &mut hits)?;
            }
        }
        if let Some(body) = &self.speech {
            body.hits(&self.rules, "transcript", &parts, &mut hits)?;
        }
        // A literal match only locates evidence. A contextual decision is required
        // even when none of the words appeared verbatim.
        let evidence = if self.enabled() {
            Vec::from(self.evidence(clip)?)
        } else {
            vec![]
        };
        let basis = Self::stamp(&evidence);
        let review = if self.enabled() {
            self.review(&basis, &evidence)?
        } else {
            None
        };
        let complete = self.speech.is_some();
        let (action, label) = domain::topics::action(
            self.enabled(),
            direct,
            review.as_ref().map(|r| r.verdict.as_str()),
            complete,
        );
        let mut result = json!({
            "action":label,
            "basis":basis,"transcript_checked":complete,"signals":hits,"verdict":"unreviewed",
            "topics":[],"reason":null
        });
        if let Some(review) = review {
            result["verdict"] = json!(review.verdict);
            result["reason"] = json!(review.reason);
            result["topics"] = json!(review.topics);
        }
        if action == Keyword::Warn {
            result["warning"] = json!(format!("【关键词提醒】{SERIAL_WARNING}"));
        }
        Ok(Check { action, result })
    }
    fn fields(&self, source: &str, value: &Value, hits: &mut Vec<Value>) -> Result<()> {
        match value {
            Value::String(s) => {
                let mut field = Text::default();
                field.push(s, 0, 0);
                field.hits(&self.rules, source, &[], hits)?;
            }
            Value::Array(a) => {
                for v in a {
                    self.fields(source, v, hits)?;
                }
            }
            Value::Object(o) => {
                for v in o.values() {
                    self.fields(source, v, hits)?;
                }
            }
            _ => (),
        }
        Ok(())
    }
    pub fn snapshot(&self, clip: &Value, direct: bool, notify: bool) -> Result<Option<String>> {
        if !self.enabled() {
            return Ok(None);
        }
        let check = self.check(clip, direct)?;
        if notify || matches!(check.action, Keyword::Skip | Keyword::Collect) {
            check.report();
        }
        check.allow_publish()?;
        Ok(Some(check.fingerprint()?))
    }
}

const SERIAL_WARNING: &str = "请先核对本条语境和依据，明确通过本版后才能投稿。";
pub struct Check {
    pub action: Keyword,
    pub result: Value,
}
impl Check {
    // The result includes the basis (rules, transcript, source, cast and visuals).
    pub fn fingerprint(&self) -> Result<String> {
        Ok(integrity::hash(&serde_json::to_vec(&self.result)?))
    }
    pub fn report(&self) {
        reply::put(json!({"keyword_check":self.result}));
        self.print();
    }
    pub fn print(&self) {
        if self.action != Keyword::Clear {
            println!(
                "【关键词提醒】{}",
                match self.action {
                    Keyword::Warn => SERIAL_WARNING,
                    Keyword::Skip => "该切片涉及关注主题或语境不明，禁止直发。",
                    _ if self.result["transcript_checked"] == true =>
                        "尚未完成语境判断，禁止直发。",
                    _ => "未核实完整转录，须先 analyze，禁止直发。",
                }
            );
            if self.result["transcript_checked"] != true {
                println!("原声转录未核实，请核对原片。");
            }
            if let Some(reason) = self.result["reason"].as_str() {
                println!("主题 {} · 判断依据 {reason}", self.result["topics"]);
            } else {
                println!("尚未判断语境，字面匹配只作线索。");
            }
            for h in self.result["signals"].as_array().into_iter().flatten() {
                println!(
                    "{} · {}（{}）· {} {}",
                    if h["scope"] == "global" {
                        "全局"
                    } else {
                        "成员"
                    },
                    h["term"],
                    h["matched"],
                    h["source"],
                    if h["start"].is_number() {
                        format!("{}–{} 秒", h["start"], h["end"])
                    } else {
                        String::new()
                    }
                );
            }
        }
    }
    pub fn allow_publish(&self) -> Result<()> {
        if matches!(self.action, Keyword::Skip | Keyword::Collect) {
            reply::put(
                json!({"error":"keyword_blocked","next":if self.action==Keyword::Skip {"skip_or_revise"}else if self.result["transcript_checked"]==true {"review_topics"}else{"analyze"}}),
            );
            bail!("涉及关注主题或尚未核实语境，禁止直发");
        }
        Ok(())
    }
}

// Codex reviews the original audio, visuals and surrounding dialogue. The CLI
// binds that decision to the exact candidate, transcript, source and rule set.
pub fn plan_review(
    root: &Path,
    db: &Connection,
    member: i64,
    input: &str,
    write: bool,
) -> Result<()> {
    let data = plan::input(root, db, member, input)?;
    let live = data["live_id"].as_str().context("缺少直播 ID")?;
    ensure!(
        live.parse::<i64>()
            .is_ok_and(|id| id > 0 && id.to_string() == live),
        "直播 ID 无效"
    );
    let clips = data["clips"]
        .as_array()
        .filter(|v| !v.is_empty())
        .context("缺少切片")?;
    plan::structure(clips)?;
    let ordinal = cut::get(db, member, live.parse()?)?.map_or(1, |p| p.ordinal);
    let (work, _) = plan::work_window(
        ledger::Job {
            root,
            db,
            member,
            live,
        },
        ordinal,
        clips,
    )?;
    watch::require(
        ledger::Job {
            root,
            db,
            member,
            live,
        },
        &clips[work.clone()],
    )?;
    let reviews: Vec<Review> = if write {
        serde_json::from_reader(std::io::stdin()).context("需提供判断数组")?
    } else {
        vec![]
    };
    ensure!(!write || !reviews.is_empty(), "判断数组不能为空");
    let tx = db.unchecked_transaction()?;
    let (scan, direct) = domain::source::start_review(
        &*tx,
        member,
        live,
        activate,
        |db, owner, id| Scan::load(db, root, owner, id),
        |db, owner| Ok(profile::mode(db, owner)? == "direct"),
    )?;
    if write {
        ensure!(
            scan.enabled() && scan.speech.is_some(),
            "须先配置关键词并对当前原片执行 analyze"
        );
        let mut pending = clips[work.clone()]
            .iter()
            .map(|c| Ok((scan.basis(c)?, c)))
            .collect::<Result<std::collections::HashMap<_, _>>>()?;
        for review in reviews {
            review.validate(&scan.rules)?;
            let clip = pending
                .remove(&review.basis)
                .context("判断重复或制作依据已变化")?;
            let evidence = scan.evidence(clip)?;
            let encoded = domain::raw::encode(&Scan::bytes(&evidence));
            ensure!(review.basis == integrity::hash(&encoded), "制作依据已变化");
            let text = String::from_utf8(encoded)?;
            topics::persist(
                &*tx,
                topics::Pending {
                    key: topics::ReviewKey {
                        member,
                        live,
                        basis: &review.basis,
                    },
                    raw: &text,
                    verdict: &review.verdict,
                    reason: &review.reason,
                },
                |db, p| Ok::<_, anyhow::Error>(db.execute(p.sql, ticket::params(p.args))?),
                || Ok(serde_json::to_string(&review.topics)?),
                |db, q| Ok(db.execute(q.sql, ticket::params(q.args))?),
            )?;
        }
    }
    let mut results = Vec::new();
    for i in work {
        let clip = &clips[i];
        let mut result = scan.check(clip, direct)?.result;
        result["ordinal"] = json!(i + 1);
        result["title"] = json!(pipeline::cover_title(
            &pipeline::recording_prefix(db, member, live)?,
            clip
        )?);
        results.push(result);
    }
    let next = if !scan.enabled() {
        "none"
    } else if scan.speech.is_none() {
        "analyze"
    } else if results.iter().any(|r| r["verdict"] == "unreviewed") {
        "review_topics"
    } else {
        "none"
    };
    let keys = rulebook::identifiers(&scan.rules, &lower).context("关键词规则无效")?;
    let ids = scan
        .rules
        .iter()
        .zip(keys)
        .map(|((_, r), id)| json!({"term":r.term,"topic_id":id,"person_id":r.person_id}))
        .collect::<Vec<_>>();
    let out = json!({"keywords":list(&tx,member)?,"topic_ids":ids,"live_id":live,"clips":results,"next":next});
    tx.commit()?;
    reply::put(out.clone());
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

// Selecting a transcript for production changes timing and keyword evidence.
// Watching never touches that pointer. Preserve the one used by an open review.
pub fn activate(db: &Connection, member: i64, live: &str) -> Result<()> {
    let plan = domain::source::activation(member, live);
    db.execute(plan.sql, ticket::params(plan.args))?;
    Ok(())
}
pub fn analyzed(
    job: ledger::Job<'_>,
    source: &Value,
    key: &str,
    text: &str,
    count: usize,
    data: &mut Value,
) -> Result<()> {
    let ledger::Job {
        db, member, live, ..
    } = job;
    let rules = rules(db, member)?;
    let display = domain::source::report(
        db,
        domain::source::Analysis {
            member,
            text,
            count,
        },
        rules,
        |rules, text, count, tag| {
            let body = transcript(text, count)?;
            let mut hits = vec![];
            body.hits(&rules, tag, &[], &mut hits)?;
            Ok(hits)
        },
        |signals, hits, flag, required| {
            data[signals] = Value::Array(hits);
            data[flag] = Value::Bool(required);
        },
        list,
    )?;
    if let Some((keywords, notify)) = display {
        data["keywords"] = keywords;
        if notify {
            data["notice"] = json!(
                "关键词线索仅供定位。视频核对原声和可见内容，电台只凭原声与上下文。另查标题、字幕、封面及后期图文的剪后含义。"
            );
        }
    }
    data["scope"] = json!("transcript_only");
    data["next"] = json!("watch");
    let digest = source["digest"].as_str().context("缺少原片摘要")?;
    let write = domain::source::watch(member, live, digest, key);
    db.execute(write.sql, ticket::params(write.args))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_and_review_belong_to_exact_source_and_clip() -> Result<()> {
        let tmp = tempfile::tempdir_in(Path::new(ROOT).join(".tmp"))?;
        let root = tmp.path();
        let db = recordings::open(root)?;
        settings(&db, 7, &["add", "苹果"])?;
        let text = r#"{"start":0,"end":1,"text":"苹果手机"}"#;
        fs::write(root.join("speech"), text)?;
        db.execute(
            "INSERT INTO source_revisions VALUES(7,'8','source','stamp','manual',1)",
            [],
        )?;
        db.execute(
            "INSERT INTO transcripts VALUES(7,'8','key','speech',?,1,1)",
            [integrity::hash(text.as_bytes())],
        )?;
        for _ in 0..2 {
            let mut out = json!({});
            analyzed(
                ledger::Job {
                    db: &db,
                    root,
                    member: 7,
                    live: "8",
                },
                &json!({"digest":"source"}),
                "key",
                text,
                1,
                &mut out,
            )?;
            assert_eq!(out["keyword_signals"][0]["scope"], "member");
            assert_eq!(out["topic_review_required"], true);
        }
        let roster = Connection::open(root.join("data/members.sqlite3"))?;
        roster.execute_batch(include_str!("../../../roster/src/members.sql"))?;
        roster.execute(
            "INSERT INTO members VALUES(1,?)",
            [json!({"id":7,"ownerName":"测试","groupName":"团","isInGroup":true}).to_string()],
        )?;
        db.execute("INSERT INTO recordings(member_id,live_id,member,started_at,kind,title,filename) VALUES(7,'8','测试','2026-01-01','视频','标题','v.mp4')",[])?;
        let mut clip = json!({"title":"新设备","guests":[],"parts":[[0,1]]});
        let scan = Scan::load(&db, root, 7, "8")?;
        let basis = scan.basis(&clip)?;
        db.execute(
            "INSERT INTO topic_evidence VALUES(7,'8',?,?)",
            params![basis, serde_json::to_string(&scan.evidence(&clip)?)?],
        )?;
        assert_eq!(scan.check(&clip, true)?.result["action"], "review_required");
        db.execute(
            "INSERT INTO keyword_reviews VALUES(7,'8',?,'unrelated','[]','谈论手机品牌')",
            [basis],
        )?;
        clip["clip_id"] = json!("created");
        assert_eq!(scan.check(&clip, true)?.result["action"], "clear");
        clip["title"] = json!("另一条");
        assert_eq!(scan.check(&clip, true)?.result["action"], "review_required");
        db.execute(
            "INSERT INTO member_settings(member_id,preferences) VALUES(7,?)",
            [json!({"live":{"cover_asset":"sample.png"}}).to_string()],
        )?;
        fs::write(root.join("sample.png"), b"one")?;
        let asset_basis = Scan::load(&db, root, 7, "8")?.basis(&clip)?;
        fs::write(root.join("sample.png"), b"two")?;
        assert_ne!(asset_basis, Scan::load(&db, root, 7, "8")?.basis(&clip)?);
        fs::write(root.join("speech"), "changed")?;
        assert!(Scan::load(&db, root, 7, "8").is_err());
        db.execute("UPDATE source_revisions SET digest='changed'", [])?;
        let changed = Scan::load(&db, root, 7, "8")?;
        assert_eq!(
            changed.check(&clip, true)?.result["action"],
            "analyze_required"
        );
        assert_eq!(changed.check(&clip, false)?.result["action"], "warn");
        Ok(())
    }
}
