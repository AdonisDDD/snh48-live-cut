//! User rules live only in the workspace ledger. Never send evidence to the uploader.
use super::*;
use domain::Keyword;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    term: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    person_id: Option<i64>,
    #[serde(default)]
    meaning: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    context: Vec<String>,
}

fn normalized(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace() && !"，。！？：；、,.!?;:…“”‘’「」".contains(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

fn key(s: &str) -> Result<String> {
    let k = normalized(s);
    ensure!(
        !k.is_empty() && !s.chars().any(char::is_control) && s.trim() == s,
        "关键词需为非空单行文字"
    );
    Ok(k)
}
impl Rule {
    fn validate(&self) -> Result<String> {
        ensure!(
            self.context.is_empty() || !self.aliases.is_empty(),
            "限定词需配合相关词使用"
        );
        for s in self.aliases.iter().chain(&self.context) {
            key(s)?;
        }
        let term = key(&self.term)?;
        if let Some(id) = self.person_id {
            ensure!(id > 0, "人员 ID 无效");
            return Ok(format!("person:{id}"));
        }
        Ok(term)
    }
}
type Rules = Vec<(i64, Rule)>;
fn rules(db: &Connection, member: i64) -> Result<Rules> {
    let mut stmt = db.prepare(
        "SELECT owner,term,rule FROM keyword_rules WHERE owner IN (0,?) ORDER BY owner,term",
    )?;
    let mut rows = stmt.query([member])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let owner: i64 = row.get(0)?;
        let rule: Rule = serde_json::from_str(&row.get::<_, String>(2)?)?;
        ensure!(
            domain::keyword_scope(owner, member) && rule.validate()? == row.get::<_, String>(1)?,
            "关键词范围或内容无效"
        );
        result.push((owner, rule));
    }
    Ok(result)
}
pub fn list(db: &Connection, member: i64) -> Result<Value> {
    let mut out = json!({"global":[],"member":[]});
    for (owner, rule) in rules(db, member)? {
        out[if owner == 0 { "global" } else { "member" }]
            .as_array_mut()
            .unwrap()
            .push(json!(rule));
    }
    Ok(out)
}
pub fn person(db: &Connection, owner: i64, id: i64, name: &str, aliases: &[&str]) -> Result<()> {
    let term = key(name)?;
    let mut rule = rules(db, owner)?
        .into_iter()
        .find(|(scope, r)| *scope == owner && r.person_id == Some(id))
        .map(|(_, r)| r)
        .unwrap_or_default();
    rule.term = name.into();
    rule.person_id = Some(id);
    for alias in aliases {
        let k = key(alias)?;
        if k != term && !rule.aliases.iter().any(|s| normalized(s) == k) {
            rule.aliases.push(alias.to_string());
        }
    }
    apply(db, owner, "update", vec![rule])
}
pub fn settings(db: &Connection, owner: i64, args: &[&str]) -> Result<()> {
    let changes: Vec<Rule> = match args {
        [] => vec![],
        ["update"] => serde_json::from_reader(std::io::stdin()).context("请提供关键词规则数组")?,
        ["add" | "remove", terms @ ..] if !terms.is_empty() => terms
            .iter()
            .map(|s| Rule {
                term: s.to_string(),
                ..Default::default()
            })
            .collect(),
        _ => bail!("用法为 settings global或成员 keywords [add 词…|remove 词…|update]"),
    };
    ensure!(args.is_empty() || !changes.is_empty(), "未提供关键词");
    apply(db, owner, args.first().copied().unwrap_or(""), changes)
}
fn apply(db: &Connection, owner: i64, action: &str, changes: Vec<Rule>) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    let mut seen = HashSet::new();
    for rule in changes {
        let mut term = rule.validate()?;
        if action == "remove" {
            let all = rules(&tx, owner)?;
            let matches = all
                .iter()
                .map(|(o, r)| {
                    *o == owner
                        && if rule.term.starts_with("person:") {
                            r.person_id
                                .is_some_and(|id| format!("person:{id}") == rule.term)
                        } else if let Some(text) = rule.term.strip_prefix("term:") {
                            r.person_id.is_none() && normalized(&r.term) == normalized(text)
                        } else {
                            normalized(&r.term) == term
                        }
                })
                .collect::<Vec<_>>();
            let i = domain::unique_match(&matches)
                .context("主题缺失或重名，请用 person:成员ID 或 term:主题 指定")?;
            term = all[i].1.validate()?;
        }
        ensure!(seen.insert(term.clone()), "同批关键词重复");
        match action {
            "remove" => ensure!(
                tx.execute(
                    "DELETE FROM keyword_rules WHERE owner=? AND term=?",
                    params![owner, term]
                )? == 1,
                "该范围没有此关键词"
            ),
            "add" => {
                tx.execute(
                    "INSERT INTO keyword_rules VALUES(?,?,?) ON CONFLICT(owner,term) DO NOTHING",
                    params![owner, term, serde_json::to_string(&rule)?],
                )?;
            }
            _ => {
                tx.execute("INSERT INTO keyword_rules VALUES(?,?,?) ON CONFLICT(owner,term) DO UPDATE SET rule=excluded.rule",params![owner,term,serde_json::to_string(&rule)?])?;
            }
        }
    }
    let data =
        json!({"member_id":(owner!=0).then(||owner.to_string()),"keywords":list(&tx,owner)?});
    tx.commit()?;
    println!("{}", serde_json::to_string_pretty(&data)?);
    reply::put(data);
    Ok(())
}

#[derive(Default)]
struct Text {
    body: String,
    // End byte (exclusive), source time in nanoseconds.
    spans: Vec<(usize, i64, i64)>,
}
impl Text {
    fn push(&mut self, text: &str, start: i64, end: i64) {
        let word = normalized(text);
        if !word.is_empty() {
            self.body.push_str(&word);
            self.spans.push((self.body.len(), start, end));
        }
    }
    fn hits(&self, rules: &Rules, source: &str, parts: &[(i64, i64)], out: &mut Vec<Value>) {
        for (owner, rule) in rules {
            for (i, word) in std::iter::once(&rule.term).chain(&rule.aliases).enumerate() {
                let needle = normalized(word);
                for (at, _) in self.body.match_indices(&needle) {
                    let end = at + needle.len();
                    // The canonical term stands on its own. Only aliases may need context.
                    if i > 0 && !rule.context.is_empty() {
                        let lo = self.body[..at]
                            .char_indices()
                            .rev()
                            .nth(23)
                            .map_or(0, |(p, _)| p);
                        let hi = self.body[end..]
                            .char_indices()
                            .nth(24)
                            .map_or(self.body.len(), |(p, _)| p + end);
                        if !domain::alias_allowed(
                            i == 0,
                            !rule.context.is_empty(),
                            rule.context
                                .iter()
                                .any(|s| self.body[lo..hi].contains(&normalized(s))),
                        ) {
                            continue;
                        }
                    }
                    let first = self.spans.partition_point(|s| s.0 <= at);
                    let last = self.spans.partition_point(|s| s.0 < end);
                    let a = self.spans[first].1;
                    let b = self.spans[last].2;
                    if b > 0
                        && !parts.is_empty()
                        && !parts
                            .iter()
                            .any(|&(start, end)| domain::keyword_overlap(a, b, start, end))
                    {
                        continue;
                    }
                    let mut hit = json!({"term":rule.term,"matched":word,"scope":if *owner==0 {"global"}else{"member"},"source":source});
                    hit["topic_id"] = json!(topic_id(*owner, rule));
                    if let Some(id) = rule.person_id {
                        hit["person_id"] = json!(id.to_string());
                    }
                    if b > 0 {
                        hit["start"] = json!(a as f64 / 1e9);
                        hit["end"] = json!(b as f64 / 1e9);
                    }
                    if out.last() != Some(&hit) {
                        out.push(hit);
                    }
                }
            }
        }
    }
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
    let words = row["tokens"].as_array()?;
    let times = row["times"].as_array()?;
    let starts = times
        .iter()
        .map(|v| plan::nanos(v).ok())
        .collect::<Option<Vec<_>>>()?;
    let mut t = Text::default();
    for (i, (word, &a)) in words.iter().zip(&starts).enumerate() {
        let next = starts.get(i + 1).copied().unwrap_or(end);
        t.push(word.as_str()?, a, next);
    }
    domain::aligned(
        words.len(),
        &starts,
        !t.spans.is_empty() && t.body == normalized(text),
        start,
        end,
    )
    .then_some(t.spans)
}

fn transcript(text: &str, count: usize) -> Result<Text> {
    let mut body = Text::default();
    let mut last = 0;
    let mut n = 0;
    for line in text.lines() {
        let row: Value = serde_json::from_str(line)?;
        let (a, b) = (plan::nanos(&row["start"])?, plan::nanos(&row["end"])?);
        ensure!(last <= a && a < b, "转录区间异常");
        let text = normalized(row["text"].as_str().context("缺少转录文字")?);
        let offset = body.body.len();
        body.body.push_str(&text);
        if let Some(tokens) = aligned_tokens(&row, &text, a, b) {
            body.spans.extend(
                tokens
                    .into_iter()
                    .map(|(p, start, end)| (p + offset, start, end)),
            );
        } else if !text.is_empty() {
            body.spans.push((body.body.len(), a, b));
        }
        last = b;
        n += 1;
    }
    ensure!(count == n, "转录条数变化");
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
fn topic_id(owner: i64, rule: &Rule) -> String {
    format!("{owner}/{}", rule.validate().expect("validated rule"))
}
impl Review {
    fn validate(&self, rules: &Rules) -> Result<()> {
        let mut seen = HashSet::new();
        let unique = self.topics.iter().all(|name| {
            let matches = rules
                .iter()
                .map(|(o, r)| r.term == *name || topic_id(*o, r) == *name)
                .collect::<Vec<_>>();
            domain::unique_match(&matches).is_some_and(|index| seen.insert(index))
        });
        ensure!(
            domain::review_decision(
                self.verdict == "unrelated",
                matches!(self.verdict.as_str(), "related" | "uncertain"),
                self.topics.len(),
                unique,
                !self.reason.trim().is_empty()
            ),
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
        scan.input = integrity::hash(&serde_json::to_vec(&(member, live, source, &scan.rules))?);
        let prior:Option<(String,String,usize)>=db.query_row(
            "SELECT t.path,t.digest,t.segments FROM keyword_sources k JOIN transcripts t USING(member_id,live_id,cache_key)
            JOIN source_revisions s USING(member_id,live_id) WHERE k.member_id=? AND k.live_id=? AND t.complete=1 AND s.digest=k.source_digest",
            params![member,live],|r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        if let Some((rel, digest, count)) = prior {
            let path = ledger::safe(root, rel)?;
            if path.try_exists()? {
                ledger::identity(&path)?;
                let text = fs::read_to_string(path)?;
                ensure!(
                    integrity::hash(text.as_bytes()) == digest,
                    "转录内容变化，停止投稿，请先核实"
                );
                scan.speech = Some(transcript(&text, count)?);
                scan.digest = Some(digest);
            }
        }
        Ok(scan)
    }
    pub fn enabled(&self) -> bool {
        !self.rules.is_empty()
    }
    fn evidence(&self, clip: &Value) -> Result<Vec<String>> {
        let host = profile::resolve(&self.root, &self.member.to_string())?;
        let mut issue = Value::Null;
        let cast =
            match guests::inspect(&self.root, &host, std::slice::from_ref(clip), 1, &mut issue) {
                Ok(c) => json!([c.host, c.speakers]),
                Err(_) if !issue.is_null() => issue,
                Err(err) => return Err(err),
            };
        Ok(vec![
            self.digest.clone().unwrap_or_default(),
            self.visual["digest"].as_str().unwrap_or_default().into(),
            self.input.clone(),
            plan::signature(clip)?,
            integrity::hash(&serde_json::to_vec(&self.visual)?),
            pipeline::title(&self.visual, clip)?,
            integrity::hash(&serde_json::to_vec(&cast)?),
        ])
    }
    fn basis(&self, clip: &Value) -> Result<String> {
        Ok(integrity::hash(&serde_json::to_vec(&self.evidence(clip)?)?))
    }
    fn review(&self, basis: &str, evidence: &[String]) -> Result<Option<Review>> {
        let row:Option<(String,String,String)>=self.db.query_row(
            "SELECT verdict,topics,reason FROM keyword_reviews WHERE member_id=? AND live_id=? AND basis=?",
            params![self.member,self.live,basis],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((verdict, topics, reason)) = row else {
            return Ok(None);
        };
        let raw: Option<String> = self
            .db
            .query_row(
                "SELECT evidence FROM topic_evidence WHERE member_id=? AND live_id=? AND basis=?",
                params![self.member, self.live, basis],
                |r| r.get(0),
            )
            .optional()?;
        let Some(raw) = raw else { return Ok(None) };
        let saved: Vec<String> = serde_json::from_str(&raw)?;
        if saved.len() != 7
            || !domain::review_current(
                saved[0] == evidence[0],
                saved[1] == evidence[1],
                saved[2] == evidence[2],
                saved[3] == evidence[3],
                saved[4] == evidence[4],
                saved[5] == evidence[5],
                saved[6] == evidence[6],
            )
        {
            return Ok(None);
        }
        let review = Review {
            basis: basis.into(),
            verdict,
            topics: serde_json::from_str(&topics)?,
            reason,
        };
        review.validate(&self.rules)?;
        Ok(Some(review))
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
            captions.hits(&self.rules, "subtitle", &parts, &mut hits);
            self.fields(
                "published_title",
                &json!(pipeline::title(&self.visual, clip)?),
                &mut hits,
            );
            self.fields("design", &self.visual["design"], &mut hits);
            self.fields("creative", &self.visual["creative"], &mut hits);
            for (source, value) in [
                ("title", &clip["title"]),
                ("art", &clip["art"]),
                ("observations", &clip["observations"]),
                ("cover", &clip["cover"]),
            ] {
                self.fields(source, value, &mut hits);
            }
        }
        if let Some(body) = &self.speech {
            body.hits(&self.rules, "transcript", &parts, &mut hits);
        }
        // A literal match only locates evidence. A contextual decision is required
        // even when none of the words appeared verbatim.
        let evidence = if self.enabled() {
            self.evidence(clip)?
        } else {
            vec![]
        };
        let basis = integrity::hash(&serde_json::to_vec(&evidence)?);
        let review = if self.enabled() {
            self.review(&basis, &evidence)?
        } else {
            None
        };
        let complete = self.speech.is_some();
        let clear = review.as_ref().is_some_and(|r| r.verdict == "unrelated");
        let action =
            domain::keyword_action(self.enabled(), direct, review.is_some(), clear, complete);
        let mut result = json!({
            "action":match action {Keyword::Clear=>"clear",Keyword::Warn=>"warn",Keyword::Skip=>"skip",Keyword::Collect if !complete=>"analyze_required",Keyword::Collect=>"review_required"},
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
    fn fields(&self, source: &str, value: &Value, hits: &mut Vec<Value>) {
        match value {
            Value::String(s) => {
                let mut field = Text::default();
                field.push(s, 0, 0);
                field.hits(&self.rules, source, &[], hits);
            }
            Value::Array(a) => {
                for v in a {
                    self.fields(source, v, hits);
                }
            }
            Value::Object(o) => {
                for v in o.values() {
                    self.fields(source, v, hits);
                }
            }
            _ => (),
        }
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
    let saved = input.parse::<i64>().is_ok();
    let path = if saved {
        let job = ledger::Job {
            root,
            db,
            member,
            live: input,
        };
        ledger::safe(root, job.batch()?.plan.context("尚无保存的方案")?)?
    } else {
        Path::new(input).to_owned()
    };
    let data: Value = serde_json::from_slice(&fs::read(path)?)?;
    let live = data["live_id"].as_str().context("缺少直播 ID")?;
    ensure!(
        data["member_id"] == member.to_string() && (!saved || live == input),
        "方案归属错误"
    );
    let clips = data["clips"]
        .as_array()
        .filter(|v| !v.is_empty())
        .context("缺少切片")?;
    plan::validate(clips)?;
    let reviews: Vec<Review> = if write {
        serde_json::from_reader(std::io::stdin()).context("需提供判断数组")?
    } else {
        vec![]
    };
    ensure!(!write || !reviews.is_empty(), "判断数组不能为空");
    let tx = db.unchecked_transaction()?;
    let scan = Scan::load(&tx, root, member, live)?;
    let direct = profile::mode(&tx, member)? == "direct";
    if write {
        ensure!(
            scan.enabled() && scan.speech.is_some(),
            "须先配置关键词并对当前原片执行 analyze"
        );
        let mut pending = clips
            .iter()
            .map(|c| Ok((scan.basis(c)?, c)))
            .collect::<Result<std::collections::HashMap<_, _>>>()?;
        for review in reviews {
            review.validate(&scan.rules)?;
            let clip = pending
                .remove(&review.basis)
                .context("判断重复或制作依据已变化")?;
            let evidence = scan.evidence(clip)?;
            ensure!(
                review.basis == integrity::hash(&serde_json::to_vec(&evidence)?),
                "制作依据已变化"
            );
            tx.execute(
                "INSERT OR REPLACE INTO topic_evidence VALUES(?,?,?,?)",
                params![
                    member,
                    live,
                    review.basis,
                    serde_json::to_string(&evidence)?
                ],
            )?;
            tx.execute("INSERT INTO keyword_reviews VALUES(?,?,?,?,?,?) ON CONFLICT(member_id,live_id,basis) DO UPDATE SET verdict=excluded.verdict,topics=excluded.topics,reason=excluded.reason",
                params![member,live,review.basis,review.verdict,serde_json::to_string(&review.topics)?,review.reason])?;
        }
    }
    let mut results = Vec::new();
    for (i, clip) in clips.iter().enumerate() {
        let mut result = scan.check(clip, direct)?.result;
        result["ordinal"] = json!(i + 1);
        result["title"] = clip["title"].clone();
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
    let ids=scan.rules.iter().map(|(owner,r)|json!({"term":r.term,"topic_id":topic_id(*owner,r),"person_id":r.person_id})).collect::<Vec<_>>();
    let out = json!({"keywords":list(&tx,member)?,"topic_ids":ids,"live_id":live,"clips":results,"next":next});
    tx.commit()?;
    reply::put(out.clone());
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

pub fn analyzed(
    db: &Connection,
    member: i64,
    id: i64,
    source: &Value,
    key: &str,
    text: &str,
    count: usize,
    data: &mut Value,
) -> Result<()> {
    let rules = rules(db, member)?;
    if !rules.is_empty() {
        let body = transcript(text, count)?;
        let mut hits = vec![];
        body.hits(&rules, "transcript", &[], &mut hits);
        data["keyword_signals"] = json!(hits);
        data["topic_review_required"] = json!(true);
        data["keywords"] = list(db, member)?;
        data["mode"] = json!(profile::mode(db, member)?);
        if !hits.is_empty() {
            data["notice"] =
                json!("关键词线索仅供定位，请按原片时间回听并检查画面，逐条核对语境。");
        }
    }
    db.execute("INSERT INTO keyword_sources VALUES(?,?,?,?) ON CONFLICT(member_id,live_id) DO UPDATE SET source_digest=excluded.source_digest,cache_key=excluded.cache_key",
        params![member,id.to_string(),source["digest"].as_str().context("缺少原片摘要")?,key])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homonyms_need_an_unambiguous_topic() -> Result<()> {
        let db = Connection::open_in_memory()?;
        cut::migrate(&db)?;
        person(&db, 7, 8, "同名", &["甲"])?;
        person(&db, 7, 9, "同名", &["乙"])?;
        settings(&db, 0, &["add", "同名"])?;
        settings(&db, 7, &["add", "同名"])?;
        let all = rules(&db, 7)?;
        assert_eq!(all.len(), 4);
        let mut review = Review {
            basis: String::new(),
            verdict: "related".into(),
            reason: "已核对".into(),
            topics: vec!["同名".into()],
        };
        assert!(review.validate(&all).is_err());
        for id in ["7/person:8", "7/person:9", "0/同名", "7/同名"] {
            review.topics = vec![id.into()];
            review.validate(&all)?;
        }
        assert!(settings(&db, 7, &["remove", "同名"]).is_err());
        settings(&db, 7, &["remove", "person:8"])?;
        let after = rules(&db, 7)?;
        assert_eq!(after.len(), 3);
        assert!(
            after
                .iter()
                .any(|(_, r)| r.person_id == Some(9) && r.aliases == ["乙"])
        );
        settings(&db, 7, &["remove", "term:同名"])?;
        assert_eq!(rules(&db, 7)?.len(), 2);
        Ok(())
    }
    #[test]
    fn scoped_rules_and_atomic_edits() -> Result<()> {
        let db = Connection::open_in_memory()?;
        cut::migrate(&db)?;
        settings(&db, 0, &["add", "活动"])?;
        settings(&db, 7, &["add", "演出"])?;
        assert!(settings(&db, 7, &["remove", "演出", "活动"]).is_err());
        assert!(settings(&db, 7, &["add", "A", "a"]).is_err());
        assert_eq!(list(&db, 7)?["member"].as_array().unwrap().len(), 1);
        assert_eq!(list(&db, 7)?["member"][0]["term"], "演出");
        assert_eq!(list(&db, 8)?["member"], json!([]));
        assert_eq!(list(&db, 8)?["global"], list(&db, 0)?["global"]);
        Ok(())
    }

    #[test]
    fn locate_alias_across_speech_boundaries() -> Result<()> {
        let rules = vec![(
            0,
            Rule {
                term: "活动延期".into(),
                aliases: vec!["推迟".into()],
                context: vec!["活动".into()],
                ..Default::default()
            },
        )];
        let body = transcript(
            concat!(
                r#"{"start":1,"end":2,"text":"活动推，"}"#,
                "\n",
                r#"{"start":2,"end":3,"text":" 迟"}"#
            ),
            2,
        )?;
        let mut out = vec![];
        body.hits(
            &rules,
            "transcript",
            &[(0, 1_000_000_000), (3_000_000_000, 4_000_000_000)],
            &mut out,
        );
        let mut other = Text::default();
        other.push("火车推迟", 0, 1);
        other.hits(&rules, "transcript", &[], &mut out);
        assert!(out.is_empty());
        body.hits(
            &rules,
            "transcript",
            &[(2_000_000_000, 2_500_000_000)],
            &mut out,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["matched"], "推迟");
        assert_eq!(out[0]["start"], 1.0);
        assert_eq!(out[0]["end"], 3.0);
        Ok(())
    }

    #[test]
    fn token_alignment_separates_senses_or_falls_back() -> Result<()> {
        let rules = vec![(
            0,
            Rule {
                term: "苹果".into(),
                ..Default::default()
            },
        )];
        let mut row = json!({"start":0,"end":4,"text":"苹果手机，苹果汁","tokens":["苹果","手机","苹果","汁"],"times":[0,1,2,3]});
        let hits = |row: &Value| -> Result<Vec<Value>> {
            let mut out = vec![];
            transcript(&row.to_string(), 1)?.hits(
                &rules,
                "transcript",
                &[(1_000_000_000, 3_000_000_000)],
                &mut out,
            );
            Ok(out)
        };
        let out = hits(&row)?;
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["start"], 2.0);
        assert_eq!(out[0]["end"], 3.0);
        row["times"][2] = json!(1);
        assert_eq!(hits(&row)?[0]["end"], 4.0);
        row["times"][2] = json!(2);
        row["tokens"][0] = json!("品牌");
        assert_eq!(hits(&row)?[0]["start"], 0.0);
        Ok(())
    }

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
                &db,
                7,
                8,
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
