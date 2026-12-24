//! Observation ledger. Neither a title nor a publication decision is an input.
use super::*;
use domain::viewing::{self as v, Span};
use ledger::Job;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::Write;
use watch_media::{Limits, Media, Piece};
const SCHEMA: u8 = 3;
const CONTEXT_NS: i64 = 2_000_000_000;
fn session() -> Option<String> {
    std::env::var("CODEX_THREAD_ID")
        .ok()
        .filter(|id| !id.is_empty())
}

pub(super) fn profile(
    root: &Path,
    kind: &str,
    path: &str,
    transcript: Option<&String>,
) -> Result<()> {
    ensure!(
        matches!(kind, "video" | "radio")
            && (path.starts_with("Source/") || path.starts_with(".tmp/")),
        "仅支持项目内开发素材"
    );
    let started = std::time::Instant::now();
    let m = watch_media::probe(root, path, kind == "radio")?;
    let mut result = json!({"bytes":m.bytes,"bounds":m.bounds(),"probe_digest_ms":started.elapsed().as_millis()});
    let timer = std::time::Instant::now();
    let raw = watchaudio::scan(root, &m)?;
    result["scan_ms"] = json!(timer.elapsed().as_millis());
    let mut text = String::new();
    if let Some(file) = transcript {
        ensure!(
            file.starts_with(".tmp/") && file.ends_with(".jsonl"),
            "仅支持本地开发转录"
        );
        text = fs::read_to_string(ledger::safe(root, file)?)?;
    }
    let summary = watchaudio::summarize(&m, &text, String::new(), &raw)?;
    result["sound"] = json!({"coverage":summary.coverage,"bins":summary.bins,"required":summary.required.len(),"hints":summary.hints.len(),"groups":summary.groups().len(),"baseline":[summary.baseline_db,summary.baseline_hz,summary.baseline_tokens],"transcript_rows":text.lines().count()});
    if m.video() {
        let timer = std::time::Instant::now();
        let (piece, guard) = watch_media::silent_video(root, &m, false)?;
        result["proxy_ms"] = json!(timer.elapsed().as_millis());
        result["proxy"] = json!(piece.media);
        if m.short_audio_end.is_some() {
            let (end_window, _temp) = watch_media::prepare(
                root,
                &m,
                (m.duration - 10_000_000_000).max(0),
                m.duration,
                None,
            )?;
            result["tail_review"] = json!({"span_ns":end_window.span,"audio_end_ns":end_window.media.short_audio_end,"duration_ns":end_window.media.duration});
        }
        m.verify(root)?;
        let _ = guard.context("缺少概览目录")?.keep();
    } else {
        let timer = std::time::Instant::now();
        let a = m.bounds().0;
        let (piece, guard) =
            watch_media::prepare_range(root, &m, a, (a + 10_000_000_000).min(m.duration), None)?;
        result["carrier_ms"] = json!(timer.elapsed().as_millis());
        result["carrier"] = json!(piece);
        let _ = guard.context("缺少电台检查目录")?.keep();
    }
    result["total_ms"] = json!(started.elapsed().as_millis());
    println!("{result}");
    reply::put(result);
    Ok(())
}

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
    Ok(verified_original(job)?.0)
}
// A 1.0.3 task owns the unqualified key permanently. Never rewrite its
// inline pages or let a fresh selection refer to its book.
fn current_key(job: Job, source: &Original) -> Result<String> {
    let plain = hash(source)?;
    let separate = hash(&("watch-v3", source))?;
    if ledger::exists(
        job.db,
        "SELECT 1 FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=?",
        params![job.member, job.live, separate],
    )? {
        return Ok(separate);
    }
    let old: Option<(String, String, i64, i64)> = job
        .db
        .query_row(
            "SELECT state,state_hash,generation,revision FROM watch_tasks
         WHERE member_id=? AND live_id=? AND source_key=? AND json_type(state,'$.schema') IS NULL",
            params![job.member, job.live, plain],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    if let Some((body, stamp, generation, revision)) = old {
        ensure!(
            generation > 0
                && source.revision == revision
                && integrity::hash(body.as_bytes()) == stamp
                && LegacyTask::decode(&body)?.source == *source,
            "旧断点身份、格式或摘要异常，保留原记录"
        );
        return Ok(separate);
    }
    Ok(plain)
}
// Only non-publishing, in-session operations may reuse a checked source.
fn recent_source(job: Job) -> Result<Option<(Record, String)>> {
    let Some(thread) = session() else {
        return Ok(None);
    };
    let mut q=job.db.prepare_cached("SELECT w.source_key,w.state,w.state_hash,r.source_path,r.kind,r.started_at,s.digest,s.revision,w.generation,w.last_input
        FROM watch_tasks w JOIN recordings r USING(member_id,live_id)
        JOIN source_revisions s USING(member_id,live_id,revision)
        WHERE w.member_id=? AND w.live_id=? AND r.status='downloaded'
          AND json_type(w.state,'$.schema') IS NOT NULL")?;
    let mut rows = q.query(params![job.member, job.live])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let raw: String = row.get(1)?;
    let stamp: String = row.get(2)?;
    let key: String = row.get(0)?;
    let generation: i64 = row.get(8)?;
    let prior: String = row.get(9)?;
    ensure!(integrity::hash(raw.as_bytes()) == stamp, "断点摘要异常");
    let task: Task = serde_json::from_str(&raw)?;
    let Some(s) = &task.stamp else {
        return Ok(None);
    };
    let o = &task.source;
    if task.schema != SCHEMA
        || task.blocked.is_some()
        || s.session.as_deref() != Some(&thread)
        || !v::paging_light(true, false, true, s.at, ledger::now())
        || o.member != job.member
        || o.live.to_string() != job.live
        || current_key(job, o)? != key
        || o.media.path != row.get::<_, String>(3)?
        || o.kind != row.get::<_, String>(4)?
        || o.date != row.get::<_, String>(5)?
        || o.media.digest != row.get::<_, String>(6)?
        || o.revision != row.get::<_, i64>(7)?
        || ledger::identity(&ledger::safe(job.root, &o.media.path)?)? != s.source
        || rows.next()?.is_some()
    {
        return Ok(None);
    }
    let checked = s.source.clone();
    let record = Record {
        key,
        generation,
        prior,
        task,
    }
    .checked(job, &stamp, false)?;
    Ok(Some((record, checked)))
}
fn verified_original(job: Job) -> Result<(Original, String)> {
    verify_source(job, watch_media::probe)
}
fn verify_source(
    job: Job,
    probe: fn(&Path, &str, bool) -> Result<Media>,
) -> Result<(Original, String)> {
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
    let media = probe(job.root, &path, radio)?;
    ensure!(
        v::role(
            media.video(),
            false,
            media.silent,
            true,
            true,
            path.starts_with("Source/")
        ),
        "观看副本不能登记为制作来源"
    );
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
    Ok((
        Original {
            member: job.member,
            live,
            revision,
            kind,
            date,
            media,
        },
        before,
    ))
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
        // Host duration is a floating observation (e.g. 44.1 kHz).
        // Keep exact integer nanoseconds mandatory on every evidence page.
        let d = self
            .duration_seconds
            .as_f64()
            .filter(|d| d.is_finite() && *d > 0. && *d < 9_223_372_036.)
            .context("工具时长无效")?;
        let d = (d * 1e9).round() as i64;
        let dims = Some((self.width, self.height));
        ensure!(
            v::metadata(
                m.duration,
                d,
                v::role(m.video(), m.silent, m.silent, self.has_audio, false, false),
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    frames_only: bool,
    source_ref: String,
    cursor: String,
    range: Span,
    fps: serde_json::Number,
    resolution: u32,
    video: bool,
}
pub(super) fn view_parameters(range: Span, sampling: Option<(u32, u32)>) -> Result<Value> {
    let (picture, sound, _) = v::video_options("");
    let seconds = |ns| watch_media::seconds(ns).parse::<serde_json::Number>();
    let mut args = json!({
        "start": seconds(range.0)?, "end": seconds(range.1)?, "modalities":[sound]
    });
    if let Some((fps, resolution)) = sampling {
        args["modalities"] = json!([picture, sound]);
        args["fps"] = json!(fps);
        args["resolution"] = json!(resolution);
    }
    Ok(args)
}
impl Request {
    // This object goes to the host tool. Keep the persisted request separate:
    // evidence uses integer nanoseconds and includes a cursor even on page one.
    fn video_args(&self) -> Result<Value> {
        let (_, _, cursor) = v::video_options(&self.cursor);
        let mut args = view_parameters(
            self.range,
            self.video.then_some((v::sampling(true).0, self.resolution)),
        )?;
        if self.video {
            args["fps"] = json!(self.fps);
            if self.frames_only {
                args["modalities"] = json!([v::video_options("").0]);
            }
        }
        args["source_ref"] = json!(self.source_ref);
        if let Some(page) = cursor {
            args["cursor"] = json!(page);
        }
        Ok(args)
    }

    fn view(&self) -> v::Request<'_> {
        v::Request {
            frames_only: self.frames_only,
            source: &self.source_ref,
            cursor: &self.cursor,
            range: self.range,
            resolution: self.resolution,
            fps: match self.fps.as_str() {
                "1" => 10,
                "2" => 20,
                "4" => 40,
                "0.2" => 2,
                "0" if !self.video => 0,
                _ => u32::MAX,
            },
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    receipt: Option<(String, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sampling: Option<(u32, u32)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    frames_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    focus: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    overview: bool,
    piece: Piece,
    metadata: Option<Metadata>,
    ask: Span,
    pages: Vec<Page>,
    fingerprint: Option<String>,
    from: Option<String>,
}
impl Window {
    fn seal(&mut self, db: &Connection, key: &str) -> Result<()> {
        if self.receipt.is_some() {
            return Ok(());
        }
        let frames = self.pages.iter().map(|p| p.frames_ns.len()).sum();
        let body = serde_json::to_string(&self.pages)?;
        let stamp = hash(&(key, &body))?;
        db.execute(
            "INSERT OR IGNORE INTO watch_windows VALUES(?,?,?)",
            params![key, stamp, body],
        )?;
        ensure!(
            ledger::exists(
                db,
                "SELECT 1 FROM watch_windows WHERE source_key=? AND stamp=? AND body=?",
                params![key, stamp, body]
            )?,
            "封存观察回读失败"
        );
        self.receipt = Some((stamp, frames));
        self.pages.clear();
        Ok(())
    }
    fn expanded(&self, db: &Connection, key: &str) -> Result<Self> {
        let (stamp, frames) = self.receipt.as_ref().context("缺少封存页")?;
        ensure!(self.pages.is_empty(), "封存窗口仍有活动页");
        let body: String = db.query_one(
            "SELECT body FROM watch_windows WHERE source_key=? AND stamp=?",
            params![key, stamp],
            |r| r.get(0),
        )?;
        ensure!(hash(&(key, &body))? == *stamp, "封存页摘要异常");
        let mut w = self.clone();
        w.pages = serde_json::from_str(&body)?;
        ensure!(
            w.pages.iter().map(|p| p.frames_ns.len()).sum::<usize>() == *frames,
            "封存帧数错误"
        );
        Ok(w)
    }
    fn request(&self, cursor: &str, video: bool) -> Result<Request> {
        let m = &self.piece.media;
        ensure!(m.video(), "当前原生工具要求视频容器");
        let source_ref = {
            let meta = self
                .metadata
                .as_ref()
                .context("缺少 get_metadata 返回引用")?;
            meta.check(m)?;
            meta.source_ref.clone()
        };
        let (fps, resolution) = v::sampling(video);
        let resolution = if self.frames_only || self.focus.is_some() {
            v::hybrid_resolution(self.frames_only)
        } else {
            resolution
        };
        let (fps, resolution) = self.sampling.unwrap_or((fps, resolution));
        Ok(Request {
            frames_only: self.frames_only,
            source_ref,
            cursor: cursor.into(),
            range: self.ask,
            fps: if self.overview {
                "0.2".parse()?
            } else {
                fps.into()
            },
            resolution,
            video,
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
            (!m.silent
                || source.video()
                    && self.frames_only
                    && self.focus.is_none()
                    && span == source.bounds()
                    && m.path.starts_with(".tmp/watch-"))
                && (m.video() == source.video()
                    || (!source.video() && m.video() && m.path.ends_with("/radio.mp4")))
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
    fn check_page(
        &self,
        source: &Media,
        p: &Page,
        cursor: &str,
        seen: &[Vec<u8>],
        count: usize,
        legacy: bool,
    ) -> Result<()> {
        ensure!(seen.is_empty() || !cursor.is_empty(), "末页之后禁止追加");
        let expected = if legacy && !source.video() {
            ensure!(
                !self.piece.media.video() && self.metadata.is_none(),
                "旧电台来源异常"
            );
            Request {
                frames_only: false,
                source_ref: self.piece.media.digest.clone(),
                cursor: cursor.into(),
                range: self.ask,
                fps: 0.into(),
                resolution: 0,
                video: false,
            }
        } else {
            self.request(cursor, source.video())?
        };
        ensure!(
            v::page(
                expected.view(),
                p.request.view(),
                self.piece.media.duration,
                seen,
                p.next_cursor.as_bytes(),
                p.audio_ns.len(),
                p.frames_ns.len()
            ) && (p.next_cursor.is_empty()
                || (legacy || self.piece.media.video()) && detail(&p.next_cursor))
                && detail(&p.context)
                && (p.audio_ns.is_empty() || detail(&p.sound))
                && if legacy {
                    p.frames_ns.is_empty() || detail(&p.picture)
                } else {
                    v::picture(
                        source.video(),
                        p.frames_ns.len(),
                        &p.picture,
                        detail(&p.picture),
                    )
                },
            "页缺失、重复、引用变化或音画依据不足"
        );
        let (lo, hi) = self.ask;
        ensure!(
            legacy || !p.audio_ns.is_empty() || p.sound.is_empty(),
            "无音频页不得登记声音"
        );
        if self.focus.is_some() && source.video() {
            let fps = self.sampling.map_or(1, |s| s.0);
            ensure!(matches!(fps, 1 | 2 | 4), "精看采样参数异常");
            let tick = 1_000_000_000 / i64::from(fps);
            for (i, &t) in p.frames_ns.iter().enumerate() {
                let expected = i64::try_from(count + i)?
                    .checked_mul(tick)
                    .and_then(|offset| lo.checked_add(offset))
                    .context("采样序号溢出")?;
                ensure!(
                    t.abs_diff(expected) <= 1_000_000,
                    "精看采样缺帧、重复或顺序异常"
                );
            }
            if p.next_cursor.is_empty() {
                ensure!(
                    count + p.frames_ns.len() == usize::try_from((hi - lo - 1) / tick + 1)?,
                    "精看实际帧数不足"
                );
            }
        }
        ensure!(
            p.frames_ns.iter().all(|f| (lo..hi).contains(f))
                && p.audio_ns
                    .iter()
                    .chain(&p.reviewed_ns)
                    .all(|&(a, b)| lo <= a && a < b && b <= hi),
            "页时码越界"
        );
        if self.frames_only {
            let local: Vec<_> = p.frames_ns.iter().map(|t| t - lo).collect();
            ensure!(
                self.overview
                    && self.focus.is_none()
                    && p.sound.is_empty()
                    && p.reviewed_ns.is_empty()
                    && v::grid_page(count, &local, hi - lo, p.next_cursor.is_empty()),
                "纯画面概览有缺帧、重复帧、虚报审听或错误的结束游标"
            );
        }
        if self.focus.is_some() {
            ensure!(
                !self.frames_only
                    && !self.overview
                    && !self.piece.media.silent
                    && p.reviewed_ns == p.audio_ns
                    && p.audio_ns.iter().all(|&(_, b)| source
                        .short_audio_end
                        .is_none_or(|end| b <= end - self.piece.span.0))
                    && (!p.audio_ns.is_empty() || p.sound.is_empty()),
                "精看必须按本页实听区间登记"
            );
        }
        Ok(())
    }
    fn cursor_bytes(&self) -> Vec<Vec<u8>> {
        self.pages
            .iter()
            .map(|x| x.next_cursor.as_bytes().to_vec())
            .collect()
    }
    fn append(&mut self, source: &Media, p: Page) -> Result<Option<Span>> {
        let seen = self.cursor_bytes();
        self.check_page(
            source,
            &p,
            self.pages.last().map_or("", |x| &x.next_cursor),
            &seen,
            self.pages.iter().map(|x| x.frames_ns.len()).sum(),
            false,
        )?;
        let terminal = p.next_cursor.is_empty();
        self.pages.push(p);
        if terminal {
            self.replay(source)
        } else {
            Ok(None)
        }
    }
    fn replay(&self, source: &Media) -> Result<Option<Span>> {
        self.replay_pages(source, false)
    }
    fn replay_pages(&self, source: &Media, legacy: bool) -> Result<Option<Span>> {
        let projected = self.projected(source)?;
        let mut seen = std::collections::HashSet::new();
        let mut cursor = "";
        let mut audio = vec![];
        let mut reviewed = vec![];
        let mut frames = vec![];
        let (lo, hi) = self.ask;
        for p in &self.pages {
            ensure!(seen.is_empty() || !cursor.is_empty(), "末页之后禁止追加");
            ensure!(
                seen.len() < 4096 && seen.insert(p.next_cursor.as_str()),
                "游标重复或超限"
            );
            self.check_page(source, p, cursor, &[], frames.len(), legacy)?;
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
        }
        if self.pages.is_empty() || !cursor.is_empty() {
            return Ok(None);
        }
        frames.sort_unstable();
        audio.sort_unstable();
        reviewed.sort_unstable();
        ensure!(
            !source.video()
                || if self.overview {
                    v::overview_grid(&frames, hi - lo)
                } else {
                    v::sampled(&frames, hi - lo)
                },
            "画面采样缺口过大，缩窗补看"
        );
        if self.frames_only {
            return Ok(Some(projected));
        }
        let (a, b) = self.piece.span;
        let actual = if let Some(end) = source.short_audio_end.filter(|&end| end < projected.1) {
            ensure!(source.video(), "仅视频原片允许无声片尾");
            // close_short_audio checks the union of reviewed modalities separately
            // from audio. Only the sampled picture covers the trackless suffix.
            if self.focus.is_some() {
                reviewed.push(((end - projected.0).max(0), hi - lo));
            }
            v::close_short_audio(
                (a, b.min(source.duration)),
                self.ask,
                source.duration,
                end,
                cursor.is_empty(),
                frames.len(),
                (&audio, &reviewed),
            )
        } else {
            v::close(
                (a, b.min(source.duration)),
                self.ask,
                source.duration,
                cursor.is_empty(),
                source.video(),
                frames.len(),
                (&audio, &reviewed),
            )
        }
        .context("末页音画或审阅范围不完整")?;
        Ok(Some(actual))
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Reading {
    digest: String,
    segments: usize,
    summary: String,
}
struct TranscriptInput {
    path: String,
    digest: String,
    segments: usize,
    key: String,
    complete: bool,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Hybrid {
    required: Vec<Span>,
    // Resolved from the source-bound mapping at acceptance, never supplied by the caller.
    transcript_key: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    fine: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sound: Option<watchaudio::Report>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    triage: Option<Triage>,
    reading: Option<Reading>,
    focus: Vec<Window>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Triage {
    key: String,
    assessment: String,
    required: Vec<Span>,
}
#[derive(Serialize, Deserialize)]
struct Stamp {
    session: Option<String>,
    source: String,
    piece: String,
    at: i64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Task {
    schema: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    expired: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hybrid: Option<Hybrid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<Stamp>,
    source: Original,
    limits: Limits,
    active: Option<Window>,
    done: Vec<Window>,
    retired: Vec<Window>,
    issues: Vec<String>,
    blocked: Option<String>,
    version: i64,
}
// Read-only decoder for sealed releases. It is deliberately separate from
// Task deserialization used by record, recover, catalog and select.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyLimits {
    bytes: u64,
    piece_ns: i64,
    window_ns: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyTask {
    source: Original,
    limits: LegacyLimits,
    active: Option<Window>,
    done: Vec<Window>,
    retired: Vec<Window>,
    issues: Vec<String>,
    blocked: Option<String>,
    version: i64,
}
impl LegacyTask {
    fn decode(body: &str) -> Result<Task> {
        let old: Self = serde_json::from_str(body)?;
        ensure!(
            old.limits.bytes > 0
                && old.limits.piece_ns > 0
                && old.limits.window_ns > 0
                && !old.source.media.silent
                && old.source.media.short_audio_end.is_none()
                && old
                    .done
                    .iter()
                    .chain(&old.active)
                    .chain(&old.retired)
                    .all(|w| w.receipt.is_none()
                        && w.sampling.is_none()
                        && !w.frames_only
                        && !w.overview
                        && w.focus.is_none()
                        && !w.piece.media.silent
                        && w.piece.media.short_audio_end.is_none()
                        && w.piece.media.video() == old.source.media.video()),
            "旧观看格式不符"
        );
        Ok(Task {
            schema: 0,
            hybrid: None,
            active: old.active,
            done: old.done,
            retired: old.retired,
            issues: old.issues,
            blocked: old.blocked,
            version: old.version,
            ..Task::new(old.source)
        })
    }
}
impl Task {
    fn known_reference(&self, piece: &Piece) -> Option<Metadata> {
        self.done
            .iter()
            .chain(&self.retired)
            .rev()
            .chain(self.hybrid.iter().flat_map(|h| h.focus.iter().rev()))
            .filter(|w| {
                w.from.is_none()
                    && w.piece.span == piece.span
                    && w.piece.media.digest == piece.media.digest
                    && w.piece.media.silent == piece.media.silent
            })
            .filter_map(|w| w.metadata.as_ref())
            .find(|meta| {
                !self.expired.contains(&meta.source_ref) && meta.check(&piece.media).is_ok()
            })
            .cloned()
    }
    fn v2(&self) -> bool {
        self.hybrid.is_some()
    }
    fn verify_sound(&self, db: &Connection) -> Result<()> {
        if let Some(h) = &self.hybrid {
            ensure!(
                h.reading.is_some() == h.sound.is_some()
                    && h.reading.is_some() == h.transcript_key.is_some(),
                "缺少声音分析或全文版本"
            );
            if let Some(report) = &h.sound {
                report.verify(db, &self.source.media)?
            }
        }
        Ok(())
    }
    fn identities(&self, root: &Path) -> Result<Stamp> {
        let id = |m: &Media| ledger::identity(&ledger::safe(root, &m.path)?);
        Ok(Stamp {
            session: session(),
            source: id(&self.source.media)?,
            piece: self
                .active
                .as_ref()
                .map(|w| id(&w.piece.media))
                .transpose()?
                .unwrap_or_default(),
            at: ledger::now(),
        })
    }
    fn matches_stamp(&self, root: &Path) -> bool {
        self.stamp.as_ref().is_some_and(|s| {
            self.identities(root)
                .is_ok_and(|i| i.source == s.source && i.piece == s.piece)
        })
    }
    fn verify_files(&mut self, root: &Path, checked: &str) -> Result<()> {
        let before = self.identities(root)?;
        if before.source != checked {
            self.source.media.verify(root)?;
        }
        if let Some(w) = &self.active
            && w.piece.media != self.source.media
        {
            w.piece.media.verify(root)?;
        }
        self.stamp = Some(before);
        ensure!(self.matches_stamp(root), "核验期间文件身份变化");
        Ok(())
    }
    fn validate(&self, db: &Connection, key: &str) -> Result<()> {
        self.validate_history(db, key)?;
        if let Some(w) = &self.active {
            ensure!(
                w.receipt.is_none() && w.replay(&self.source.media)?.is_none(),
                "活动窗口已结束"
            );
        }
        Ok(())
    }
    fn validate_history(&self, db: &Connection, key: &str) -> Result<()> {
        ensure!(
            self.active.as_ref().is_none_or(|w| w.receipt.is_none()),
            "活动窗口已有封存记录"
        );
        let m = &self.source.media;
        for w in &self.done {
            ensure!(
                w.focus.is_none()
                    && w.frames_only == self.hybrid.is_some()
                    && w.expanded(db, key)?.replay(m)?.is_some(),
                "历史概览有缺页或覆盖标准不符"
            );
        }
        if let Some(h) = &self.hybrid {
            ensure!(m.video() || self.done.is_empty(), "电台不能计入画面覆盖");
            ensure!(
                self.done
                    .iter()
                    .chain(&self.active)
                    .all(|w| w.piece.media.silent == w.frames_only
                        && (m.video() || w.focus.is_some())),
                "概览证据模式不符"
            );
            for w in &h.focus {
                ensure!(
                    w.focus.as_deref().is_some_and(detail)
                        && w.expanded(db, key)?.replay(m)?.is_some(),
                    "精看有缺页"
                );
            }
        }
        self.gaps()?;
        Ok(())
    }
    fn read_all(&mut self, job: Job, reading: Reading) -> Result<()> {
        let m = &self.source.media;
        ensure!(
            self.v2()
                && self.version == 0
                && self.hybrid.as_ref().is_none_or(|h| h.reading.is_none()),
            "仅可为未建库混合任务登记首次全文理解"
        );
        let (raw, input) = self.verified_text(job, &reading)?;
        let sound = watchaudio::analyze(job, m, &raw)?;
        let h = self.hybrid.as_mut().context("缺少混合任务")?;
        h.sound = Some(sound);
        h.transcript_key = Some(input.key);
        h.reading = Some(reading);
        Ok(())
    }
    fn transcript(&self, job: Job) -> Result<TranscriptInput> {
        let pinned = self
            .hybrid
            .as_ref()
            .and_then(|h| h.transcript_key.as_deref());
        ensure!(
            self.hybrid.as_ref().is_some_and(|h| h.reading.is_some()) == pinned.is_some(),
            "全文版本缺失"
        );
        job.db.query_one(
          "SELECT path,digest,segments,cache_key,complete FROM transcripts
           WHERE member_id=?1 AND live_id=?2 AND complete=1 AND cache_key=COALESCE(?4,
              (SELECT cache_key FROM watch_transcripts WHERE member_id=?1 AND live_id=?2 AND source_digest=?3))",
          params![job.member,job.live,self.source.media.digest,pinned],|r|Ok(TranscriptInput{
              path:r.get(0)?,digest:r.get(1)?,segments:r.get(2)?,key:r.get(3)?,complete:r.get(4)?
          })).context("缺少同原片对应版本的完整转录")
    }
    fn verified_text(&self, job: Job, reading: &Reading) -> Result<(String, TranscriptInput)> {
        let m = &self.source.media;
        let input = self.transcript(job)?;
        let path = &input.path;
        ensure!(
            path.starts_with(".tmp/") && path.ends_with(".jsonl"),
            "转录路径异常"
        );
        let file = ledger::safe(job.root, path)?;
        let before = ledger::identity(&file)?;
        let raw = fs::read_to_string(&file)?;
        ensure!(
            v::text_ready(
                m.video() || self.v2(),
                input.complete,
                input.segments,
                reading.segments,
                reading.digest == input.digest
                    && integrity::hash(raw.as_bytes()) == input.digest
                    && raw.lines().count() == input.segments
                    && ledger::identity(&file)? == before,
                detail(&reading.summary)
            ),
            "全文转录未完成、摘要不符或缺少通读依据"
        );
        Ok((raw, input))
    }
    fn begin_focus(
        &mut self,
        root: &Path,
        range: Span,
        reason: String,
        detail_level: Option<String>,
    ) -> Result<Option<tempfile::TempDir>> {
        self.evidence()?;
        let m = &self.source.media;
        ensure!(
            self.hybrid.is_some()
                && detail(&reason)
                && v::relative(m.bounds(), range).is_some()
                && range.1 - range.0 <= 600_000_000_000,
            "精看须提供原片区间、上下文及原因，长段分窗"
        );
        let sampling = match detail_level.as_deref() {
            None => None,
            Some("motion") if m.video() && range.1 - range.0 <= 300_000_000_000 => Some((2, 360)),
            Some("detail") if m.video() && range.1 - range.0 <= 60_000_000_000 => Some((4, 480)),
            _ => bail!("精看规格与素材或范围不符"),
        };
        let original = self
            .done
            .iter()
            .find(|w| w.piece.media == *m && w.from.is_none());
        let (piece, metadata, ask, tmp) = if let Some(w) = original {
            (w.piece.clone(), w.metadata.clone(), range, None)
        } else {
            let (piece, tmp) = watch_media::prepare(root, m, range.0, range.1, None)?;
            let len = piece.span.1 - piece.span.0;
            let meta = self.known_reference(&piece);
            (piece, meta, (0, len), tmp)
        };
        let w = Window {
            receipt: None,
            sampling,
            frames_only: false,
            overview: false,
            focus: Some(reason),
            piece,
            metadata,
            ask,
            pages: vec![],
            fingerprint: None,
            from: None,
        };
        w.projected(m)?;
        self.active = Some(w);
        Ok(tmp)
    }
    fn check_focus(&self, book: &Book) -> Result<()> {
        if let Some(h) = &self.hybrid {
            let n = book.focus_count.context("缺少精看记录数")?;
            let evidence = h.focus.get(..n).context("精看记录缺失")?;
            ensure!(
                book.focus_hash.as_ref() == Some(&hash(&evidence)?),
                "精看记录与本版不符"
            );
            let m = &self.source.media;
            let mut ranges = evidence
                .iter()
                .map(|w| w.projected(m))
                .collect::<Result<Vec<_>>>()?;
            ranges.sort_unstable();
            let mut spans = Vec::new();
            for range in ranges {
                if let Some(last) = spans.last_mut()
                    && let Some(union) = v::merge(*last, range)
                {
                    *last = union;
                } else {
                    spans.push(range);
                }
            }
            let bounds = m.bounds();
            let contextual = |part| {
                spans.iter().any(|&span| {
                    v::relative(bounds, part)
                        .zip(v::relative(bounds, span))
                        .is_some_and(|(p, s)| {
                            let d = bounds.1 - bounds.0;
                            v::contextual(p, s, d)
                                && s.0 <= (p.0 - CONTEXT_NS).max(0)
                                && s.1 >= p.1.saturating_add(CONTEXT_NS).min(d)
                        })
                })
            };
            {
                let sound = h.sound.as_ref().context("缺少声音特征")?;
                let triage = h.triage.as_ref().context("尚未核对声音提示及转录疑点")?;
                ensure!(
                    triage.key == hash(sound)?
                        && detail(&triage.assessment)
                        && sound
                            .required
                            .iter()
                            .chain(&triage.required)
                            .chain(&h.required)
                            .all(|&span| contextual(span)),
                    "仍有待精审的疑点，须补齐上下文"
                );
            }
            for c in &book.choices {
                ensure!(
                    c.parts_ns.iter().all(|&part| contextual(part)),
                    "候选 {} 缺少含上下文的原片精审",
                    c.id
                );
            }
        }
        Ok(())
    }
    fn new(source: Original) -> Self {
        let limits = Limits::default();
        Self {
            expired: vec![],
            hybrid: Some(Hybrid::default()),
            schema: SCHEMA,
            stamp: None,
            source,
            limits,
            active: None,
            done: vec![],
            retired: vec![],
            issues: vec![],
            blocked: None,
            version: 0,
        }
    }
    fn relative_reviews(&self) -> Result<Vec<Span>> {
        let m = &self.source.media;
        let mut actual = self
            .done
            .iter()
            .map(|w| {
                let span = w.projected(m)?;
                v::relative(m.bounds(), span).context("审阅窗口超出有效轨道")
            })
            .collect::<Result<Vec<_>>>()?;
        actual.sort_unstable();
        Ok(actual)
    }
    fn gaps(&self) -> Result<Vec<Span>> {
        if self.v2() && !self.source.media.video() {
            return Ok(vec![]);
        }
        let bounds = self.source.media.bounds();
        v::gaps(&self.relative_reviews()?, bounds.1 - bounds.0)
            .context("原片覆盖记录损坏")?
            .into_iter()
            .map(|gap| v::project(bounds, gap, bounds.1).context("原片缺口投影失败"))
            .collect()
    }
    fn evidence(&self) -> Result<String> {
        if self.schema == 0 {
            let m = &self.source.media;
            let mut reviewed = self
                .done
                .iter()
                .map(|w| w.replay_pages(m, true)?.context("旧观看窗口缺页"))
                .collect::<Result<Vec<_>>>()?;
            reviewed.sort_unstable();
            ensure!(
                v::covered(
                    &reviewed,
                    m.duration,
                    self.active.is_some(),
                    self.blocked.is_some()
                ),
                "旧观看记录不完整"
            );
            return hash(&(&self.source, &self.done));
        }
        if let Some(h) = &self.hybrid {
            ensure!(
                self.active.is_none()
                    && self.blocked.is_none()
                    && self.gaps()?.is_empty()
                    && self
                        .done
                        .iter()
                        .all(|w| w.frames_only && w.piece.media.silent)
                    && h.reading.is_some()
                    && h.sound.is_some(),
                "混合观察未完成"
            );
            return hash(&(
                "hybrid-v2",
                &self.source,
                &self.done,
                &h.reading,
                &h.transcript_key,
                &h.sound,
                &h.triage,
                &h.required,
            ));
        }
        let bounds = self.source.media.bounds();
        ensure!(
            v::covered(
                &self.relative_reviews()?,
                bounds.1 - bounds.0,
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
    fn prepare(&mut self, root: &Path, checked: &str) -> Result<(Option<tempfile::TempDir>, bool)> {
        if self.hybrid.as_ref().is_some_and(|h| h.reading.is_none()) {
            return Ok((None, false));
        }
        if let Some(w) = &self.active {
            ensure!(
                w.focus.is_some() || w.frames_only == self.hybrid.is_some(),
                "活动窗口模式不符"
            );
            return Ok((None, false));
        }
        let Some(&(edge, end)) = self.gaps()?.first() else {
            return Ok((None, false));
        };
        let m = &self.source.media;
        let prior = self
            .done
            .last()
            .filter(|w| {
                w.from.is_none()
                    && (!self.limits.whole_proxy
                        || (w.piece.media.path.starts_with(".tmp/watch-")
                            && w.piece.span == m.bounds()
                            && w.piece.media.path.ends_with("/view.mp4")))
                    && w.piece.span.0 <= edge
                    && w.piece.span.1 > edge
                    && self
                        .limits
                        .fallback_ns
                        .is_none_or(|cap| w.piece.span.1 - w.piece.span.0 <= cap)
                    && w.piece.media.video()
                    && w.metadata
                        .as_ref()
                        .is_none_or(|meta| !self.expired.contains(&meta.source_ref))
            })
            .and_then(|w| {
                let id = if w.piece.media == *m {
                    checked.to_owned()
                } else {
                    w.piece.media.verified_identity(root).ok()?
                };
                Some((w, id))
            });
        let (piece, metadata, guard) = if let Some((w, _)) = &prior {
            (w.piece.clone(), w.metadata.clone(), None)
        } else if self.v2() {
            let (piece, guard) =
                watch_media::silent_video(root, m, self.hybrid.as_ref().is_some_and(|h| h.fine))?;
            (piece, None, guard)
        } else if self.limits.whole_proxy {
            let (piece, guard) = watch_media::whole_video(root, m)?;
            (piece, None, guard)
        } else {
            let (piece, guard) = watch_media::prepare(root, m, edge, end, self.limits.fallback_ns)?;
            if self
                .limits
                .fallback_ns
                .is_some_and(|cap| piece.span.1 < end && piece.span.1 - edge < cap)
            {
                self.limits.fallback_ns = Some(piece.span.1 - edge);
            }
            (piece, None, guard)
        };
        let metadata = metadata.or_else(|| self.known_reference(&piece));
        let offset = piece.span.0;
        let ask = v::window(
            edge - offset,
            end.min(piece.span.1) - offset,
            self.limits.window_ns,
        )
        .context("无可递进窗口")?;
        let w = Window {
            receipt: None,
            sampling: self.v2().then_some((
                1,
                if self.hybrid.as_ref().is_some_and(|h| h.fine) {
                    360
                } else {
                    224
                },
            )),
            frames_only: self.hybrid.is_some(),
            focus: None,
            overview: self.hybrid.is_some() || m.video() && ask.1 - ask.0 > 600_000_000_000,
            piece,
            metadata,
            ask,
            pages: vec![],
            fingerprint: None,
            from: None,
        };
        w.projected(m)?;
        self.active = Some(w);
        if let Some((_, id)) = &prior {
            let stamp = self.identities(root)?;
            ensure!(
                stamp.source == checked && stamp.piece == *id,
                "复用期间观看素材变化"
            );
            self.stamp = Some(stamp);
        }
        self.blocked = None;
        Ok((guard, prior.is_some()))
    }
    fn rebuild_piece(&mut self, root: &Path, checked: &str) -> Result<tempfile::TempDir> {
        let w = self.active.as_ref().context("缺少活动窗口")?;
        let source = &self.source.media;
        ensure!(
            w.piece.media != *source
                && w.piece.media.path.starts_with(".tmp/watch-")
                && ledger::identity(&ledger::safe(root, &source.path)?)? == checked,
            "原片或副本身份异常，停止恢复"
        );
        let (a, b) = w.piece.span;
        let (piece, tmp) = if w.piece.media.silent {
            watch_media::silent_video(root, source, self.hybrid.as_ref().is_some_and(|h| h.fine))?
        } else if self.limits.whole_proxy && w.focus.is_none() {
            watch_media::whole_video(root, source)?
        } else {
            watch_media::prepare(root, source, a, b, None)?
        };
        let mut prior = w.piece.media.clone();
        prior.path.clone_from(&piece.media.path);
        ensure!(piece.span == w.piece.span, "重建时轴改变，保留断点");
        if prior != piece.media {
            let mut reset = w.clone();
            reset.pages.clear();
            reset.metadata = None;
            reset.piece = piece;
            self.discard();
            self.active = Some(reset);
            self.issues
                .push("重建文件不同，原观察单独保留，从空游标重看".into());
        } else {
            self.active.as_mut().context("缺少活动窗口")?.piece = piece;
        }
        let current = self.identities(root)?;
        ensure!(current.source == checked, "重建期间原片改变");
        self.stamp = Some(current);
        tmp.context("重建副本缺少独立目录")
    }
    fn apply(&mut self, root: &Path, change: Change) -> Result<()> {
        ensure!(
            self.blocked.is_none() || matches!(change, Change::Resume),
            "先解除阻塞并明确恢复"
        );
        let m = &self.source.media;
        match change {
            Change::Mode { standard } => {
                ensure!(self.version == 0, "已有候选库须保留原标准");
                let hybrid = match standard.as_str() {
                    "hybrid-v2" => true,
                    "full" => false,
                    _ => bail!("未知理解模式"),
                };
                ensure!(
                    if hybrid {
                        !self.v2()
                    } else {
                        self.hybrid.is_some()
                    },
                    "已经是该标准"
                );
                self.discard();
                self.retired.append(&mut self.done);
                if let Some(mut h) = self.hybrid.take() {
                    self.retired.append(&mut h.focus);
                }
                self.hybrid = hybrid.then(Hybrid::default);
                self.limits = Limits::default();
            }
            Change::Sharper => {
                ensure!(
                    self.v2()
                        && m.video()
                        && self.version == 0
                        && !self.hybrid.as_ref().unwrap().fine,
                    "无法切换高清概览"
                );
                ensure!(
                    self.active.as_ref().is_none_or(|w| w.frames_only),
                    "先完成当前精审"
                );
                self.discard();
                self.retired.append(&mut self.done);
                let h = self.hybrid.as_mut().context("缺少混合任务")?;
                h.fine = true;
                h.triage = None;
            }
            Change::Triage(t) => {
                self.evidence()?;
                ensure!(
                    self.version == 0
                        && self.v2()
                        && detail(&t.assessment)
                        && t.required
                            .iter()
                            .all(|&s| v::relative(m.bounds(), s).is_some()),
                    "疑点研判或原片区间无效"
                );
                let h = self.hybrid.as_mut().context("缺少混合任务")?;
                ensure!(
                    hash(h.sound.as_ref().context("缺少声音特征")?)? == t.key,
                    "声音特征版本不符"
                );
                h.required.extend(&t.required);
                h.required.sort_unstable();
                h.required.dedup();
                h.triage = Some(t);
            }
            Change::Overview => {
                let w = self.active.as_ref().context("缺少待审视频")?;
                ensure!(
                    m.video()
                        && self.done.is_empty()
                        && w.piece.span == m.bounds()
                        && w.metadata.is_some()
                        && !w.overview
                        && m.duration <= v::native_window_ns(),
                    "仅可在同一完整视频的初次观看中切换整场概览"
                );
                let mut reset = w.clone();
                reset.overview = true;
                reset.ask = m.bounds();
                reset.pages.clear();
                self.discard();
                self.active = Some(reset);
                self.limits.window_ns = v::native_window_ns();
            }
            Change::Limits { window_ns } => {
                ensure!(
                    (1..=self.limits.window_ns).contains(&window_ns),
                    "仅可按实际工具限制收紧时间窗口"
                );
                if let Some(w) = self.active.as_ref()
                    && w.ask.1 - w.ask.0 > window_ns
                {
                    let mut reset = w.clone();
                    reset.ask = v::window(w.ask.0, w.ask.1, window_ns).context("缩窗范围异常")?;
                    reset.pages.clear();
                    self.discard();
                    self.active = Some(reset);
                }
                self.limits.window_ns = window_ns;
            }
            Change::Metadata(meta) => {
                ensure!(!self.expired.contains(&meta.source_ref), "拒绝已过期引用");
                let w = self.active.as_mut().context("缺少观看请求")?;
                ensure!(
                    w.pages.is_empty() && w.metadata.is_none(),
                    "禁止覆盖活动引用"
                );
                meta.check(&w.piece.media)?;
                w.metadata = Some(meta);
            }
            Change::Page(p) => {
                let w = self.active.as_mut().context("缺少待审窗口")?;
                if let Some(span) = w.append(m, p)? {
                    if w.focus.is_some() {
                        let finished = self.active.take().context("缺少精看请求")?;
                        self.hybrid
                            .as_mut()
                            .context("精看只适用于混合流程")?
                            .focus
                            .push(finished);
                        return Ok(());
                    }
                    ensure!(
                        self.gaps()?
                            .iter()
                            .any(|&(a, b)| a <= span.0 && v::advances(span, span.0, b)),
                        "本窗口未推进原片覆盖"
                    );
                    let key = if self.hybrid.is_none() {
                        watch_media::fingerprint(root, m, span).ok()
                    } else {
                        None
                    };
                    let mut finished = self.active.take().context("缺少窗口")?;
                    finished.fingerprint = key;
                    self.done.push(finished);
                }
            }
            Change::Gap {
                range,
                reason,
                scope,
            } => {
                v::relative(m.bounds(), range).context("缺口范围无效")?;
                ensure!(detail(&reason), "缺少补看原因");
                let focus = match scope.as_str() {
                    "focus" if self.v2() => true,
                    "overview" if self.v2() && m.video() => false,
                    "full" if !self.v2() => false,
                    _ => bail!("缺口须指定本模式对应的观察类型"),
                };
                let retire_active = if let Some(w) = &self.active {
                    w.focus.is_some() == focus && v::intersects(w.projected(m)?, range, m.duration)
                } else {
                    false
                };
                let windows = if focus {
                    let h = self.hybrid.as_mut().context("缺少混合任务")?;
                    h.required.push(range);
                    &mut h.focus
                } else {
                    &mut self.done
                };
                let mut keep = vec![];
                for w in windows.drain(..) {
                    let span = w.projected(m)?;
                    if v::intersects(span, range, m.duration) {
                        self.retired.push(w)
                    } else {
                        keep.push(w)
                    }
                }
                *windows = keep;
                if retire_active {
                    self.discard()
                }
                self.issues.push(format!("{scope} {range:?} {reason}"));
            }
            Change::Failure { kind, reason } => {
                ensure!(detail(&reason), "缺少阻塞说明");
                self.issues.push(format!("{kind}: {reason}"));
                self.blocked = Some(reason);
                if matches!(kind.as_str(), "window_limit" | "file_limit")
                    && self.active.as_ref().is_some_and(|w| w.focus.is_some())
                {
                    // A smaller original excerpt needs its own reference and cursor.
                    self.discard();
                    self.blocked = None;
                    return Ok(());
                }
                match kind.as_str() {
                    "file_limit" => {
                        if self.v2() {
                            return Ok(());
                        }
                        let piece = &self.active.as_ref().context("缺少被拒收的文件")?.piece;
                        if m.video() && self.limits.fallback_ns.is_none() {
                            if self.limits.whole_proxy {
                                return Ok(());
                            }
                            ensure!(
                                piece.media == *m && piece.span == m.bounds(),
                                "仅完整原片超限可切换整场观看副本"
                            );
                            self.limits.whole_proxy = true;
                            self.discard();
                            self.blocked = None;
                            return Ok(());
                        }
                        let Some(cap) =
                            v::rejected_span(piece.span.1 - piece.span.0, piece.media.bytes)
                        else {
                            return Ok(());
                        };
                        self.limits.fallback_ns = Some(cap);
                        self.discard();
                        self.blocked = None;
                    }
                    "window_limit" | "expired" | "missing_page" => {
                        let w = self.active.as_ref().context("缺少观看请求")?;
                        let mut reset = w.clone();
                        if kind == "window_limit" {
                            let Some(cap) = v::smaller(w.ask.1 - w.ask.0) else {
                                return Ok(());
                            };
                            self.limits.window_ns = cap;
                            reset.ask = v::window(w.ask.0, w.ask.1, cap).context("无法继续缩窗")?;
                        } else if kind == "expired" {
                            if let Some(meta) = &w.metadata {
                                self.expired.push(meta.source_ref.clone());
                            }
                            reset.metadata = None
                        }
                        reset.pages.clear();
                        self.discard();
                        self.active = Some(reset);
                        self.blocked = None;
                    }
                    "permission" | "unavailable" | "read_error" | "missing_media" => {}
                    _ => bail!("未知错误类别"),
                }
                return Ok(());
            }
            Change::Resume => {}
        }
        self.blocked = None;
        Ok(())
    }
    fn output(&self, root: &Path) -> Result<Value> {
        let gaps = self.gaps()?;
        let m = &self.source.media;
        let mut data = json!({"uncovered_ns":gaps,"completed_windows":self.done.len(),"limits":self.limits,
            "duration_ns":m.duration,"review_bounds_ns":m.bounds(),"video":m.video(),"blocked":self.blocked,"version":self.version,
            "next":if self.blocked.is_some(){"resolve_block"}else if !gaps.is_empty(){"next"}else{"catalog"}});
        data["standard"] = json!(if self.v2() { "hybrid-v2" } else { "full" });
        if let Some(h) = &self.hybrid {
            data["transcript"] = json!(h.reading);
            data["transcript_complete"] = json!(h.reading.is_some());
            data["overview_audio_ns"] = json!([]);
            data["overview_frames"] = json!(
                self.done
                    .iter()
                    .chain(&self.active)
                    .filter(|w| w.frames_only)
                    .map(|w| w.receipt.as_ref().map_or_else(
                        || w.pages.iter().map(|p| p.frames_ns.len()).sum::<usize>(),
                        |r| r.1
                    ))
                    .sum::<usize>()
            );
            data["frames_complete"] = json!(m.video().then_some(gaps.is_empty()));
            {
                data["context_ns"] = json!(CONTEXT_NS);
                data["required_focus_ns"] = json!(h.required);
                data["sound_complete"] = json!(h.sound.is_some());
                data["signals"] = if let Some(s) = &h.sound {
                    json!({"key":hash(s)?,"coverage_ns":s.coverage,"bins":s.bins,"hints":s.hints.len(),"required":s.required,"triage":h.triage})
                } else {
                    Value::Null
                };
                data["visual_applicable"] = json!(m.video());
                data["pending_verification"] = json!(
                    self.version == 0
                        || self.active.is_some()
                        || self.blocked.is_some()
                        || h.triage.is_none()
                        || !gaps.is_empty()
                );
            }
            data["focus_audio_ns"] = json!(
                h.focus
                    .iter()
                    .map(|w| w.projected(m))
                    .collect::<Result<Vec<_>>>()?
                    .into_iter()
                    .filter_map(|(a, b)| {
                        let end = b.min(m.short_audio_end.unwrap_or(m.duration));
                        (a < end).then_some((a, end))
                    })
                    .collect::<Vec<_>>()
            );
            data["focus_ns"] = json!(
                h.focus
                    .iter()
                    .map(|w| w.projected(m))
                    .collect::<Result<Vec<_>>>()?
            );
            if h.reading.is_none() && self.blocked.is_none() {
                data["next"] = json!("read_transcript");
                return Ok(data);
            }
        }
        if let Some(end) = m.short_audio_end {
            data["audio_end_ns"] = json!(end);
            data["picture_only_tail_ns"] = json!([end, m.duration]);
        }
        if self.blocked.is_some() {
            data["status"] = json!("blocked");
        }
        if let Some(w) = &self.active {
            if !v::expose(
                self.blocked.is_some(),
                self.blocked.is_none() && self.matches_stamp(root),
            ) {
                data["status"] = json!("blocked");
                data["next"] = json!("resolve_block");
                if self.blocked.is_none() {
                    data["blocked"] = json!("活动分片缺失或内容已改变，核实原片后使用 resume");
                }
                return Ok(data);
            }
            data["original_ns"] = json!(w.projected(m)?);
            data["pages"] = json!(w.pages.len());
            data["frames"] = json!(w.pages.iter().map(|p| p.frames_ns.len()).sum::<usize>());
            data["focus"] = json!(w.focus);
            data["auto_continue"] = json!(true);
            data["last_frame_ns"] = json!(w.pages.iter().rev().find_map(|p| p.frames_ns.last()));
            data["piece"] = json!(w.piece);
            data["path"] = json!(ledger::safe(root, &w.piece.media.path)?);
            if self.blocked.is_none() {
                ensure!(w.piece.media.video(), "需要重建原生观看分片");
                if w.metadata.is_none() {
                    data["next"] = json!("get_metadata");
                    data["tool_args"] = json!({"path":data["path"]});
                } else {
                    let request =
                        w.request(w.pages.last().map_or("", |p| &p.next_cursor), m.video())?;
                    data["tool_args"] = request.video_args()?;
                    data["request"] = json!(request);
                    data["start_seconds"] = json!(watch_media::seconds(w.ask.0));
                    data["end_seconds"] = json!(watch_media::seconds(w.ask.1));
                    data["next"] = json!("video_view");
                }
            }
        } else if gaps.is_empty() && self.blocked.is_none() {
            if self.hybrid.is_some() && self.version == 0 {
                data["next"] = json!("review_candidates");
            }
            if !self.v2() || self.hybrid.as_ref().is_some_and(|h| h.triage.is_some()) {
                data["evidence"] = json!(self.evidence()?);
            } else {
                data["next"] = json!("review_signals");
            }
            if let Some((duration, low, high)) = v::selection_pace(m.bounds()) {
                data["selection_guidance"] = json!({
                    "duration_ns": duration,
                    "per_hour": [low, high],
                    "flexible": true
                });
            }
        }
        Ok(data)
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    Mode {
        standard: String,
    },
    Sharper,
    Triage(Triage),
    Overview,
    Limits {
        window_ns: i64,
    },
    Metadata(Metadata),
    Page(Page),
    Gap {
        range: Span,
        reason: String,
        scope: String,
    },
    Failure {
        kind: String,
        reason: String,
    },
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
struct Topic {
    parts_ns: Vec<Span>,
    summary: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Book {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    focus_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    focus_hash: Option<String>,
    evidence: String,
    reason: String,
    rules: Value,
    choices: Vec<Decision>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    timeline: Vec<Topic>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    #[serde(default)]
    continuation: Option<String>,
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
        for topic in &self.timeline {
            ensure!(
                detail(&topic.summary)
                    && !topic.parts_ns.is_empty()
                    && topic
                        .parts_ns
                        .iter()
                        .all(|&p| v::relative(source.media.bounds(), p).is_some())
                    && topic.parts_ns.windows(2).all(|p| p[0].1 <= p[1].0),
                "话题摘要为空或区间无效"
            );
        }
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
            ensure!(
                c.parts_ns
                    .iter()
                    .all(|&part| v::relative(source.media.bounds(), part).is_some()),
                "候选剪点超出有效轨道"
            );
            rows.push((c.id, c.parts_ns.as_slice(), c));
        }
        v::catalog(source.source(), source.media.duration, &rows)
            .context("候选标识、范围、时长无效或剪点重复")
    }
    fn show(&self, source: &Original, brief: bool) -> Result<Value> {
        let recommended: Vec<_> = self
            .choices
            .iter()
            .filter(|c| !c.reserve)
            .map(|c| c.id)
            .collect();
        let mut result = json!({"reason":self.reason,"rules":self.rules,"evidence":self.evidence,
            "timeline":self.timeline,"total":self.choices.len(),"recommended_ids":recommended,
            "recommended_count":recommended.len(),"reserve_count":self.choices.len()-recommended.len()});
        if brief {
            result["choices"] = Value::Array(self.choices.iter().map(|c|
                json!({"id":c.id,"summary":c.summary,"reserve":c.reserve,"parts_ns":c.parts_ns})
            ).collect());
            return Ok(result);
        }
        let mut choices = vec![];
        for (_, rank, (_, _, c), duration) in self.entries(source)? {
            let mut data = json!(c);
            data["rank"] = json!(rank);
            data["duration_ns"] = json!(duration);
            choices.push(data);
        }
        result["choices"] = Value::Array(choices);
        Ok(result)
    }
}

struct Record {
    key: String,
    generation: i64,
    prior: String,
    task: Task,
}
struct Anchor<'a> {
    key: &'a str,
    generation: i64,
    state: &'a str,
    marker: &'a str,
}
impl Anchor<'_> {
    fn write(&self, db: &Connection) -> Result<()> {
        let Self {
            key,
            generation,
            state,
            marker,
        } = *self;
        let (receipt, base, head) = if let Some((token, tail)) = marker.split_once(':') {
            let (n, h) = tail.split_once(':').context("增量头缺失")?;
            (token, n.parse::<i64>()?, h)
        } else {
            (marker, generation, state)
        };
        let seal = hash(&(key, base, generation, state, receipt, head))?;
        ensure!(
            db.execute(
                "INSERT OR REPLACE INTO watch_anchor VALUES(?,?,?,?,?,?,?)",
                params![key, base, generation, state, receipt, head, seal]
            )? == 1,
            "未写入独立断点头"
        );
        self.check(db, false)?;
        Ok(())
    }
    fn check(&self, db: &Connection, repair: bool) -> Result<String> {
        let Self {
            key,
            generation,
            state,
            marker,
        } = *self;
        let (base,g,s,r,h,seal):(i64,i64,String,String,String,String)=db.query_one(
            "SELECT base,generation,state_hash,receipt,head,seal FROM watch_anchor WHERE source_key=?",[key],
            |x|Ok((x.get(0)?,x.get(1)?,x.get(2)?,x.get(3)?,x.get(4)?,x.get(5)?)))?;
        ensure!(
            base > 0
                && base <= g
                && g - base <= 4096
                && g == generation
                && s == state
                && seal == hash(&(key, base, g, &s, &r, &h))?,
            "独立断点头异常，保留现场"
        );
        let expected = if base == g {
            ensure!(h == state, "基准断点不一致");
            r
        } else {
            format!("{r}:{base}:{h}")
        };
        if !repair {
            ensure!(expected == marker, "断点头不同步，使用 diagnose");
            if base == g {
                ensure!(
                    !ledger::exists(db, "SELECT 1 FROM watch_delta WHERE source_key=?", [key])?,
                    "有未归并增量，使用 diagnose"
                );
            }
        }
        Ok(expected)
    }
}
#[derive(Serialize, Deserialize)]
struct Tail {
    cursor: String,
    frames: usize,
    pages: usize,
    last: Option<i64>,
    at: i64,
}
impl Tail {
    fn base(w: &Window, at: i64) -> Self {
        Self {
            cursor: w
                .pages
                .last()
                .map(|p| p.next_cursor.clone())
                .unwrap_or_default(),
            frames: w.pages.iter().map(|p| p.frames_ns.len()).sum(),
            pages: w.pages.len(),
            last: w
                .pages
                .iter()
                .rev()
                .find_map(|p| p.frames_ns.last().copied()),
            at,
        }
    }
    fn advance(&mut self, p: &Page, at: i64) -> Result<()> {
        ensure!(
            self.pages < 4095 && !p.next_cursor.is_empty(),
            "须为末页预留位置，缩窗后重试"
        );
        self.frames = self
            .frames
            .checked_add(p.frames_ns.len())
            .context("帧数溢出")?;
        self.pages += 1;
        self.last = p.frames_ns.last().copied().or(self.last);
        self.cursor.clone_from(&p.next_cursor);
        self.at = at;
        Ok(())
    }
}
impl Record {
    fn tail(&self, job: Job) -> Result<Tail> {
        let w = self.task.active.as_ref().context("缺少活动窗口")?;
        let Some((_, marker)) = self.prior.split_once(':') else {
            return Ok(Tail::base(w, self.task.stamp.as_ref().map_or(0, |s| s.at)));
        };
        let (_, head) = marker.split_once(':').context("缺少续页头")?;
        let (parent, body): (String, String) = job.db.query_one(
            "SELECT prior,page FROM watch_delta WHERE source_key=? AND generation=? AND stamp=?",
            params![self.key, self.generation, head],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            hash(&(&self.key, self.generation, parent, &body))? == head,
            "续页摘要不符"
        );
        let (page, tail): (Page, Tail) = serde_json::from_str(&body)?;
        ensure!(
            page.next_cursor == tail.cursor && !tail.cursor.is_empty(),
            "续页头未衔接"
        );
        Ok(tail)
    }
    // The state is immutable between full checkpoints. Bind every appended
    // page to its parent, generation and receipt. A missing tail is fatal.
    fn hydrate(&mut self, job: Job, base: &str) -> Result<()> {
        Anchor {
            key: &self.key,
            generation: self.generation,
            state: base,
            marker: &self.prior,
        }
        .check(job.db, false)?;
        self.rebuild(job, base, false)
    }
    fn rebuild(&mut self, job: Job, base: &str, inspect: bool) -> Result<()> {
        let Some((token, tail)) = self.prior.split_once(':') else {
            return Ok(());
        };
        let (start, head) = tail.split_once(':').context("续页头损坏")?;
        let mut g = start.parse::<i64>()?;
        ensure!(
            g > 0 && g < self.generation && self.generation - g <= 4096,
            "续页代次异常"
        );
        let w = self.task.active.as_mut().context("续页窗口缺失")?;
        let mut expected = Tail::base(w, 0);
        let mut link = base.to_owned();
        let mut q=job.db.prepare_cached("SELECT generation,prior,page,stamp,cursor FROM watch_delta WHERE source_key=? ORDER BY generation")?;
        let mut rows = q.query([&self.key])?;
        while let Some(row) = rows.next()? {
            let (next, prior, body, stamp): (i64, String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            let (page, tail): (Page, Tail) = serde_json::from_str(&body)?;
            expected.advance(&page, tail.at)?;
            ensure!(
                row.get::<_, String>(4)? == page.next_cursor
                    && serde_json::to_string(&(&page, &expected))? == body,
                "续页累计值异常"
            );
            ensure!(
                v::delta(
                    g,
                    next,
                    prior == link,
                    hash(&(&self.key, next, &link, &body))? == stamp,
                    page.next_cursor.is_empty()
                ),
                "续页证据断链"
            );
            ensure!(next <= self.generation, "存在未登记的后续页");
            ensure!(
                next != self.generation || stamp == head,
                "末条增量与独立断点头不一致"
            );
            if inspect {
                ensure!(
                    w.append(&self.task.source.media, page)?.is_none(),
                    "增量包含末页"
                );
            } else {
                w.pages.push(page);
            }
            if let Some(s) = &mut self.task.stamp {
                s.at = tail.at
            }
            g = next;
            link = stamp;
        }
        ensure!(g == self.generation && link == head, "续页前缀不完整");
        self.prior = token.to_owned();
        Ok(())
    }
    fn register_piece(&self, job: Job, guard: &tempfile::TempDir) -> Result<()> {
        let m = &self
            .task
            .active
            .as_ref()
            .context("缺少活动窗口")?
            .piece
            .media;
        let file = ledger::safe(job.root, &m.path)?;
        ensure!(file.parent() == Some(guard.path()), "分片目录不符");
        own(job, &self.key, "piece", &m.path, &file, &m.digest)?;
        ensure!(self.task.matches_stamp(job.root), "副本登记期间身份改变");
        Ok(())
    }
    fn recover(
        job: Job,
        source: Original,
        checked: &str,
        apply: bool,
    ) -> Result<(Value, Option<tempfile::TempDir>)> {
        let key = current_key(job, &source)?;
        let (generation,marker,body,stamp):(i64,String,String,String)=job.db.query_one(
            "SELECT generation,last_input,state,state_hash FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND revision=?",
            params![job.member,job.live,key,source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        ensure!(
            integrity::hash(body.as_bytes()) == stamp,
            "基准状态损坏，禁止覆盖"
        );
        let task: Task = serde_json::from_str(&body)?;
        ensure!(
            task.schema == SCHEMA && task.source == source,
            "基准来源异常"
        );
        task.validate(job.db, &key)?;
        let anchor = Anchor {
            key: &key,
            generation,
            state: &stamp,
            marker: &marker,
        };
        let expected = anchor.check(job.db, true)?;
        let mismatch = match anchor.check(job.db, false) {
            Err(e) if e.is::<rusqlite::Error>() => return Err(e),
            Err(_) => true,
            Ok(_) => false,
        };
        let base = task.active.as_ref().map_or(0, |w| w.pages.len());
        let mut record = Self {
            key: key.clone(),
            generation,
            prior: expected,
            task,
        };
        let error = match record.rebuild(job, &stamp, true) {
            Err(e) if e.is::<rusqlite::Error>() => return Err(e),
            Err(e) => Some(format!("{e:#}")),
            Ok(()) => None,
        };
        let sound_error = record
            .task
            .verify_sound(job.db)
            .err()
            .map(|e| format!("{e:#}"));
        let kept = record.task.active.as_ref().map_or(0, |w| w.pages.len());
        let piece_error = record
            .task
            .verify_files(job.root, checked)
            .err()
            .map(|e| format!("{e:#}"));
        ensure!(
            ledger::identity(&ledger::safe(job.root, &source.media.path)?)? == checked,
            "诊断期间原片变化"
        );
        let mut data = json!({"source_key":key,"generation":generation,"head_mismatch":mismatch,
            "trusted_pages":kept,"trusted_delta":kept-base,"chain_error":error,"sound_error":sound_error,
            "piece_error":piece_error,
            "next":if mismatch || error.is_some() || sound_error.is_some() || piece_error.is_some(){"recover"}else{"status"}});
        if !apply || data["next"] == "status" {
            return Ok((data, None));
        }
        if sound_error.is_some() {
            let h = record.task.hybrid.as_ref().context("缺少混合任务")?;
            let (text, _) = record
                .task
                .verified_text(job, h.reading.as_ref().context("缺少全文依据")?)?;
            watchaudio::repair(
                job,
                &source.media,
                &text,
                h.sound.as_ref().context("缺少声音依据")?,
                &key,
                generation,
            )?;
        }
        let prepared = piece_error
            .is_some()
            .then(|| record.task.rebuild_piece(job.root, checked))
            .transpose()?;
        if let Some(guard) = &prepared {
            record.register_piece(job, guard)?;
        }
        let retained = record.task.active.as_ref().map_or(0, |w| w.pages.len());
        data["retained_pages"] = json!(retained);
        data["piece_rebuilt"] = json!(prepared.is_some());
        record.task.validate(job.db, &key)?;
        if sound_error.is_some() {
            record.task.verify_sound(job.db)?;
        }
        ensure!(
            ledger::identity(&ledger::safe(job.root, &source.media.path)?)? == checked
                && record.task.matches_stamp(job.root),
            "恢复期间原片或副本改变"
        );
        job.db.execute(
            "INSERT INTO watch_quarantine VALUES(?,?,'marker',?,?)",
            params![key, generation, marker, ledger::now()],
        )?;
        job.db.execute("INSERT INTO watch_quarantine SELECT source_key,generation,'delta',json_array(prior,page,stamp,cursor),? FROM watch_delta WHERE source_key=?",params![ledger::now(),key])?;
        record.task.issues.push(format!(
            "恢复代次 {generation}，可信前缀 {kept} 页，活动窗口保留 {retained} 页，原增量已隔离"
        ));
        record.save(job, "")?;
        data["generation"] = json!(record.generation);
        data["next"] = json!("status");
        Ok((data, prepared))
    }
    fn append_delta(
        &mut self,
        job: Job,
        input: &str,
        base: &str,
        p: &Page,
        tail: &mut Tail,
        base_cursors: &mut Option<Vec<Vec<u8>>>,
    ) -> Result<()> {
        let (g,last,stamp):(i64,String,String)=job.db.query_one("SELECT generation,last_input,state_hash FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND revision=?",
            params![job.member,job.live,self.key,self.task.source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        ensure!(
            g == self.generation && last == self.prior && stamp == base && !job.db.is_autocommit(),
            "续页基准已改变"
        );
        let (start, parent) = if let Some((_, tail)) = last.split_once(':') {
            let (n, p) = tail.split_once(':').context("续页头无效")?;
            (n.parse::<i64>()?, p)
        } else {
            (g, base)
        };
        let next = g.checked_add(1).context("续页代次溢出")?;
        let w = self.task.active.as_ref().context("缺少续页")?;
        // The checkpoint is immutable until save(). SQLite enforces uniqueness
        // among the deltas, and check_page excludes every checkpoint cursor.
        let seen = base_cursors.get_or_insert_with(|| w.cursor_bytes());
        w.check_page(
            &self.task.source.media,
            p,
            &tail.cursor,
            seen,
            tail.frames,
            false,
        )?;
        tail.advance(p, ledger::now())?;
        let body = serde_json::to_string(&(p, &tail))?;
        let head = hash(&(&self.key, next, parent, &body))?;
        let marker = format!("{input}:{start}:{head}");
        job.db.prepare_cached("INSERT INTO watch_delta(source_key,generation,prior,page,stamp,cursor) VALUES(?,?,?,?,?,?)")?.execute(params![self.key,next,parent,body,head,p.next_cursor])?;
        let n=job.db.prepare_cached("UPDATE watch_tasks SET generation=?,last_input=? WHERE member_id=? AND live_id=? AND source_key=? AND generation=? AND state_hash=? AND last_input=?")?.execute(params![next,marker,job.member,job.live,self.key,g,base,last])?;
        let read = ledger::exists(
            job.db,
            "SELECT 1 FROM watch_tasks t JOIN watch_delta p USING(source_key,generation) WHERE t.source_key=? AND t.generation=? AND t.last_input=? AND t.state_hash=? AND p.prior=? AND p.page=? AND p.stamp=?",
            params![self.key, next, marker, base, parent, body, head],
        )?;
        ensure!(
            v::delta(g, next, n == 1, read, p.next_cursor.is_empty()),
            "续页写入失败"
        );
        Anchor {
            key: &self.key,
            generation: next,
            state: base,
            marker: &marker,
        }
        .write(job.db)?;
        self.prior = marker;
        self.generation = next;
        Ok(())
    }
    fn carry_forward(&mut self, job: Job) -> Result<()> {
        let source = &self.task.source;
        let prior:Option<(String,String,String)>=job.db.query_row(
            "SELECT source_key,state,state_hash FROM watch_tasks
             WHERE member_id=? AND live_id=? AND revision<? AND json_type(state,'$.schema') IS NOT NULL
             ORDER BY revision DESC,source_key LIMIT 1",
            params![job.member,job.live,source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        let Some((key, body, stamp)) = prior else {
            return Ok(());
        };
        ensure!(integrity::hash(body.as_bytes()) == stamp, "旧观看断点损坏");
        let task: Task = serde_json::from_str(&body)?;
        ensure!(
            task.schema == SCHEMA && current_key(job, &task.source)? == key,
            "旧原片版本无法核对"
        );
        let (a, b) = (&task.source.media, &source.media);
        let same = task.source.kind == source.kind
            && task.source.date == source.date
            && a.origin == b.origin
            && a.rate == b.rate
            && a.size == b.size
            && a.audio_start == b.audio_start
            && a.short_audio_end == b.short_audio_end
            && a.camera_start == b.camera_start;
        if !same {
            return Ok(());
        }
        if self.task.hybrid.is_some() || task.hybrid.is_some() {
            return Ok(());
        }
        let mut accepted = vec![];
        for saved in task.done {
            let mut w = saved.expanded(job.db, &key)?;
            w.receipt = None;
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
        Self::read(job, source, true)
    }
    // The shortcut may skip sealed history only before a book exists.
    fn checked(mut self, job: Job, stamp: &str, deep: bool) -> Result<Self> {
        ensure!(
            self.generation > 0 && self.task.schema == SCHEMA,
            "观看断点格式或代次异常"
        );
        self.hydrate(job, stamp)?;
        let task = &self.task;
        if deep || task.version > 0 {
            task.validate(job.db, &self.key)?;
            task.verify_sound(job.db)?;
        } else if let Some(w) = &task.active {
            ensure!(
                w.receipt.is_none() && w.replay(&task.source.media)?.is_none(),
                "活动页异常"
            );
        }
        Ok(self)
    }
    fn read(job: Job, source: Original, deep: bool) -> Result<Self> {
        let key = current_key(job, &source)?;
        let row:Option<(i64,String,String,String)>=job.db.query_row(
            "SELECT generation,last_input,state,state_hash FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND revision=?",
            params![job.member,job.live,key,source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        if let Some((generation, prior, body, stamp)) = row {
            ensure!(
                integrity::hash(body.as_bytes()) == stamp,
                "观看断点摘要异常"
            );
            let task: Task = serde_json::from_str(&body)?;
            ensure!(
                task.schema == SCHEMA && task.source == source && generation > 0,
                "原片或观看断点不一致"
            );
            Self {
                key,
                generation,
                prior,
                task,
            }
            .checked(job, &stamp, deep)
        } else {
            ensure!(
                !ledger::exists(
                    job.db,
                    "SELECT 1 FROM watch_anchor WHERE source_key=?1 UNION ALL SELECT 1 FROM watch_delta WHERE source_key=?1
                     UNION ALL SELECT 1 FROM watch_windows WHERE source_key=?1 UNION ALL SELECT 1 FROM watch_books WHERE source_key=?1
                     UNION ALL SELECT 1 FROM watch_owners WHERE source_key=?1 UNION ALL SELECT 1 FROM watch_tasks WHERE source_key=?1",
                    [&key]
                )?,
                "缺少对应基准，保留增量"
            );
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
        job.db.execute("INSERT OR IGNORE INTO watch_owners(source_key,member_id,live_id,revision) VALUES(?,?,?,?)",
            params![self.key,job.member,job.live,self.task.source.revision])?;
        ensure!(
            ledger::exists(
                job.db,
                "SELECT 1 FROM watch_owners WHERE source_key=? AND member_id=? AND live_id=? AND revision=?",
                params![self.key, job.member, job.live, self.task.source.revision]
            )?,
            "观看来源登记冲突"
        );
        for w in self
            .task
            .done
            .iter_mut()
            .chain(&mut self.task.retired)
            .chain(self.task.hybrid.iter_mut().flat_map(|h| &mut h.focus))
        {
            w.seal(job.db, &self.key)?;
        }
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
            "SELECT generation,state FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND state_hash=? AND last_input=? AND revision=?",
            params![job.member,job.live,self.key,stamp,input,self.task.source.revision],|r|Ok((r.get(0)?,r.get(1)?)))?;
        ensure!(
            v::persisted(n, g, next, body.as_bytes(), actual.as_bytes()),
            "观看断点写入冲突"
        );
        self.generation = next;
        job.db
            .execute("DELETE FROM watch_delta WHERE source_key=?", [&self.key])?;
        Anchor {
            key: &self.key,
            generation: next,
            state: &stamp,
            marker: input,
        }
        .write(job.db)?;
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
        self.task.check_focus(&book)?;
        if self.task.schema == 0 {
            // The 1.0.3 catalog used the whole container timeline on radio.
            let mut original = self.task.source.clone();
            original.media.audio_start = 0;
            book.entries(&original)?;
        } else {
            book.entries(&self.task.source)?;
        }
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
        // Record::load already replayed this exact generation in this transaction.
        if let Some(h) = &self.task.hybrid
            && self.task.version == 0
        {
            let (raw, _) = self
                .task
                .verified_text(job, h.reading.as_ref().context("缺少全文")?)?;
            let sound = h.sound.as_ref().context("缺少声音分析")?;
            ensure!(
                watchaudio::analyze(job, &self.task.source.media, &raw)? == *sound,
                "声音提示或转录复验失败"
            );
        }
        let evidence = self.task.evidence()?;
        ensure!(
            book.evidence == evidence && book.rules == keywords::list(job.db, job.member)?,
            "原片覆盖或内容规则已变化"
        );
        book.normalize()?;
        if let Some(h) = &self.task.hybrid {
            book.focus_count = Some(h.focus.len());
            book.focus_hash = Some(hash(&h.focus)?);
        }
        book.entries(&self.task.source)?;
        let reviewed = self.task.check_focus(&book);
        let focused = reviewed.is_ok();
        reviewed?;
        let t = &self.task;
        let h = t.hybrid.as_ref();
        ensure!(
            v::library_gate(
                (t.v2(), t.source.media.video()),
                (
                    book.evidence == evidence,
                    t.active.is_none() && t.blocked.is_none()
                ),
                (
                    h.is_some_and(|x| x.reading.is_some()),
                    h.is_some_and(|x| x.sound.is_some()),
                    !t.done.is_empty() && t.gaps()?.is_empty()
                ),
                (h.is_some_and(|x| x.triage.is_some()), focused),
                t.gaps()?.is_empty()
            ),
            "候选库尚未完成最终复核"
        );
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
            let mut clip = json!({"watch":link,"parts":parts});
            if !self.task.source.media.video() {
                clip["art"] = crate::new_radio_art(job.member);
            }
            clips.push(clip);
        }
        self.check(job, &clips, false)?;
        let related: Vec<_> = book
            .timeline
            .iter()
            .filter(|topic| {
                topic.parts_ns.iter().any(|&span| {
                    selected.iter().any(|choice| {
                        choice
                            .parts_ns
                            .iter()
                            .any(|&p| v::intersects(span, p, self.task.source.media.duration))
                    })
                })
            })
            .collect();
        let authoring = plan::authoring(job, &clips);
        let draft = json!({"member_id":job.member.to_string(),"live_id":job.live,"clips":clips});
        let mut out = tempfile::Builder::new()
            .prefix("selection-")
            .suffix(".json")
            .tempfile_in(ledger::safe(job.root, ".tmp")?)?;
        serde_json::to_writer_pretty(&mut out, &draft)?;
        out.flush()?;
        let (_, file) = out.keep()?;
        Ok(
            json!({"path":file.strip_prefix(job.root)?,"next":"prepare_production","authoring":authoring,
            "selection":{"version":s.version,"choices":selected,"selected_count":selected.len(),
                "reason":book.reason,"timeline":related,"rules":book.rules,"book_hash":stamp}}),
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
pub fn bound(job: Job, clip: &Value, id: &str, sealed: bool, legacy: bool) -> Result<()> {
    verify_bound(job, clip, id, sealed, legacy).inspect_err(explain)
}
fn verify_bound(job: Job, clip: &Value, id: &str, sealed: bool, legacy: bool) -> Result<()> {
    let r: Reference = serde_json::from_value(clip["watch"].clone())?;
    if legacy {
        ensure!(sealed, "仅封存原稿可核对旧观看记录");
        let (source, _) = verify_source(job, watch_media::probe_legacy)?;
        ensure!(hash(&source)? == r.source_key, "原片与旧审核不符");
        let (generation,prior,body,stamp):(i64,String,String,String)=job.db.query_one(
            "SELECT generation,last_input,state,state_hash FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=? AND revision=?",
            params![job.member,job.live,r.source_key,source.revision],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        ensure!(
            generation > 0 && integrity::hash(body.as_bytes()) == stamp,
            "旧断点摘要异常"
        );
        let task = LegacyTask::decode(&body)?;
        ensure!(task.source == source, "旧观看来源不符");
        Record {
            key: r.source_key.clone(),
            generation,
            prior,
            task,
        }
        .check(job, std::slice::from_ref(clip), true)?;
    } else {
        eligible(job, std::slice::from_ref(clip), sealed)?;
    }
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
    match verify_bound(job, clip, id, false, false) {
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
        let task: Task = serde_json::from_str(raw).or_else(|_| LegacyTask::decode(raw))?;
        let book: Book = serde_json::from_str(body)?;
        let key = if task.schema == 0 {
            hash(&task.source)?
        } else {
            current_key(job, &task.source)?
        };
        ensure!(
            key == row["source_key"]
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
    Ok(v::hold_inputs(
        download_pending(job.db, job.live)?,
        unfinished(job)?,
    ))
}
pub(super) fn download_pending(db: &Connection, live: &str) -> Result<Option<bool>> {
    // A download can have a durable source and still need that file to
    // finish its receipt. Older projects have no download journal.
    let pending = if ledger::exists(
        db,
        "SELECT 1 FROM main.sqlite_schema WHERE type='table' AND name='download_intents' COLLATE NOCASE",
        [],
    )? {
        Some(ledger::exists(
            db,
            "SELECT 1 FROM main.download_intents WHERE live_id=?",
            [live],
        )?)
    } else {
        None
    };
    Ok(pending)
}
fn unfinished(job: Job) -> Result<bool> {
    // Scoped orphans retain their own inputs. For data predating ownership
    // records, an anonymous orphan cannot safely be attributed to any job.
    ensure!(!ledger::exists(job.db,
        "SELECT 1 FROM watch_owners o LEFT JOIN watch_tasks t USING(member_id,live_id,source_key,revision)
         WHERE o.member_id=?1 AND o.live_id=?2 AND t.source_key IS NULL
         UNION ALL SELECT 1 FROM watch_books b LEFT JOIN watch_tasks t USING(member_id,live_id,source_key)
         WHERE b.member_id=?1 AND b.live_id=?2 AND t.source_key IS NULL
         UNION ALL SELECT 1 FROM (
           SELECT source_key FROM watch_anchor UNION ALL SELECT source_key FROM watch_delta
           UNION ALL SELECT source_key FROM watch_windows
         ) a LEFT JOIN watch_owners o USING(source_key) LEFT JOIN watch_tasks t USING(source_key)
         WHERE o.source_key IS NULL AND t.source_key IS NULL",
        params![job.member,job.live])?, "观看记录缺少对应断点，保留原片");
    let mut legacy_pending = HashSet::new();
    let mut completed = HashSet::new();
    let mut stmt=job.db.prepare("SELECT w.state,w.state_hash,w.source_key,w.generation,w.last_input,w.revision,s.digest,s.revision,json_type(w.state,'$.schema') IS NULL FROM watch_tasks w LEFT JOIN source_revisions s USING(member_id,live_id)
        WHERE member_id=? AND live_id=?")?;
    for row in stmt.query_map(params![job.member, job.live], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, Option<String>>(6)?,
            r.get::<_, Option<i64>>(7)?,
            r.get::<_, bool>(8)?,
        ))
    })? {
        let (body, stamp, key, generation, prior, revision, digest, current, legacy) = row?;
        ensure!(
            integrity::hash(body.as_bytes()) == stamp,
            "观看记录损坏，保留原片"
        );
        let task: Task = if legacy {
            LegacyTask::decode(&body)?
        } else {
            serde_json::from_str(&body)?
        };
        let expected = if legacy {
            hash(&task.source)?
        } else {
            current_key(job, &task.source)?
        };
        ensure!(
            task.source.member == job.member
                && task.source.live.to_string() == job.live
                && task.source.revision == revision
                && generation > 0
                && (legacy || task.schema == SCHEMA)
                && expected == key
                && revision <= current.unwrap_or(1),
            "观看来源异常，保留原片"
        );
        if current.is_some_and(|r| revision < r) {
            continue;
        }
        ensure!(
            digest
                .as_ref()
                .is_none_or(|d| d == &task.source.media.digest),
            "观看原片摘要不符，保留原片"
        );
        if task.version <= 0 || task.active.is_some() || task.blocked.is_some() {
            if legacy {
                legacy_pending.insert(task.source.media.digest);
                continue;
            }
            return Ok(true);
        }
        let record = Record {
            key,
            generation,
            prior,
            task,
        };
        let record = if legacy {
            record
        } else {
            record.checked(job, &stamp, true)?
        };
        let (book, _) = record.book(job, record.task.version)?;
        if record
            .task
            .hybrid
            .as_ref()
            .is_some_and(|h| book.focus_count != Some(h.focus.len()))
        {
            return Ok(true);
        }
        if !legacy {
            completed.insert(record.task.source.media.digest);
        }
    }
    Ok(!legacy_pending.is_subset(&completed))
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
                    Some("view.mp4" | "radio.mp4" | "listen.wav")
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Focus {
    range: Span,
    reason: String,
    detail_level: Option<String>,
}

fn ingest(job: Job, env: Envelope<Value>, raw: &str) -> Result<()> {
    let pages: &[Value] = if let Some(items) = env.change.get("pages") {
        items.as_array().context("请按页提交数组")?
    } else {
        std::slice::from_ref(&env.change["page"])
    };
    let (generation,prior,body,mut stamp,revision):(i64,String,String,String,i64)=job.db.query_one(
        "SELECT generation,last_input,state,state_hash,revision FROM watch_tasks WHERE member_id=? AND live_id=? AND source_key=?",
        params![job.member,job.live,env.source_key],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    ensure!(integrity::hash(body.as_bytes()) == stamp, "断点摘要异常");
    let task: Task = serde_json::from_str(&body)?;
    ensure!(
        current_key(job, &task.source)? == env.source_key
            && task.source.revision == revision
            && task.source.member == job.member
            && task.source.live.to_string() == job.live
            && task.schema == SCHEMA,
        "来源不符，先恢复断点"
    );
    let mut record = Record {
        key: env.source_key,
        generation,
        prior,
        task,
    };
    let token = hash(&("record", raw))?;
    Anchor {
        key: &record.key,
        generation,
        state: &stamp,
        marker: &record.prior,
    }
    .check(job.db, false)?;
    let skip = usize::try_from(generation.checked_sub(env.generation).context("代次异常")?)?;
    ensure!(
        v::batch_prefix(
            env.generation,
            generation,
            skip,
            pages.len(),
            record.prior.split(':').next() == Some(hash(&(&token, skip))?.as_str())
        ),
        "批次为空、页数超限或代次已变化，从最新断点恢复"
    );
    ensure!(
        record.task.blocked.is_none()
            && record
                .task
                .hybrid
                .as_ref()
                .is_none_or(|h| h.reading.is_some()),
        "先核实阻塞和全文"
    );
    let total = pages.len();
    let mut base_cursors = None;
    let mut full = false;
    let mut closed = false;
    let mut tail = if skip < total {
        Some(record.tail(job)?)
    } else {
        None
    };
    for (i, item) in pages.iter().enumerate().skip(skip) {
        let p: Page = serde_json::from_value(item.clone())?;
        let tx = job.db.unchecked_transaction()?;
        let j = Job { db: &tx, ..job };
        let s = &record.task.source;
        let q = v::original(job.member, job.live);
        let same = tx.query_one(q.sql, ticket::params(q.args), |r| {
            Ok(r.get::<_, String>(0)? == s.media.path
                && r.get::<_, String>(1)? == s.kind
                && r.get::<_, String>(2)? == s.date
                && r.get::<_, Option<String>>(3)?.as_ref() == Some(&s.media.digest)
                && r.get::<_, Option<i64>>(4)? == Some(s.revision))
        })?;
        let terminal = p.next_cursor.is_empty();
        ensure!(!terminal || i + 1 == total, "末页后还有待交页");
        let light = v::paging_light(
            i > skip
                || session().is_some()
                    && env.continuation.as_ref()
                        == Some(&hash(&(&record.key, env.generation, session()))?),
            terminal,
            same && record.task.matches_stamp(job.root),
            tail.as_ref().map_or(0, |x| x.at),
            ledger::now(),
        );
        let receipt = hash(&(&token, i + 1))?;
        if light {
            record.append_delta(
                j,
                &receipt,
                &stamp,
                &p,
                tail.as_mut().context("缺少页头")?,
                &mut base_cursors,
            )?;
            ensure!(
                record.task.matches_stamp(job.root),
                "续页期间文件变化，恢复前复验"
            );
            tx.commit()?;
            continue;
        } else {
            let (verified, before) = verified_original(j)?;
            ensure!(verified == *s, "登记原片变化");
            record.hydrate(j, &stamp)?;
            record.task.verify_files(job.root, &before)?;
            record.task.verify_sound(&tx)?;
            if terminal {
                // append replays the active window including this final page.
                record.task.validate_history(&tx, &record.key)?;
            } else {
                record.task.validate(&tx, &record.key)?;
            }
            full = true;
        }
        ensure!(
            record.task.matches_stamp(job.root),
            "提交前身份改变，请重新核验"
        );
        record.task.apply(job.root, Change::Page(p))?;
        closed = record.task.active.is_none();
        if closed {
            let current = record.task.identities(job.root)?;
            ensure!(
                record
                    .task
                    .stamp
                    .as_ref()
                    .is_some_and(|s| s.source == current.source),
                "结窗期间原片变化"
            );
            record.task.stamp = Some(current);
        } else if !record.task.matches_stamp(job.root) {
            record.task.verify_files(job.root, "")?;
        } else if let Some(s) = &mut record.task.stamp {
            s.at = ledger::now();
        }
        record.save(j, &receipt)?;
        base_cursors = None;
        record.prior = receipt;
        if !closed {
            stamp = hash(&record.task)?;
        }
        tail = record
            .task
            .active
            .as_ref()
            .map(|w| Tail::base(w, ledger::now()));
        tx.commit()?;
    }
    if skip == total {
        record.hydrate(job, &stamp)?;
        let (verified, before) = verified_original(job)?;
        ensure!(verified == record.task.source, "登记原片变化");
        record.task.verify_files(job.root, &before)?;
        record.task.verify_sound(job.db)?;
        record.task.validate(job.db, &record.key)?;
        closed = record.task.active.is_none();
    }
    let mut data = record.task.output(job.root)?;
    if let Some(t) = tail
        && let Some(w) = &record.task.active
        && record.prior.contains(':')
        && data["next"] == "video_view"
    {
        let request = w.request(&t.cursor, record.task.source.media.video())?;
        data["tool_args"] = request.video_args()?;
        data["request"] = json!(request);
        data["pages"] = json!(t.pages);
        data["frames"] = json!(t.frames);
        data["last_frame_ns"] = json!(t.last);
        if w.frames_only {
            data["overview_frames"] = json!(
                data["overview_frames"].as_u64().unwrap_or(0)
                    + u64::try_from(
                        t.frames
                            .checked_sub(Tail::base(w, 0).frames)
                            .context("续页帧数回退")?
                    )?
            );
        }
    }
    data["source_key"] = json!(record.key);
    data["source_revision"] = json!(record.task.source.revision);
    data["generation"] = json!(record.generation);
    data["started_at"] = json!(record.task.source.date);
    data["kind"] = json!(record.task.source.kind);
    data["rules"] = keywords::list(job.db, job.member)?;
    data["accepted"] = json!(total - skip);
    if closed && record.task.version > 0 {
        // This receipt certifies a window. The existing book predates it.
        data["pending_verification"] = json!(true);
        if record.task.v2() && data["next"] == "catalog" {
            data["next"] = json!("review_candidates");
        }
    }
    data["continuation"] = json!(hash(&(&record.key, record.generation, session()))?);
    data["full_verification"] =
        json!(closed || skip == total || (full && !record.prior.contains(':')));
    if closed && let Err(e) = release_pieces(job, &record) {
        data["retained_piece"] = json!(format!("{e:#}"));
    }
    println!("{data}");
    reply::put(data);
    Ok(())
}

// Only an explicit preparation command may start local ASR. No network,
// member switches, batch creation or publication reads on this path.
fn preflight(job: Job) -> Result<()> {
    let (source, identity) = verified_original(job)?;
    let mut record = Record::load(job, source)?;
    let t = &mut record.task;
    ensure!(
        t.v2()
            && t.version == 0
            && t.blocked.is_none()
            && t.active.is_none()
            && t.hybrid.as_ref().is_some_and(|h| h.reading.is_none()),
        "已有观看进度，使用 status 恢复"
    );
    let m = &t.source.media;
    let cached=job.db.query_row("SELECT t.path,t.digest FROM watch_transcripts w JOIN transcripts t USING(member_id,live_id,cache_key) WHERE w.member_id=? AND w.live_id=? AND w.source_digest=? AND t.complete=1",
       params![job.member,job.live,m.digest],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
    let cached = cached.filter(|(path, _)| {
        !matches!(
            ledger::safe(job.root, path).and_then(|file| Ok(file.try_exists()?)),
            Ok(false)
        )
    });
    if let Some((path, digest)) = &cached {
        ensure!(
            path.starts_with(".tmp/")
                && path.ends_with(".jsonl")
                && ledger::digest(&ledger::safe(job.root, path)?)? == *digest,
            "转录缓存变化，先核实"
        );
    }
    let started = std::time::Instant::now();
    let parallel = std::thread::available_parallelism().is_ok_and(|n| n.get() >= 4);
    let root = job.root;
    let fine = t.hybrid.as_ref().is_some_and(|h| h.fine);
    let work = || {
        m.video()
            .then(|| watch_media::silent_video(root, m, fine))
            .transpose()
    };
    let (generated, asr_ms) = std::thread::scope(|s| -> Result<_> {
        let running = (parallel && cached.is_none() && m.video()).then(|| s.spawn(work));
        if cached.is_none() {
            pipeline::analyze_source(job, &t.source)?;
        }
        let elapsed = started.elapsed().as_millis();
        let generated = if let Some(r) = running {
            r.join().map_err(|_| anyhow::anyhow!("概览生成中断"))??
        } else {
            work()?
        };
        Ok((generated, elapsed))
    })?;
    ensure!(
        ledger::identity(&ledger::safe(root, &m.path)?)? == identity,
        "准备期间原片变更"
    );
    let tx = job.db.unchecked_transaction()?;
    let j = Job { db: &tx, ..job };
    let mut guard = None;
    if let Some((piece, tmp)) = generated {
        let ask = v::window(0, m.duration, v::native_window_ns()).context("概览范围无效")?;
        let file = ledger::safe(root, &piece.media.path)?;
        own(
            j,
            &record.key,
            "piece",
            &piece.media.path,
            &file,
            &piece.media.digest,
        )?;
        t.active = Some(Window {
            receipt: None,
            sampling: Some((1, if fine { 360 } else { 224 })),
            frames_only: true,
            focus: None,
            overview: true,
            piece,
            metadata: None,
            ask,
            pages: vec![],
            fingerprint: None,
            from: None,
        });
        t.stamp = Some(t.identities(root)?);
        guard = tmp;
    }
    let mut out = t.output(root)?;
    record.save(j, "")?;
    tx.commit()?;
    if let Some(tmp) = guard {
        let _ = tmp.keep();
    }
    out["source_key"] = json!(record.key);
    out["generation"] = json!(record.generation);
    out["preparation"] = json!({"cached_transcript":cached.is_some(),"asr_ms":cached.is_none().then_some(asr_ms),"total_ms":started.elapsed().as_millis()});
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
    if action == "prepare" {
        return preflight(Job {
            root,
            db: &db,
            member,
            live,
        });
    }
    let raw = if matches!(action, "record" | "catalog") {
        std::io::read_to_string(std::io::stdin())?
    } else {
        String::new()
    };
    let envelope = matches!(action, "record" | "catalog")
        .then(|| serde_json::from_str::<Envelope<Value>>(&raw))
        .transpose()?;
    if action == "record" {
        let env = envelope.as_ref().context("缺少观看变更")?;
        if let Some(obj) = env.change.as_object() {
            ensure!(obj.len() == 1, "一次只提交一种观察");
            if obj.contains_key("page") || obj.contains_key("pages") {
                return ingest(
                    Job {
                        root,
                        db: &db,
                        member,
                        live,
                    },
                    envelope.context("缺少交页数据")?,
                    &raw,
                );
            }
        }
    }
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
    let recent = if matches!(
        action,
        "signals" | "bins" | "signal-detail" | "transcript" | "next"
    ) {
        recent_source(job)?
    } else {
        None
    };
    let reused = recent.is_some();
    let resume = action == "record" && envelope.as_ref().is_some_and(|e| e.change == "resume");
    let (mut record, checked) = if let Some(found) = recent {
        found
    } else {
        let (source, checked) = verified_original(job).inspect_err(|err| {
            reply::put(json!({"error":"watch_source_unavailable","blocked":format!("{err:#}")}))
        })?;
        if matches!(action, "diagnose" | "recover") {
            let (data, guard) = Record::recover(job, source, &checked, action == "recover")?;
            tx.commit()?;
            if let Some(dir) = guard {
                let _ = dir.keep();
            }
            println!("{data}");
            reply::put(data);
            return Ok(());
        }
        let record = Record::read(
            job,
            source,
            resume
                || matches!(
                    action,
                    "status" | "overview" | "catalog" | "select" | "evidence"
                ),
        )?;
        (record, checked)
    };
    let rules = keywords::list(&tx, member)?;
    let mut extra = json!({});
    let mut failed = None;
    let mut dirty = record.generation == 0;
    let mut input = String::new();
    let mut prepared = None;
    let mut restored = false;
    match action {
        "next" => {
            ensure!(
                record.task.blocked.is_none(),
                "先解决阻塞，使用 resume 续看"
            );
            let active = record.task.active.is_some();
            match record.task.prepare(root, &checked) {
                Err(err) => {
                    record.task.blocked = Some(format!("{err:#}"));
                    failed = Some(err);
                    dirty = true;
                }
                Ok((guard, verified)) => {
                    prepared = guard;
                    restored = verified;
                    dirty |= !active && record.task.active.is_some();
                }
            }
        }
        "record" | "catalog" => {
            let env = envelope.context("缺少变更")?;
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
                    record.commit_book(job, serde_json::from_value(env.change)?)?;
                } else if let Some(x) = env.change.get("hybrid") {
                    ensure!(record.task.blocked.is_none(), "先恢复阻塞");
                    record
                        .task
                        .read_all(job, serde_json::from_value(x.clone())?)?;
                } else if let Some(x) = env.change.get("focus") {
                    let focus: Focus = serde_json::from_value(x.clone())?;
                    prepared = record.task.begin_focus(
                        root,
                        focus.range,
                        focus.reason,
                        focus.detail_level,
                    )?;
                } else {
                    let change: Change = serde_json::from_value(env.change)?;
                    if matches!(change, Change::Resume) {
                        if record.task.verify_files(root, &checked).is_err() {
                            prepared = Some(record.task.rebuild_piece(root, &checked)?);
                        }
                        restored = true;
                    }
                    let switch_full = matches!(&change,Change::Mode{standard} if standard=="full");
                    let saved = record.task.active.clone();
                    if let Err(err) = record.task.apply(root, change) {
                        record.task.active = saved;
                        record.task.blocked = Some(format!("{err:#}"));
                        failed = Some(err);
                        input.clear();
                    } else if switch_full && record.task.source.revision > 1 {
                        record.carry_forward(job)?;
                    }
                }
                dirty = true;
            }
        }
        "signals" | "bins" | "signal-detail" => {
            if record.task.version == 0 && action != "bins" {
                record.task.verify_sound(&tx)?;
            }
            let s = record
                .task
                .hybrid
                .as_ref()
                .and_then(|h| h.sound.as_ref())
                .context("声音分析未完成")?;
            extra = if action == "bins" {
                s.rows(&tx, &record.task.source.media)?
            } else if action == "signal-detail" {
                json!({"report":s})
            } else {
                json!({"groups":s.groups(),"columns":["range_ns","flags","count"],"flags":{"1":"能量突变","2":"音高偏移","4":"词元密度高","8":"静音或停顿","16":"有声少词","32":"相邻音高跳变"},"baseline":[s.baseline_db,s.baseline_hz,s.baseline_tokens]})
            };
        }
        "evidence" => {
            let expand = |windows: &[Window]| {
                windows
                    .iter()
                    .map(|w| w.expanded(&tx, &record.key))
                    .collect::<Result<Vec<_>>>()
            };
            extra = json!({"windows":expand(&record.task.done)?,"pending":record.task.active.as_ref().filter(|w|
            record.task.blocked.is_none() && ledger::safe(root,&w.piece.media.path).is_ok()),
            "issues":record.task.issues,"retired":record.task.retired.len(),
            "prior_observations":expand(&record.task.retired)?.iter().map(|w|
                json!({"original_ns":w.projected(&record.task.source.media).ok(),
                    "pages":w.pages,"counted":false})).collect::<Vec<_>>(),
            "focus_windows":record.task.hybrid.as_ref().map(|h|expand(&h.focus)).transpose()?})
        }
        "transcript" => {
            let input = if let Some(reading) =
                record.task.hybrid.as_ref().and_then(|h| h.reading.as_ref())
            {
                record.task.verified_text(job, reading)?.1
            } else {
                let input = record.task.transcript(job)?;
                ensure!(
                    input.path.starts_with(".tmp/")
                        && input.path.ends_with(".jsonl")
                        && ledger::digest(&ledger::safe(root, &input.path)?)? == input.digest,
                    "转录已改变"
                );
                input
            };
            extra = json!({"transcript_input":{"path":input.path,"segments":input.segments,"digest":input.digest}});
        }
        "select" => {
            extra = record
                .select(job, serde_json::from_reader(std::io::stdin())?)
                .inspect_err(explain)?
        }
        "status" | "overview" => {}
        _ => bail!("不支持的观看操作"),
    }
    if restored {
        ensure!(
            record.task.matches_stamp(root)
                && record
                    .task
                    .stamp
                    .as_ref()
                    .is_some_and(|s| s.source == checked),
            "恢复期间文件身份改变"
        );
    } else if prepared.is_some() && failed.is_none() {
        // New pieces are fully hashed again by own() within this transaction.
        let current = record.task.identities(root)?;
        ensure!(current.source == checked, "准备期间原片变化");
        record.task.stamp = Some(current);
    } else if record.task.active.is_some()
        && record.task.blocked.is_none()
        && !(reused && record.task.matches_stamp(root))
    {
        if let Err(err) = record.task.verify_files(root, &checked) {
            if action == "evidence" {
                extra["pending"] = Value::Null;
            }
            record.task.blocked = Some(format!("{err:#}"));
            failed = Some(err);
        }
    } else if record.task.blocked.is_some() {
        record.task.stamp = None;
    } else if record.task.active.is_none() && dirty {
        let current = record.task.identities(root)?;
        ensure!(current.source == checked, "保存期间原片发生变化");
        record.task.stamp = Some(current);
    }
    if action == "catalog" || reused {
        ensure!(
            ledger::identity(&ledger::safe(root, &record.task.source.media.path)?)? == checked,
            "处理期间原片发生变化"
        );
    }
    if dirty {
        record.save(job, &input)?
    }
    if let Some(guard) = &prepared {
        record.register_piece(job, guard)?;
    }
    let mut data = record.task.output(root)?;
    data["rules"] = rules;
    data["kind"] = json!(record.task.source.kind);
    data["observation"] = json!(if record.task.hybrid.is_some() {
        if record.task.source.media.video() {
            "通读转录，概览仅观察画面并留空声音和审听区间。所有推荐与备选从原片连同语境精看听校。"
        } else {
            "电台通读全文，核实声音线索、候选与前后文。仅登记实听的原声，不填画面。"
        }
    } else if record.task.source.media.video() {
        "视频按实际音画记录，没返回帧时 picture 留空。连麦结合可见互动、称呼和原声，画外只记可听事实。"
    } else {
        "电台只听原声。frames_ns 用空数组，picture 用空串。依声音、称呼和对话核对连麦，不能据声音推断神态。"
    });
    data["started_at"] = json!(record.task.source.date);
    data["generation"] = json!(record.generation);
    data["source_key"] = json!(record.key);
    data["continuation"] = json!(hash(&(&record.key, record.generation, session()))?);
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
            data["library"] = book.show(&record.task.source, action == "overview")?;
            data["library"]["member_id"] = json!(member.to_string());
            data["library"]["live_id"] = json!(live);
            data["library"]["source_key"] = json!(record.key);
            data["library"]["version"] = json!(record.task.version);
            let pending = record
                .task
                .hybrid
                .as_ref()
                .is_some_and(|h| book.focus_count != Some(h.focus.len()));
            data["pending_verification"] = json!(pending);
            data["next"] = json!(if pending {
                "review_candidates"
            } else if book.rules == data["rules"] {
                "none"
            } else {
                "refresh_judgment"
            });
        } else {
            data["pending_verification"] = json!(true);
            data["next"] = json!(if record.task.v2() {
                "review_candidates"
            } else {
                "catalog"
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
