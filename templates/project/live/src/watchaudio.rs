//! Local observations only. These bins can never close a native audio window.
use super::*;
use acoustic::{BLOCK, Bin, FORMAT, Meter};
use domain::viewing::{self as v, Span};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::io::Read;
use watch_media::Media;
type Raw = (String, u64, Vec<Bin>);

fn bounds(m: &Media) -> Span {
    (
        m.audio_start.max(0),
        m.short_audio_end.unwrap_or(m.duration),
    )
}
fn validate(m: &Media, (format, count, bins): &Raw) -> Result<()> {
    let (a, b) = bounds(m);
    ensure!(
        format == FORMAT
            && a < b
            && *count > 0
            && count.div_ceil(BLOCK as u64) == bins.len() as u64
            && (i128::from(*count) * 62500 - i128::from(b)).abs() <= 25_000_000,
        "声音覆盖与登记时轴不符"
    );
    Ok(())
}
pub(super) fn scan(root: &Path, m: &Media) -> Result<Raw> {
    let path = ledger::safe(root, &m.path)?;
    let stamp = ledger::identity(&path)?;
    let mut cmd = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&path)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-af",
            "aresample=16000:async=1000:first_pts=0",
            "-ac",
            "1",
            "-f",
            "s16le",
            "-",
        ])
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    let mut meter = Meter::default();
    let mut input = cmd.stdout.take().context("缺少 PCM")?;
    let mut buf = [0u8; 32768];
    let mut odd = 0;
    loop {
        let n = input.read(&mut buf[odd..])?;
        if n == 0 {
            break;
        }
        let end = n + odd;
        meter.feed(&buf[..end], None);
        odd = end % 2;
        if odd == 1 {
            buf[0] = buf[end - 1];
        }
    }
    ensure!(
        cmd.wait()?.success() && odd == 0 && ledger::identity(&path)? == stamp,
        "原声解码失败或来源变化"
    );
    let (count, bins) = meter.finish();
    let raw = (FORMAT.to_owned(), count, bins);
    validate(m, &raw)?;
    Ok(raw)
}
fn seal(m: &Media, body: &str) -> String {
    integrity::hash(format!("{}:{FORMAT}:{body}", m.digest).as_bytes())
}
pub(super) fn store(db: &Connection, m: &Media, value: &Value) -> Result<()> {
    let raw: Raw = serde_json::from_value(value.clone())?;
    validate(m, &raw)?;
    let body = serde_json::to_string(&raw)?;
    let stamp = seal(m, &body);
    db.execute(
        "INSERT OR IGNORE INTO watch_acoustic(source,format,body,stamp) VALUES(?,?,?,?)",
        params![m.digest, FORMAT, body, stamp],
    )?;
    ensure!(
        ledger::exists(
            db,
            "SELECT 1 FROM watch_acoustic WHERE source=? AND format=? AND stamp=? AND body=?",
            params![m.digest, FORMAT, stamp, body]
        )?,
        "声音缓存冲突"
    );
    Ok(())
}
fn load(db: &Connection, m: &Media) -> Result<Option<(String, Raw)>> {
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT body,stamp FROM watch_acoustic WHERE source=? AND format=?",
            params![m.digest, FORMAT],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((body, key)) = row else {
        return Ok(None);
    };
    ensure!(seal(m, &body) == key, "声音缓存摘要不符");
    let raw = serde_json::from_str(&body)?;
    validate(m, &raw)?;
    Ok(Some((key, raw)))
}
pub(super) fn repair(
    job: ledger::Job,
    m: &Media,
    text: &str,
    expected: &Report,
    key: &str,
    generation: i64,
) -> Result<()> {
    ensure!(!job.db.is_autocommit(), "修复需要独立事务");
    let raw = scan(job.root, m)?;
    let digest = seal(m, &serde_json::to_string(&raw)?);
    ensure!(
        summarize(m, text, digest, &raw)? == *expected,
        "重建结果与登记依据不同，保留现场"
    );
    job.db.execute("INSERT INTO watch_quarantine SELECT ?,?,'acoustic',json_array(source,format,body,stamp),? FROM watch_acoustic WHERE source=? AND format=?",
        params![key,generation,ledger::now(),m.digest,FORMAT])?;
    job.db.execute(
        "DELETE FROM watch_acoustic WHERE source=? AND format=?",
        params![m.digest, FORMAT],
    )?;
    store(job.db, m, &json!(raw))
}
#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Report {
    pub key: String,
    pub coverage: Span,
    pub bins: usize,
    pub baseline_db: i16,
    pub baseline_hz: u16,
    pub baseline_tokens: u16,
    pub required: Vec<Span>,
    pub hints: Vec<(Span, u8)>,
}
impl Report {
    pub fn groups(&self) -> Vec<(Span, u8, usize)> {
        let mut groups: Vec<(Span, u8, usize)> = Vec::new();
        for &(span, flags) in &self.hints {
            if let Some((prev, bits, n)) = groups.last_mut()
                && span.0 - prev.1 <= 3_000_000_000
                && span.1 - prev.0 <= 15_000_000_000
            {
                prev.1 = span.1;
                *bits |= flags;
                *n += 1;
            } else {
                groups.push((span, flags, 1))
            }
        }
        groups
    }
    pub fn verify(&self, db: &Connection, m: &Media) -> Result<()> {
        let (key, raw) = load(db, m)?.context("声音缓存缺失")?;
        ensure!(
            self.key == key && self.bins == raw.2.len(),
            "声音分析依据变化"
        );
        Ok(())
    }
    pub fn rows(&self, db: &Connection, m: &Media) -> Result<Value> {
        let (key, raw) = load(db, m)?.context("声音缓存缺失")?;
        ensure!(
            self.key == key && self.bins == raw.2.len(),
            "声音缓存版本或块数变化"
        );
        Ok(
            json!({"format":FORMAT,"samples":raw.1,"block":BLOCK,"columns":["rms_dbfs","peak_dbfs","quiet_blocks","pitch_hint_hz"],"bins":raw.2}),
        )
    }
}
fn median<T: Ord + Copy + Default>(mut xs: Vec<T>) -> T {
    xs.sort_unstable();
    xs.get(xs.len() / 2).copied().unwrap_or_default()
}
fn append(spans: &mut Vec<Span>, range: Span) {
    if let Some(last) = spans.last_mut()
        && range.0 <= last.1
    {
        last.1 = last.1.max(range.1);
    } else {
        spans.push(range)
    }
}
pub(super) fn analyze(job: ledger::Job, m: &Media, text: &str) -> Result<Report> {
    let (key, raw) = if let Some(pair) = load(job.db, m)? {
        pair
    } else {
        let raw = scan(job.root, m)?;
        store(job.db, m, &json!(raw))?;
        (seal(m, &serde_json::to_string(&raw)?), raw)
    };
    summarize(m, text, key, &raw)
}
pub(super) fn summarize(m: &Media, text: &str, key: String, raw: &Raw) -> Result<Report> {
    let (_, count, bins) = raw;
    let end = i64::try_from(*count)?
        .checked_mul(62500)
        .context("声音时轴溢出")?;
    let coverage = (bounds(m).0, bounds(m).1.min(end));
    ensure!(coverage.0 < coverage.1, "有效音轨未覆盖");
    let mut rate = vec![0u16; bins.len()];
    let mut required = Vec::new();
    let mut prev = 0;
    let mut last = String::new();
    for line in text.lines() {
        let row: Value = serde_json::from_str(line)?;
        let a = plan::nanos(&row["start"])?;
        let b = plan::nanos(&row["end"])?;
        ensure!(
            prev <= a && a < b && b <= end + 25_000_000,
            "转录时间越界或倒退"
        );
        prev = b;
        let phrase = row["text"].as_str().context("转录缺字")?.trim();
        let mut suspect = phrase.is_empty()
            || phrase == last
            || row["confidence"].as_f64().is_some_and(|x| x < 0.5);
        let times = row["times"].as_array();
        suspect |= !phrase.is_empty() && times.is_none_or(Vec::is_empty)
            || row["tokens"]
                .as_array()
                .zip(times)
                .is_some_and(|(tokens, times)| tokens.len() != times.len());
        if let Some(times) = times {
            let mut at = a;
            for t in times {
                let Ok(ns) = plan::nanos(t) else {
                    suspect = true;
                    continue;
                };
                if ns < at || ns >= b {
                    suspect = true;
                    continue;
                }
                at = ns;
                if let Some(r) = rate.get_mut((ns / 500_000_000) as usize) {
                    *r = r.saturating_add(1)
                }
            }
        }
        if suspect && a < coverage.1 && b > coverage.0 {
            append(&mut required, (a.max(coverage.0), b.min(coverage.1)))
        }
        last = phrase.to_owned();
    }
    let baseline_db = median(bins.iter().map(|b| b.0).filter(|&x| x > -52).collect());
    let baseline_hz = median(bins.iter().map(|b| b.3).filter(|&x| x > 0).collect());
    let baseline_tokens = median(rate.iter().copied().filter(|&x| x > 0).collect());
    let mut hints: Vec<(Span, u8)> = vec![];
    let mut sparse = Vec::new();
    // Slow, clipped update so a single reaction cannot reset its own baseline.
    let mut local = f64::from(baseline_db);
    for (i, &(db, peak, quiet, hz)) in bins.iter().enumerate() {
        let start = (i * BLOCK) as u64;
        let Some(span) = v::pcm_span(start, (start + BLOCK as u64).min(*count), coverage) else {
            continue;
        };
        let reference = local.round() as i16;
        let active = db > -52 && db >= baseline_db.min(reference) - 8;
        if db > -52 {
            local += (f64::from(db) - local).clamp(-12., 12.) / 60.;
        }
        let mut flags = 0;
        if active
            && (db >= baseline_db + 9
                || db >= reference + 9
                || i > 0 && db >= bins[i - 1].0 + 16 && peak >= baseline_db + 8)
        {
            flags |= 1
        }
        if active
            && hz > 0
            && baseline_hz > 0
            && (hz > baseline_hz * 3 / 2 || hz * 3 < baseline_hz * 2)
        {
            flags |= 2
        }
        if rate[i] > baseline_tokens.saturating_mul(2) {
            flags |= 4
        }
        if quiet >= 12 || db < -58 {
            flags |= 8
        }
        if active
            && rate[i.saturating_sub(1)..(i + 2).min(rate.len())]
                .iter()
                .all(|&x| x == 0)
        {
            flags |= 16;
            if hz > 0 {
                append(&mut sparse, span);
            }
        }
        if active
            && i > 0
            && hz > 0
            && bins[i - 1].3 > 0
            && hz.abs_diff(bins[i - 1].3) > baseline_hz / 2
        {
            flags |= 32
        }
        if flags == 0 {
            continue;
        }
        if let Some((prior, f)) = hints.last_mut()
            && *f == flags
            && prior.1 == span.0
        {
            prior.1 = span.1
        } else {
            hints.push((span, flags))
        }
    }
    required.extend(sparse.into_iter().filter(|&(a, b)| b - a >= 2_000_000_000));
    required.sort_unstable();
    let mut merged = Vec::new();
    for range in required {
        append(&mut merged, range)
    }
    Ok(Report {
        key,
        coverage,
        bins: bins.len(),
        baseline_db,
        baseline_hz,
        baseline_tokens,
        required: merged,
        hints,
    })
}
