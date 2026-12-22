//! Observation ledger. Neither a title nor a publication decision is an input.
use super::*;
use domain::viewing::{self as v, Span};
use ledger::Job;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::Write;
use watch_media::{Limits, Media, Piece};

fn hash(x: &impl Serialize) -> Result<String> {
    Ok(integrity::hash(&serde_json::to_vec(x)?))
}
fn detail(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 8192
}
#[derive(Debug)]
struct RulesChanged(i64);
impl std::fmt::Display for RulesChanged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "候选库第 {} 版的规则已变化，请按原观察重新判断", self.0)
    }
}
impl std::error::Error for RulesChanged {}
fn explain(error: &anyhow::Error) {
    if let Some(RulesChanged(version)) = error.downcast_ref::<RulesChanged>() {
        reply::put(json!({"error":"rules_changed","version":version,"next":"refresh_judgment"}));
    } else {
        reply::put(json!({"error":"watch_required","next":"inspect_watch"}));
    }
}
pub fn open(root: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        ledger::safe(root, "data/recordings.sqlite3")?,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )?;
    let schema = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(domain::readable_schema(schema), "登记库版本不支持");
    db.execute_batch(include_str!("watch.sql"))?;
    Ok(db)
}
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Original {
    member: i64,
    live: i64,
    revision: i64,
    pub kind: String,
    pub date: String,
    pub media: Media,
}
impl Original {
    fn source(&self) -> v::Source<'_> {
        v::Source {
            member: self.member,
            live: self.live,
            revision: self.revision,
            digest: &self.media.digest,
        }
    }
}
pub fn original(job: Job) -> Result<Original> {
    let live = domain::codec::positive(job.live.as_bytes()).context("场次编号无效")?;
    let query = v::original(job.member, job.live);
    let (path, kind, date, digest, revision): (
        String,
        String,
        String,
        Option<String>,
        Option<i64>,
    ) = job
        .db
        .query_one(query.sql, ticket::params(query.args), |r| {
            Ok((
                r.get("source_path")?,
                r.get("kind")?,
                r.get("started_at")?,
                r.get("digest")?,
                r.get("revision")?,
            ))
        })
        .context("未找到当前成员已登记的可用原片")?;
    ensure!(digest.is_some() == revision.is_some(), "原片版本记录不完整");
    let radio = v::radio(&kind).context("原片类型不明，先核实场次记录")?;
    // Legacy downloaded rows can be watched before their first production registration.
    let revision = revision.unwrap_or(1);
    ensure!(
        job.member > 0 && revision > 0 && Path::new(&path).parent() == Some(Path::new("Source")),
        "原片身份异常"
    );
    let file = ledger::safe(job.root, &path)?;
    let before = ledger::identity(&file)?;
    let (manual, tagged) = if digest.is_none() {
        let (seconds, user_file): (Option<i64>, bool) = job.db.query_one(
            "SELECT duration_sec,EXISTS(SELECT 1 FROM manual_sources WHERE live_id=r.live_id)
             FROM recordings r WHERE member_id=? AND live_id=? AND source_path=?",
            params![job.member, job.live, path],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(!user_file, "手动原片缺少摘要，请重新登记后观看");
        let tagged = media::inspect(&file, live, seconds, false, radio)? > 0;
        (user_file, tagged)
    } else {
        (false, false)
    };
    let media = watch_media::probe(job.root, &path, radio)?;
    ensure!(
        v::source_ready(
            digest.as_deref().map(str::as_bytes),
            media.digest.as_bytes(),
            before.as_bytes(),
            ledger::identity(&file)?.as_bytes(),
            manual,
            tagged
        ),
        "原片已变更，先核实新来源，旧证据不可用"
    );
    Ok(Original {
        member: job.member,
        live,
        revision,
        kind,
        date,
        media,
    })
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Metadata {
    source_ref: String,
    duration_seconds: Value,
    has_audio: bool,
    width: u64,
    height: u64,
    source_fps: Option<f64>,
}
impl Metadata {
    fn check(&self, m: &Media) -> Result<()> {
        let d = plan::nanos(&self.duration_seconds)?;
        let dims = Some((self.width, self.height));
        ensure!(
            v::metadata(
                m.duration,
                d,
                self.has_audio,
                dims == m.size || Some((self.height, self.width)) == m.size,
                detail(&self.source_ref)
                    && !self.source_ref.contains("http://")
                    && !self.source_ref.contains("https://")
            ) && m.video()
                && self.source_fps.is_none_or(|n| n.is_finite() && n > 0.0),
            "工具引用、音轨、尺寸或时长不符"
        );
        Ok(())
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Request {
    source_ref: String,
    cursor: String,
    range: Span,
    fps: u32,
    resolution: u32,
    video: bool,
}
impl Request {
    fn view(&self) -> v::Request<'_> {
        v::Request {
            source: &self.source_ref,
            cursor: &self.cursor,
            range: self.range,
            resolution: self.resolution,
            fps: self.fps,
            video: self.video,
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Page {
    request: Request,
    // Required. Empty string represents a successful response with no continuation.
    next_cursor: String,
    frames_ns: Vec<i64>,
    audio_ns: Vec<Span>,
    reviewed_ns: Vec<Span>,
    sound: String,
    picture: String,
    context: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Window {
    piece: Piece,
    metadata: Option<Metadata>,
    ask: Span,
    pages: Vec<Page>,
    fingerprint: Option<String>,
    from: Option<String>,
}
impl Window {
    fn request(&self, cursor: &str) -> Result<Request> {
        let m = &self.piece.media;
        let source_ref = if m.video() {
            let meta = self
                .metadata
                .as_ref()
                .context("缺少 get_metadata 返回引用")?;
            meta.check(m)?;
            meta.source_ref.clone()
        } else {
            ensure!(self.metadata.is_none(), "纯音频只允许原生听取");
            m.digest.clone()
        };
        Ok(Request {
            source_ref,
            cursor: cursor.into(),
            range: self.ask,
            fps: if m.video() { 1 } else { 0 },
            resolution: if m.video() { 480 } else { 0 },
            video: m.video(),
        })
    }
    fn projected(&self, source: &Media) -> Result<Span> {
        let m = &self.piece.media;
        let span = self.piece.span;
        let carried = self.from.is_some() && self.fingerprint.is_some();
        let limit = if carried {
            span.1.min(source.duration)
        } else {
            span.1
        };
        let result =
            v::project((span.0, limit), self.ask, source.duration).context("窗口不在原片内")?;
        ensure!(
            m.video() == source.video()
                && span.1 - span.0 <= m.duration
                && m.bytes > 0
                && (if m.path.starts_with("Source/") {
                    (m == source || carried) && span == (0, m.duration)
                } else {
                    m.path.starts_with(".tmp/watch-")
                }),
            "观看片与原片不匹配"
        );
        Ok(result)
    }
    fn replay(&self, source: &Media) -> Result<Option<Span>> {
        self.projected(source)?;
        let mut seen = Vec::new();
        let mut cursor = "";
        let mut audio = vec![];
        let mut reviewed = vec![];
        let mut frames = vec![];
        let (lo, hi) = self.ask;
        for p in &self.pages {
            ensure!(seen.is_empty() || !cursor.is_empty(), "末页之后禁止追加");
            let expected = self.request(cursor)?;
            ensure!(
                v::page(
                    expected.view(),
                    p.request.view(),
                    self.piece.media.duration,
                    &seen,
                    p.next_cursor.as_bytes(),
                    p.audio_ns.len(),
                    p.frames_ns.len()
                ) && (p.next_cursor.is_empty() || detail(&p.next_cursor))
                    && detail(&p.context)
                    && (p.audio_ns.is_empty() || detail(&p.sound))
                    && (p.frames_ns.is_empty() || detail(&p.picture)),
                "页缺失、重复、引用变化或音画依据不足"
            );
            for (items, out) in [(&p.audio_ns, &mut audio), (&p.reviewed_ns, &mut reviewed)] {
                for &(a, b) in items {
                    ensure!(lo <= a && a < b && b <= hi, "返回或审阅区间越界");
                    out.push((a - lo, b - lo));
                }
            }
            for &f in &p.frames_ns {
                ensure!((lo..hi).contains(&f), "采样帧越界");
                frames.push(f - lo);
            }
            cursor = &p.next_cursor;
            seen.push(cursor.as_bytes().to_vec());
        }
        if self.pages.is_empty() || !cursor.is_empty() {
            return Ok(None);
        }
        frames.sort_unstable();
        audio.sort_unstable();
        reviewed.sort_unstable();
        ensure!(
            !source.video() || v::sampled(&frames, hi - lo),
            "画面采样缺口过大，缩窗补看"
        );
        let (a, b) = self.piece.span;
        let actual = v::close(
            (a, b.min(source.duration)),
            self.ask,
            source.duration,
            cursor.is_empty(),
            source.video(),
            frames.len(),
            (&audio, &reviewed),
        )
        .context("末页音画或审阅范围不完整")?;
        Ok(Some(actual))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    source: Original,
    limits: Limits,
    active: Option<Window>,
    done: Vec<Window>,
    retired: Vec<Window>,
    issues: Vec<String>,
    blocked: Option<String>,
    version: i64,
}
impl Task {
    fn new(source: Original) -> Self {
        Self {
            source,
            limits: Limits::default(),
            active: None,
            done: vec![],
            retired: vec![],
            issues: vec![],
            blocked: None,
            version: 0,
        }
    }
    fn reviewed(&self) -> Result<Vec<Span>> {
        let m = &self.source.media;
        let mut actual = self
            .done
            .iter()
            .map(|w| w.replay(m)?.context("历史窗口有缺页"))
            .collect::<Result<Vec<_>>>()?;
        actual.sort_unstable();
        Ok(actual)
    }
    fn gaps(&self) -> Result<Vec<Span>> {
        v::gaps(&self.reviewed()?, self.source.media.duration).context("原片覆盖记录损坏")
    }
    fn evidence(&self) -> Result<String> {
        ensure!(
            v::covered(
                &self.reviewed()?,
                self.source.media.duration,
                self.active.is_some(),
                self.blocked.is_some()
            ),
            "观看未完成，不允许生成或使用候选库"
        );
        hash(&(&self.source, &self.done))
    }
    fn discard(&mut self) {
        if let Some(w) = self.active.take() {
            self.retired.push(w)
        }
    }
    fn prepare(&mut self, root: &Path) -> Result<Option<tempfile::TempDir>> {
        if let Some(w) = &self.active {
            w.piece.media.verify(root)?;
            return Ok(None);
        }
        let Some(&(edge, end)) = self.gaps()?.first() else {
            return Ok(None);
        };
        let m = &self.source.media;
        let prior = self.done.last().filter(|w| {
            w.from.is_none()
                && w.piece.span.0 <= edge
                && w.piece.span.1 > edge
                && w.piece.media.bytes <= self.limits.bytes
                && w.piece.media.duration <= self.limits.piece_ns
                && w.piece.media.video()
                && w.piece.media.verify(root).is_ok()
        });
        let (piece, metadata, guard) = if let Some(w) = prior {
            (w.piece.clone(), w.metadata.clone(), None)
        } else {
            let (piece, guard) = watch_media::prepare(root, m, edge, end, &self.limits)?;
            (piece, None, guard)
        };
        let offset = piece.span.0;
        let ask = v::window(
            edge - offset,
            end.min(piece.span.1) - offset,
            self.limits.window_ns,
        )
        .context("无可递进窗口")?;
        let w = Window {
            piece,
            metadata,
            ask,
            pages: vec![],
            fingerprint: None,
            from: None,
        };
        w.projected(m)?;
        self.active = Some(w);
        self.blocked = None;
        Ok(guard)
    }
    fn apply(&mut self, root: &Path, change: Change) -> Result<()> {
        let m = &self.source.media;
        match change {
            Change::Limits(l) => {
                ensure!(
                    l.bytes > 0
                        && l.piece_ns > 0
                        && (1..=10_800_000_000_000).contains(&l.window_ns),
                    "有效限制无效"
                );
                self.discard();
                self.limits = l;
            }
            Change::Metadata(meta) => {
                let w = self.active.as_mut().context("缺少观看请求")?;
                ensure!(
                    w.pages.is_empty() && w.metadata.is_none(),
                    "禁止覆盖活动引用"
                );
                w.piece.media.verify(root)?;
                meta.check(&w.piece.media)?;
                w.metadata = Some(meta);
            }
            Change::Page(p) => {
                let w = self.active.as_mut().context("缺少待审窗口")?;
                w.piece.media.verify(root)?;
                w.pages.push(p);
                if let Some(span) = w.replay(m)? {
                    let (edge, end) = *self.gaps()?.first().context("无缺口")?;
                    ensure!(v::advances(span, edge, end), "本窗口未推进原片覆盖");
                    let key = watch_media::fingerprint(root, m, span).ok();
                    m.verify(root)?;
                    let mut finished = self.active.take().context("缺少窗口")?;
                    finished.fingerprint = key;
                    self.done.push(finished);
                }
            }
            Change::Gap { range, reason } => {
                v::project((0, m.duration), range, m.duration).context("缺口范围无效")?;
                ensure!(detail(&reason), "缺少补看原因");
                let mut keep = vec![];
                for w in self.done.drain(..) {
                    let span = w.projected(m)?;
                    if v::intersects(span, range, m.duration) {
                        self.retired.push(w)
                    } else {
                        keep.push(w)
                    }
                }
                self.done = keep;
                self.discard();
                self.issues.push(reason);
            }
            Change::Failure { kind, reason } => {
                ensure!(detail(&reason), "缺少阻塞说明");
                self.issues.push(format!("{kind}: {reason}"));
                self.blocked = Some(reason);
                match kind.as_str() {
                    "file_limit" | "window_limit" | "expired" | "missing_page" => {
                        let w = self.active.as_ref().context("缺少观看请求")?;
                        let len = w.piece.span.1 - w.piece.span.0;
                        if kind == "file_limit" {
                            let Some(cap) = v::smaller(len) else {
                                return Ok(());
                            };
                            self.limits.piece_ns = self.limits.piece_ns.min(cap);
                            self.discard();
                        } else {
                            let mut reset = w.clone();
                            if kind == "window_limit" || kind == "missing_page" {
                                let Some(cap) = v::smaller(w.ask.1 - w.ask.0) else {
                                    return Ok(());
                                };
                                self.limits.window_ns = cap;
                                let edge =
                                    self.gaps()?.first().context("缺少断点")?.0 - w.piece.span.0;
                                reset.ask =
                                    v::window(edge, w.ask.1, cap).context("无法继续缩窗")?;
                            } else {
                                reset.metadata = None
                            }
                            reset.pages.clear();
                            self.discard();
                            self.active = Some(reset);
                        }
                        self.blocked = None;
                    }
                    "permission" | "unavailable" | "read_error" | "missing_media" => {}
                    _ => bail!("未知错误类别"),
                }
                return Ok(());
            }
            Change::Resume => {
                if self
                    .active
                    .as_ref()
                    .is_some_and(|w| w.piece.media.verify(root).is_err())
                {
                    self.discard();
                }
            }
        }
        self.blocked = None;
        Ok(())
    }
    fn output(&self, root: &Path) -> Result<Value> {
        let gaps = self.gaps()?;
        let m = &self.source.media;
        let mut data = json!({"uncovered_ns":gaps,"completed_windows":self.done.len(),"limits":self.limits,
            "duration_ns":m.duration,"video":m.video(),"blocked":self.blocked,"version":self.version,
            "next":if self.blocked.is_some(){"resolve_block"}else if !gaps.is_empty(){"next"}else{"catalog"}});
        if self.blocked.is_some() {
            data["status"] = json!("blocked");
        }
        if let Some(w) = &self.active {
            if !v::expose(
                self.blocked.is_some(),
                self.blocked.is_none() && w.piece.media.verify(root).is_ok(),
            ) {
                data["status"] = json!("blocked");
                data["next"] = json!("resolve_block");
                if self.blocked.is_none() {
                    data["blocked"] = json!("活动分片缺失或内容已改变，核实原片后使用 resume");
                }
                return Ok(data);
            }
            data["original_ns"] = json!(w.projected(m)?);
            data["piece"] = json!(w.piece);
            data["path"] = json!(ledger::safe(root, &w.piece.media.path)?);
            if self.blocked.is_none() {
                if m.video() && w.metadata.is_none() {
                    data["next"] = json!("get_metadata")
                } else {
                    let request = w.request(w.pages.last().map_or("", |p| &p.next_cursor))?;
                    data["request"] = json!(request);
                    data["start_seconds"] = json!(watch_media::seconds(w.ask.0));
                    data["end_seconds"] = json!(watch_media::seconds(w.ask.1));
                    data["next"] = json!(if m.video() { "video_view" } else { "listen" });
                }
            }
        } else if gaps.is_empty() && self.blocked.is_none() {
            data["evidence"] = json!(self.evidence()?);
        }
        Ok(data)
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Limits(Limits),
    Metadata(Metadata),
    Page(Page),
    Gap { range: Span, reason: String },
    Failure { kind: String, reason: String },
    Resume,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    id: i64,
    parts_ns: Vec<Span>,
    summary: String,
    reason: String,
    people: Vec<String>,
    keywords: Vec<String>,
    risks: Vec<String>,
    edit: String,
    reserve: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    evidence: String,
    reason: String,
    rules: Value,
    choices: Vec<Decision>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    source_key: String,
    generation: i64,
    change: T,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    source_key: String,
    version: i64,
    ids: Vec<i64>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    member_id: String,
    live_id: String,
    source_key: String,
    digest: String,
    revision: i64,
    version: i64,
    id: i64,
    evidence: String,
    book_hash: String,
}
impl Book {
    fn normalize(&mut self) -> Result<()> {
        for choice in &mut self.choices {
            choice.parts_ns.sort_unstable();
            let mut parts = vec![];
            for x in &choice.parts_ns {
                if let Some(last) = parts.last_mut()
                    && let Some(union) = v::merge(*last, *x)
                {
                    *last = union;
                } else {
                    parts.push(*x)
                }
            }
            choice.parts_ns = parts;
        }
        Ok(())
    }
    fn entries<'a>(&'a self, source: &'a Original) -> Result<Vec<v::Entry<'a, Decision>>> {
        ensure!(detail(&self.reason), "缺少本版判断依据");
        let mut rows = vec![];
        for c in &self.choices {
            ensure!(
                detail(&c.summary)
                    && detail(&c.reason)
                    && detail(&c.edit)
                    && !c.people.is_empty()
                    && c.people
                        .iter()
                        .chain(&c.keywords)
                        .chain(&c.risks)
                        .all(|s| detail(s)),
                "缺少选段依据"
            );
            rows.push((c.id, c.parts_ns.as_slice(), c));
        }
        v::catalog(source.source(), source.media.duration, &rows)
            .context("候选标识、范围、时长无效或剪点重复")
    }
    fn show(&self, source: &Original) -> Result<Value> {
        let mut choices = vec![];
        for (_, rank, (_, _, c), duration) in self.entries(source)? {
            let mut data = json!(c);
            data["rank"] = json!(rank);
            data["duration_ns"] = json!(duration);
            choices.push(data);
        }
        Ok(
            json!({"choices":choices,"reason":self.reason,"rules":self.rules,"evidence":self.evidence}),
        )
    }
}

struct Record {
    key: String,
    generation: i64,
    prior: String,
    task: Task,
}
impl Record {
    fn carry_forward(&mut self, job: Job) -> Result<()> {
        let source = &self.task.source;
        let prior:Option<(String,String,String)>=job.db.query_row(
            "SELECT source_key,state,state_hash FROM watch_tasks
             WHERE member_id=? AND live_id=? AND revision<? ORDER BY revision DESC,source_key LIMIT 1",
            params![job.member,job.live,source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((key, body, stamp)) = prior else {
            return Ok(());
        };
        ensure!(integrity::hash(body.as_bytes()) == stamp, "旧观看断点损坏");
        let task: Task = serde_json::from_str(&body)?;
        ensure!(hash(&task.source)? == key, "旧原片版本无法核对");
        let (a, b) = (&task.source.media, &source.media);
        let same = task.source.kind == source.kind
            && task.source.date == source.date
            && a.origin == b.origin
            && a.rate == b.rate
            && a.size == b.size
            && a.audio_start == b.audio_start
            && a.camera_start == b.camera_start;
        if !same {
            return Ok(());
        }
        let mut accepted = vec![];
        for mut w in task.done {
            let Some(span) = w.replay(a)? else { continue };
            if w.fingerprint.is_none()
                || v::context(span, a.duration) != v::context(span, b.duration)
            {
                continue;
            }
            let measured = watch_media::fingerprint(job.root, b, span).ok();
            if v::reusable(
                task.source.source(),
                source.source(),
                same,
                w.fingerprint.as_deref(),
                measured.as_deref(),
            ) {
                w.from = Some(key.clone());
                ensure!(w.replay(b)? == Some(span), "跨版本窗口不符");
                accepted.push(w);
            }
        }
        b.verify(job.root)?;
        self.task.done = accepted;
        Ok(())
    }
    fn load(job: Job, source: Original) -> Result<Self> {
        let key = hash(&source)?;
        let row:Option<(i64,String,String,String)>=job.db.query_row(
            "SELECT generation,last_input,state,state_hash FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=?",
            params![job.member,job.live,key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        if let Some((generation, prior, body, stamp)) = row {
            ensure!(
                integrity::hash(body.as_bytes()) == stamp,
                "观看断点摘要异常"
            );
            let task: Task = serde_json::from_str(&body)?;
            ensure!(
                task.source == source && generation > 0,
                "原片或观看断点不一致"
            );
            task.gaps()?;
            Ok(Self {
                key,
                generation,
                prior,
                task,
            })
        } else {
            Ok(Self {
                key,
                generation: 0,
                prior: String::new(),
                task: Task::new(source),
            })
        }
    }
    fn save(&mut self, job: Job, input: &str) -> Result<()> {
        ensure!(!job.db.is_autocommit(), "缺少观看写事务");
        let body = serde_json::to_string(&self.task)?;
        let stamp = integrity::hash(body.as_bytes());
        let (next, write) = v::checkpoint(v::Write {
            member: job.member,
            live: job.live,
            key: &self.key,
            revision: self.task.source.revision,
            generation: self.generation,
            input,
            body: &body,
            stamp: &stamp,
        })
        .context("观看代次或身份无效")?;
        let n = job.db.execute(write.sql, ticket::params(write.args))?;
        let (g,actual):(i64,String)=job.db.query_one(
            "SELECT generation,state FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND state_hash=? AND last_input=?",
            params![job.member,job.live,self.key,stamp,input],|r|Ok((r.get(0)?,r.get(1)?)))?;
        ensure!(
            v::persisted(n, g, next, body.as_bytes(), actual.as_bytes()),
            "观看断点写入冲突"
        );
        self.generation = next;
        Ok(())
    }
    fn book(&self, job: Job, version: i64) -> Result<(Book, String)> {
        ensure!(
            version > 0 && version <= self.task.version,
            "候选库版本不存在"
        );
        let evidence = self.task.evidence()?;
        let (raw,stamp):(String,String)=job.db.query_one(
            "SELECT body,body_hash FROM watch_books WHERE member_id=? AND live_id=? AND source_key=? AND version=? AND evidence=?",
            params![job.member,job.live,self.key,version,evidence],|r|Ok((r.get(0)?,r.get(1)?))).context("覆盖依据变化，须按新证据修订候选库")?;
        ensure!(integrity::hash(raw.as_bytes()) == stamp, "候选库摘要不符");
        let book: Book = serde_json::from_str(&raw)?;
        ensure!(book.evidence == evidence, "候选库覆盖依据不符");
        book.entries(&self.task.source)?;
        Ok((book, stamp))
    }
    fn for_work(&self, job: Job, version: i64, sealed: bool) -> Result<(Book, String)> {
        let (book, stamp) = self.book(job, version)?;
        let current = if sealed {
            Vec::new()
        } else {
            serde_json::to_vec(&keywords::list(job.db, job.member)?)?
        };
        if !v::current_rules(&serde_json::to_vec(&book.rules)?, &current, sealed) {
            return Err(RulesChanged(version).into());
        }
        Ok((book, stamp))
    }
    fn commit_book(&mut self, job: Job, mut book: Book) -> Result<()> {
        let evidence = self.task.evidence()?;
        ensure!(
            book.evidence == evidence && book.rules == keywords::list(job.db, job.member)?,
            "原片覆盖或内容规则已变化"
        );
        book.normalize()?;
        book.entries(&self.task.source)?;
        for (i, c) in book.choices.iter().enumerate() {
            for prior in &book.choices[..i] {
                ensure!(
                    !same_cut(&prior.parts_ns, &c.parts_ns)?,
                    "同一原片时间不得重复入库"
                );
            }
        }
        let mut history = job.db.prepare(
            "SELECT body,body_hash FROM watch_books
            WHERE member_id=? AND live_id=? AND source_key=?",
        )?;
        for row in history.query_map(params![job.member, job.live, self.key], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })? {
            let (body, stamp) = row?;
            ensure!(
                integrity::hash(body.as_bytes()) == stamp,
                "历史候选库摘要异常"
            );
            for old in serde_json::from_str::<Book>(&body)?.choices {
                for c in &book.choices {
                    ensure!(
                        v::stable((old.id, &old.parts_ns), (c.id, &c.parts_ns))
                            && (old.id == c.id || !same_cut(&old.parts_ns, &c.parts_ns)?),
                        "同一原片剪点须沿用已有事件编号"
                    );
                }
            }
        }
        let body = serde_json::to_string(&book)?;
        let stamp = integrity::hash(body.as_bytes());
        let (version, plan) = v::save_book(v::BookWrite {
            member: job.member,
            live: job.live,
            key: &self.key,
            previous: self.task.version,
            evidence: &evidence,
            body: &body,
            stamp: &stamp,
            created: ledger::now(),
        })
        .context("候选库版本或写入依据无效")?;
        ensure!(!job.db.is_autocommit(), "候选库与断点须在同一事务提交");
        let n = job.db.execute(plan.sql, ticket::params(plan.args))?;
        self.task.version = version;
        let (read, actual) = self.book(job, version)?;
        ensure!(
            v::persisted(
                n,
                version,
                self.task.version,
                body.as_bytes(),
                serde_json::to_string(&read)?.as_bytes()
            ) && actual == stamp,
            "候选库写入核对失败"
        );
        Ok(())
    }
    fn select(&self, job: Job, s: Selection) -> Result<Value> {
        ensure!(
            s.source_key == self.key && !s.ids.is_empty(),
            "来源变化或未指定候选"
        );
        let (book, stamp) = self.for_work(job, s.version, false)?;
        let mut clips = vec![];
        let mut selected = vec![];
        let mut seen = HashSet::new();
        for id in s.ids {
            ensure!(seen.insert(id), "重复选择候选");
            let c = book
                .choices
                .iter()
                .find(|c| c.id == id)
                .context("该版本无此候选")?;
            selected.push(c);
            let link = Reference {
                member_id: job.member.to_string(),
                live_id: job.live.into(),
                source_key: self.key.clone(),
                digest: self.task.source.media.digest.clone(),
                revision: self.task.source.revision,
                version: s.version,
                id,
                evidence: book.evidence.clone(),
                book_hash: stamp.clone(),
            };
            let mut parts = vec![];
            for &(start, end) in &c.parts_ns {
                let a: Value = serde_json::from_str(&watch_media::seconds(start))?;
                let b: Value = serde_json::from_str(&watch_media::seconds(end))?;
                parts.push(json!([a, b]));
            }
            clips.push(json!({"watch":link,"parts":parts}));
        }
        self.check(job, &clips, false)?;
        let draft = json!({"member_id":job.member.to_string(),"live_id":job.live,"clips":clips});
        let mut out = tempfile::Builder::new()
            .prefix("selection-")
            .suffix(".json")
            .tempfile_in(ledger::safe(job.root, ".tmp")?)?;
        serde_json::to_writer_pretty(&mut out, &draft)?;
        out.flush()?;
        let (_, file) = out.keep()?;
        Ok(
            json!({"path":file.strip_prefix(job.root)?,"next":"prepare_production",
            "selection":{"version":s.version,"choices":selected,"rules":book.rules,"book_hash":stamp}}),
        )
    }
    fn check(&self, job: Job, clips: &[Value], sealed: bool) -> Result<()> {
        let mut ids = HashSet::new();
        let mut ranges = Vec::<Vec<Span>>::new();
        let mut cached = std::collections::HashMap::new();
        for clip in clips {
            let r: Reference = serde_json::from_value(clip["watch"].clone())
                .context("缺少有效观看来源，先从候选库选择")?;
            ensure!(
                r.source_key == self.key && ids.insert(r.id),
                "原片版本不符或候选重复"
            );
            if let std::collections::hash_map::Entry::Vacant(e) = cached.entry(r.version) {
                e.insert(self.for_work(job, r.version, sealed)?);
            }
            let (book, stamp) = &cached[&r.version];
            let c = book
                .choices
                .iter()
                .find(|c| c.id == r.id)
                .context("候选不存在")?;
            let parts = ranges_for(clip)?;
            let expected = v::Link {
                source: self.task.source.source(),
                version: r.version,
                id: c.id,
                evidence: &book.evidence,
                parts: &c.parts_ns,
            };
            let got = v::Link {
                source: v::Source {
                    member: domain::codec::positive(r.member_id.as_bytes()).context("成员无效")?,
                    live: domain::codec::positive(r.live_id.as_bytes()).context("场次无效")?,
                    revision: r.revision,
                    digest: &r.digest,
                },
                version: r.version,
                id: r.id,
                evidence: &r.evidence,
                parts: &parts,
            };
            ensure!(
                stamp == &r.book_hash && v::selected(expected, got),
                "候选来源或剪点不一致，先修订观看候选库"
            );
            for prior in &ranges {
                ensure!(!same_cut(prior, &parts)?, "所选候选覆盖相同的原片时间");
            }
            ranges.push(parts);
        }
        Ok(())
    }
}
pub fn ranges_for(clip: &Value) -> Result<Vec<Span>> {
    clip["parts"]
        .as_array()
        .context("缺少原片剪点")?
        .iter()
        .map(|p| plan::range(p, i64::MAX))
        .collect()
}
pub fn require(job: Job, clips: &[Value]) -> Result<()> {
    if clips.is_empty() {
        return Ok(());
    }
    eligible(job, clips, false).inspect_err(explain)
}
pub(super) fn eligible(job: Job, clips: &[Value], sealed: bool) -> Result<()> {
    let source = original(job)?;
    Record::load(job, source)?.check(job, clips, sealed)
}
pub(super) fn same_cut(a: &[Span], b: &[Span]) -> Result<bool> {
    v::same_coverage(a, b).context("剪点顺序或边界无效")
}

// Execution only. Ledger links are separate from (and never consulted when
// building) the ranked catalog. Bind the use in the plan writer's transaction.
pub fn bind(db: &Connection, clip: &Value) -> Result<()> {
    let r: Reference = serde_json::from_value(clip["watch"].clone())?;
    let cut = hash(&ranges_for(clip)?)?;
    let id = clip["clip_id"].as_str().context("缺少制作编号")?;
    let plan = v::bind(id, &r.source_key, r.version, r.id, &cut, &r.book_hash);
    ensure!(
        !db.is_autocommit() && db.execute(plan.sql, ticket::params(plan.args))? == 1,
        "制作引用冲突"
    );
    Ok(())
}
pub fn bound(job: Job, clip: &Value, id: &str, sealed: bool) -> Result<()> {
    verify_bound(job, clip, id, sealed).inspect_err(explain)
}
fn verify_bound(job: Job, clip: &Value, id: &str, sealed: bool) -> Result<()> {
    eligible(job, std::slice::from_ref(clip), sealed)?;
    let r: Reference = serde_json::from_value(clip["watch"].clone())?;
    ensure!(
        clip["clip_id"] == id
            && ledger::exists(
                job.db,
                "SELECT 1 FROM watch_uses u JOIN candidates c USING(clip_id)
         WHERE c.member_id=? AND c.live_id=? AND u.clip_id=? AND u.source_key=?
         AND u.version=? AND u.event_id=? AND u.cut_key=? AND u.book_hash=?",
                params![
                    job.member,
                    job.live,
                    id,
                    r.source_key,
                    r.version,
                    r.id,
                    hash(&ranges_for(clip)?)?,
                    r.book_hash
                ]
            )?,
        "复核版本与原候选库引用不一致"
    );
    Ok(())
}
pub(super) fn reviewable(job: Job, clip: &Value) -> Result<bool> {
    if clip["watch"].is_null() {
        return Ok(false);
    }
    let id = clip["clip_id"].as_str().context("缺少制作编号")?;
    match verify_bound(job, clip, id, false) {
        Ok(()) => Ok(true),
        Err(e)
            if e.downcast_ref::<rusqlite::Error>()
                .is_some_and(|cause| !matches!(cause, rusqlite::Error::QueryReturnedNoRows)) =>
        {
            Err(e)
        }
        Err(_) => Ok(false),
    }
}
pub fn distinct(job: Job, clips: &[Value]) -> Result<()> {
    let prior=ledger::rows(job.db,"SELECT u.source_key,u.event_id,u.cut_key,u.book_hash,b.body,b.body_hash,w.state,w.state_hash
        FROM watch_uses u JOIN candidates c USING(clip_id)
        LEFT JOIN watch_books b ON b.member_id=c.member_id AND b.live_id=c.live_id AND b.source_key=u.source_key AND b.version=u.version
        LEFT JOIN watch_tasks w ON w.member_id=c.member_id AND w.live_id=c.live_id AND w.source_key=u.source_key
        WHERE c.member_id=? AND c.live_id=? AND c.state='posted'",params![job.member,job.live])?;
    for row in prior {
        let raw = row["state"].as_str().context("原稿缺少观看断点")?;
        let body = row["body"].as_str().context("原稿缺少观看候选库")?;
        ensure!(
            integrity::hash(raw.as_bytes()) == row["state_hash"]
                && integrity::hash(body.as_bytes()) == row["body_hash"]
                && row["body_hash"] == row["book_hash"],
            "原稿观看断点或候选库摘要异常"
        );
        let task: Task = serde_json::from_str(raw)?;
        let book: Book = serde_json::from_str(body)?;
        ensure!(
            hash(&task.source)? == row["source_key"]
                && task.source.member == job.member
                && task.source.live.to_string() == job.live,
            "原稿观看来源不符"
        );
        let old = book
            .choices
            .iter()
            .find(|c| row["event_id"] == c.id)
            .context("原稿候选不存在")?;
        ensure!(hash(&old.parts_ns)? == row["cut_key"], "原稿剪点摘要不符");
        for clip in clips {
            let r: Reference = serde_json::from_value(clip["watch"].clone())?;
            ensure!(
                !v::duplicate(
                    task.source.media.digest.as_bytes(),
                    r.digest.as_bytes(),
                    row["source_key"] == r.source_key,
                    old.id == r.id,
                    same_cut(&old.parts_ns, &ranges_for(clip)?)?
                ),
                "该观看候选或原片时间已投稿"
            );
        }
    }
    Ok(())
}
pub fn supplement(job: Job, clips: &[Value]) -> Result<()> {
    require(job, clips)?;
    distinct(job, clips)?;
    if ledger::exists(
        job.db,
        "SELECT 1 FROM candidates c LEFT JOIN watch_uses u USING(clip_id)
        WHERE c.member_id=? AND c.live_id=? AND c.state='posted' AND u.clip_id IS NULL",
        params![job.member, job.live],
    )? {
        let (batch, old) = plan::saved(job).context("旧稿缺少可核对的原剪点，暂停补剪")?;
        let mut checked = 0usize;
        for c in old["clips"].as_array().context("缺少原候选")? {
            if ledger::exists(job.db,"SELECT 1 FROM candidates c LEFT JOIN watch_uses u USING(clip_id)
                WHERE batch=? AND member_id=? AND live_id=? AND c.clip_id=? AND signature=? AND state='posted' AND u.clip_id IS NULL",
                params![batch.id,job.member,job.live,c["clip_id"].as_str(),plan::signature(c)?])?{
                let prior=ranges_for(c)?;
                for item in clips{ensure!(!same_cut(&prior,&ranges_for(item)?)?,"补剪与原稿剪点重复")}
                checked+=1;
            }
        }
        let count: usize = job.db.query_one(
            "SELECT count(*) FROM candidates c LEFT JOIN watch_uses u USING(clip_id)
            WHERE member_id=? AND live_id=? AND state='posted' AND u.clip_id IS NULL",
            params![job.member, job.live],
            |r| r.get(0),
        )?;
        ensure!(count == checked, "旧稿剪点不全，无法排重");
    }
    Ok(())
}
pub fn protecting(job: Job) -> Result<bool> {
    // A download can have a durable source and still need that file to
    // finish its receipt. Older projects have no download journal.
    let pending = if ledger::exists(
        job.db,
        "SELECT 1 FROM main.sqlite_schema WHERE type='table' AND name='download_intents' COLLATE NOCASE",
        [],
    )? {
        Some(ledger::exists(
            job.db,
            "SELECT 1 FROM main.download_intents WHERE live_id=?",
            [job.live],
        )?)
    } else {
        None
    };
    Ok(v::hold_inputs(pending, unfinished(job)?))
}
fn unfinished(job: Job) -> Result<bool> {
    let mut stmt=job.db.prepare("SELECT state,state_hash FROM watch_tasks w LEFT JOIN source_revisions s USING(member_id,live_id)
        WHERE member_id=? AND live_id=? AND (s.revision IS NULL OR w.revision=s.revision)")?;
    for row in stmt.query_map(params![job.member, job.live], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (body, stamp) = row?;
        ensure!(
            integrity::hash(body.as_bytes()) == stamp,
            "观看记录损坏，保留原片"
        );
        let task: Task = serde_json::from_str(&body)?;
        let Ok(evidence) = task.evidence() else {
            return Ok(true);
        };
        if !ledger::exists(
            job.db,
            "SELECT 1 FROM watch_books WHERE member_id=? AND live_id=? AND source_key=? AND version=? AND evidence=?",
            params![
                job.member,
                job.live,
                hash(&task.source)?,
                task.version,
                evidence
            ],
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}
// This table only records freshly created files. Never infer ownership from
// a name, an old window, a manual recording or a current batch dependency.
pub(super) fn own(
    job: Job,
    key: &str,
    role: &str,
    rel: &str,
    file: &Path,
    digest: &str,
) -> Result<()> {
    let stamp = ledger::fingerprint(file)?;
    ensure!(
        !job.db.is_autocommit()
            && ledger::digest(file)? == digest
            && ledger::identity(file)? == stamp.full,
        "独立产物在登记时变化"
    );
    ensure!(job.db.execute("INSERT INTO watch_files(path,member_id,live_id,source_key,role,stable,digest,quarantine) VALUES(?,?,?,?,?,?,?,?)",
        params![rel,job.member,job.live,key,role,stamp.stable,digest,format!(".tmp/watch-retire-{}",Uuid::new_v4())])?==1,"产物登记失败");
    Ok(())
}
fn retire(job: Job, row: &Value) -> Result<()> {
    let rel = row["path"].as_str().context("缺少登记路径")?;
    let stage = row["quarantine"].as_str().context("缺少隔离路径")?;
    let stable = row["stable"].as_str().context("缺少文件身份")?;
    let sha = row["digest"].as_str().context("缺少文件摘要")?;
    ensure!(
        stage.starts_with(".tmp/watch-retire-") && Path::new(stage).components().count() == 2,
        "隔离路径越界"
    );
    let path = ledger::safe(job.root, rel)?;
    let staged = ledger::safe(job.root, stage)?;
    let present = path.try_exists()?;
    let action = domain::files::recover(
        present,
        staged.try_exists()?,
        present && ledger::fingerprint(&path)?.stable == stable && ledger::digest(&path)? == sha,
    )
    .context("独立产物或隔离路径已变化，保留现场")?;
    if matches!(action, domain::files::Action::Stage) {
        ledger::publish_directory(job.root, &path, &staged)?;
    }
    if staged.try_exists()? {
        let file = ledger::fingerprint(&staged)?;
        ensure!(
            domain::files::unlink(
                Some(stable),
                &file,
                sha,
                &ledger::digest(&staged)?,
                &ledger::identity(&staged)?,
                path.try_exists()?
            ),
            "隔离后身份不符，保留现场"
        );
        rustix::fs::unlinkat(
            ledger::parent(job.root, &staged)?,
            staged.file_name().context("缺少隔离文件名")?,
            rustix::fs::AtFlags::empty(),
        )?;
    }
    ensure!(!path.try_exists()? && job.db.execute("DELETE FROM watch_files WHERE member_id=? AND live_id=? AND path=? AND quarantine=?",
        params![job.member,job.live,rel,stage])?==1,"清理登记已变化");
    if row["role"] == "piece"
        && let Some(folder) = path.parent()
    {
        let _ = fs::remove_dir(folder);
    }
    Ok(())
}
fn release_pieces(job: Job, record: &Record) -> Result<()> {
    let tx =
        rusqlite::Transaction::new_unchecked(job.db, rusqlite::TransactionBehavior::Immediate)?;
    let job = Job { db: &tx, ..job };
    let t = &record.task;
    let committed = ledger::exists(
        &tx,
        "SELECT 1 FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND generation=? AND state_hash=?",
        params![
            job.member,
            job.live,
            record.key,
            record.generation,
            hash(t)?
        ],
    )?;
    let next = t.gaps()?.first().copied();
    for row in ledger::rows(
        &tx,
        "SELECT * FROM watch_files WHERE member_id=? AND live_id=? AND source_key=? AND role='piece'",
        params![job.member, job.live, record.key],
    )? {
        let path = row["path"].as_str().context("缺少分片路径")?;
        ensure!(
            path.starts_with(".tmp/watch-")
                && Path::new(path).components().count() == 3
                && matches!(
                    Path::new(path).file_name().and_then(|s| s.to_str()),
                    Some("view.mp4" | "listen.wav")
                ),
            "分片路径异常"
        );
        let active = t
            .active
            .as_ref()
            .is_some_and(|w| w.piece.media.path == path);
        let reusable = t.done.last().is_some_and(|w| {
            w.piece.media.path == path
                && w.piece.media.video()
                && next.is_some_and(|(edge, _)| w.piece.span.0 <= edge && edge < w.piece.span.1)
        });
        let shared = ledger::exists(
            &tx,
            "SELECT 1 FROM watch_tasks WHERE json_extract(state,'$.active.piece.media.path')=?",
            [path],
        )?;
        if v::retire_piece(committed, active, reusable, shared, t.blocked.is_some()) {
            retire(job, &row)?;
        }
    }
    Ok(tx.commit()?)
}
// Batch cleanup never inherits an independent download. Explicitly preview
// this ledger after production closes, with its own scope and dependencies.
fn resources(job: Job, apply: bool) -> Result<()> {
    let Job {
        member,
        live,
        db,
        root,
    } = job;
    let edits_current = ledger::rows(
        db,
        "SELECT * FROM posts WHERE member_id=? AND live_id=?",
        params![member, live],
    )?
    .iter()
    .all(|p| audit::edit_state(db, root, p).1);
    let protected=protecting(job)? || !edits_current || !ledger::exists(db,
        "SELECT 1 FROM recordings WHERE member_id=?1 AND live_id=?2 AND edit_status IN ('done','skipped')
         AND NOT EXISTS(SELECT 1 FROM batch_jobs WHERE member_id=?1 AND live_id=?2 AND (closed=0 OR keep<>0))
         AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?1 AND live_id=?2)
         AND NOT EXISTS(SELECT 1 FROM local_tasks WHERE member_id=?1 AND live_id=?2 AND coalesce(json_extract(state,'$.closed'),0)<>1)
         AND NOT EXISTS(SELECT 1 FROM posts WHERE member_id=?1 AND live_id=?2 AND
              (state IS NOT 'public' OR public_ok IS NOT 1 OR zone_ok IS NOT 1 OR statement_ok IS NOT 1 OR season_ok IS NOT 1 OR error IS NOT NULL))",
        params![member,live])?;
    let rows = ledger::rows(
        db,
        "SELECT * FROM watch_files WHERE member_id=? AND live_id=? AND role IN ('source','transcript') ORDER BY path",
        params![member, live],
    )?;
    let mut files = vec![];
    let mut checks = vec![];
    for row in &rows {
        let rel = row["path"].as_str().context("缺少原路径")?;
        let path = ledger::safe(root, rel)?;
        let stage = ledger::safe(root, row["quarantine"].as_str().context("缺少隔离路径")?)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("缺少文件名")?;
        let shared=ledger::exists(db,"SELECT 1 FROM dependencies JOIN batch_jobs USING(batch,member_id,live_id) WHERE path=?1 AND closed=0
            UNION ALL SELECT 1 FROM generated_files WHERE path=?1 AND cleaned=0
            UNION ALL SELECT 1 FROM manual_sources WHERE filename=?2 OR (live_id=?3 AND ?5='source')
            UNION ALL SELECT 1 FROM recordings WHERE (filename=?2 OR source_path=?1) AND live_id<>?3
            UNION ALL SELECT 1 FROM transcripts WHERE path=?1 AND (member_id<>?4 OR live_id<>?3)",
            params![rel,name,live,member,row["role"].as_str()])?;
        let owned = if row["role"] == "source" {
            Path::new(rel).parent() == Some(Path::new("Source"))
                && ledger::exists(
                    db,
                    "SELECT 1 FROM recordings JOIN source_revisions USING(member_id,live_id) WHERE member_id=? AND live_id=? AND source_path=? AND origin='download' AND digest=?",
                    params![member, live, rel, row["digest"].as_str()],
                )?
        } else {
            Path::new(rel).parent() == Some(Path::new(".tmp"))
                && name.starts_with(&format!("{member}-{live}-"))
                && name.ends_with(".jsonl")
        };
        let p = path.try_exists()?;
        let q = stage.try_exists()?;
        let file = if p { &path } else { &stage };
        let unchanged = !(p && q)
            && (!p && !q
                || ledger::fingerprint(file).is_ok_and(|s| {
                    row["stable"] == s.stable
                        && ledger::digest(file).is_ok_and(|d| row["digest"] == d)
                }));
        files.push(json!({"path":rel,"role":row["role"],"eligible":!protected && !shared && owned && unchanged,
            "shared":shared,"unchanged":unchanged,"present":p,"staged":q}));
        checks.push((shared, owned, unchanged));
    }
    let preview = hash(&(member, live, protected, &rows, &files))?;
    if apply {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Approval {
            preview_id: String,
            confirmed: bool,
        }
        let approval: Approval = serde_json::from_reader(std::io::stdin())?;
        ensure!(
            approval.confirmed && approval.preview_id == preview && !protected,
            "预览已变化、未确认或仍有未结任务"
        );
        for (row, (shared, owned, unchanged)) in rows.iter().zip(checks) {
            if !v::release_input(
                preview.as_bytes(),
                approval.preview_id.as_bytes(),
                protected,
                edits_current,
                shared,
                owned,
                unchanged,
            ) {
                continue;
            }
            retire(job, row)?;
            if row["role"] == "source" {
                ensure!(db.execute("UPDATE recordings SET status='missing',source_path=NULL WHERE member_id=? AND live_id=? AND source_path=?",
                    params![member,live,row["path"].as_str()])?==1,"原片登记已变化");
            } else {
                db.execute(
                    "UPDATE transcripts SET complete=0 WHERE member_id=? AND live_id=? AND path=?",
                    params![member, live, row["path"].as_str()],
                )?;
            }
            reply::append("removed", row["path"].clone());
        }
    }
    let out = json!({"files":files,"protected":protected,"preview_id":preview,"applied":apply});
    println!("{out}");
    reply::put(out);
    Ok(())
}
pub fn run(root: &Path, member: &str, live: &str, action: &str) -> Result<()> {
    let member = domain::codec::positive(member.as_bytes()).context("成员 ID 无效")?;
    domain::codec::positive(live.as_bytes()).context("场次 ID 无效")?;
    if matches!(action, "resources" | "release") {
        let db = recordings::open(root)?;
        let tx =
            rusqlite::Transaction::new_unchecked(&db, rusqlite::TransactionBehavior::Immediate)?;
        resources(
            Job {
                root,
                db: &tx,
                member,
                live,
            },
            action == "release",
        )?;
        return Ok(tx.commit()?);
    }
    let db = open(root)?;
    let tx = db.unchecked_transaction()?;
    let job = Job {
        root,
        db: &tx,
        member,
        live,
    };
    reply::put(json!({"member_id":member.to_string(),"live_id":live,"next":"check_original"}));
    if action == "history" {
        let rows = ledger::rows(
            &tx,
            "SELECT source_key,version,evidence,body,body_hash,created FROM watch_books
            WHERE member_id=? AND live_id=? ORDER BY created,source_key,version",
            params![member, live],
        )?;
        reply::put(json!({"history":rows,"next":"none"}));
        println!("{}", json!(rows));
        return Ok(());
    }
    let source = original(job).inspect_err(|err| {
        reply::put(json!({"error":"watch_source_unavailable","blocked":format!("{err:#}")}))
    })?;
    let mut record = Record::load(job, source)?;
    if record.generation == 0 && record.task.source.revision > 1 {
        record.carry_forward(job)?;
    }
    let rules = keywords::list(&tx, member)?;
    let mut extra = json!({});
    let mut failed = None;
    let mut dirty = record.generation == 0;
    let mut input = String::new();
    let mut prepared = None;
    match action {
        "next" => {
            ensure!(
                record.task.blocked.is_none(),
                "先解决阻塞，使用 resume 续看"
            );
            let active = record.task.active.is_some();
            match record.task.prepare(root) {
                Err(err) => {
                    record.task.blocked = Some(format!("{err:#}"));
                    failed = Some(err);
                    dirty = true;
                }
                Ok(guard) => {
                    prepared = guard;
                    dirty |= !active && record.task.active.is_some();
                }
            }
        }
        "record" | "catalog" => {
            let raw = std::io::read_to_string(std::io::stdin())?;
            let env: Envelope<Value> = serde_json::from_str(&raw)?;
            ensure!(env.source_key == record.key, "请求来源已改变");
            input = hash(&(action, &raw))?;
            let next = v::advance(
                record.generation,
                env.generation,
                record.prior.as_bytes(),
                input.as_bytes(),
            )
            .context("观看代次已变化，重读当前请求")?;
            if next != record.generation {
                if action == "catalog" {
                    record
                        .commit_book(job, serde_json::from_str::<Envelope<Book>>(&raw)?.change)?;
                } else {
                    let change = serde_json::from_str::<Envelope<Change>>(&raw)?.change;
                    let saved = record.task.active.clone();
                    if let Err(err) = record.task.apply(root, change) {
                        record.task.active = saved;
                        record.task.blocked = Some(format!("{err:#}"));
                        failed = Some(err);
                        input.clear();
                    }
                }
                dirty = true;
            }
        }
        "evidence" => {
            extra = json!({"windows":record.task.done,"pending":record.task.active.as_ref().filter(|w|
                record.task.blocked.is_none() && w.piece.media.verify(root).is_ok()),
            "issues":record.task.issues,"retired":record.task.retired.len()})
        }
        "select" => {
            extra = record
                .select(job, serde_json::from_reader(std::io::stdin())?)
                .inspect_err(explain)?
        }
        "status" => {}
        _ => bail!("不支持的观看操作"),
    }
    if dirty {
        record.save(job, &input)?
    }
    if let Some(guard) = &prepared {
        let m = &record
            .task
            .active
            .as_ref()
            .context("缺少活动窗口")?
            .piece
            .media;
        let file = ledger::safe(root, &m.path)?;
        ensure!(file.parent() == Some(guard.path()), "分片目录不符");
        own(job, &record.key, "piece", &m.path, &file, &m.digest)?;
    }
    let mut data = record.task.output(root)?;
    data["rules"] = rules;
    data["kind"] = json!(record.task.source.kind);
    data["started_at"] = json!(record.task.source.date);
    data["generation"] = json!(record.generation);
    data["source_key"] = json!(record.key);
    data["source_revision"] = json!(record.task.source.revision);
    if action != "select" && data["evidence"].is_string() && record.task.version > 0 {
        let current = ledger::exists(
            &tx,
            "SELECT 1 FROM watch_books WHERE member_id=? AND live_id=? AND source_key=? AND version=? AND evidence=?",
            params![
                member,
                live,
                record.key,
                record.task.version,
                data["evidence"].as_str()
            ],
        )?;
        if current {
            let (book, _) = record.book(job, record.task.version)?;
            data["library"] = book.show(&record.task.source)?;
            data["library"]["member_id"] = json!(member.to_string());
            data["library"]["live_id"] = json!(live);
            data["library"]["source_key"] = json!(record.key);
            data["library"]["version"] = json!(record.task.version);
            data["next"] = json!(if book.rules == data["rules"] {
                "none"
            } else {
                "refresh_judgment"
            });
        }
    }
    tx.commit()?;
    if let Some(guard) = prepared {
        let _ = guard.keep();
    }
    if matches!(action, "next" | "record" | "catalog")
        && let Err(e) = release_pieces(
            Job {
                root,
                db: &db,
                member,
                live,
            },
            &record,
        )
    {
        data["retained_piece"] = json!(format!("{e:#}"));
    }
    data.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    println!("{data}");
    reply::put(data);
    if let Some(err) = failed {
        return Err(err);
    }
    Ok(())
}
