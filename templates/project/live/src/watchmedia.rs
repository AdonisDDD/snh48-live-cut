//! Local-only preparation for the agent. Never accepts a URL, never creates
//! a recording, never sends bytes or launches a model.
use super::*;
use domain::viewing::{self, Span};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub path: String,
    pub digest: String,
    pub bytes: u64,
    pub duration: i64,
    pub origin: i64,
    pub audio_start: i64,
    pub camera_start: Option<i64>,
    pub rate: Option<(u32, u32)>,
    pub size: Option<(u64, u64)>,
}
impl Media {
    pub fn video(&self) -> bool {
        self.rate.is_some()
    }
    pub fn verify(&self, root: &Path) -> Result<()> {
        let path = ledger::safe(root, &self.path)?;
        let identity = ledger::identity(&path)?;
        ensure!(
            path.metadata()?.len() == self.bytes
                && ledger::digest(&path)? == self.digest
                && ledger::identity(&path)? == identity,
            "观看素材发生变化，停止使用旧引用"
        );
        Ok(())
    }
}
fn ns(s: &Value) -> Result<i64> {
    let t = s.as_str().context("缺少轨道时间")?;
    let n = domain::codec::parse_ns(t.strip_prefix('-').unwrap_or(t).as_bytes())
        .context("轨道时间无效")?;
    Ok(if t.starts_with('-') { -n } else { n })
}
fn ratio(s: &Value) -> Option<(u32, u32)> {
    let (n, d) = s.as_str()?.split_once('/')?;
    let (n, d) = (n.parse().ok()?, d.parse().ok()?);
    domain::valid_rate(n, d).then_some((n, d))
}
pub fn probe(root: &Path, rel: &str, radio: bool) -> Result<Media> {
    let path = ledger::safe(root, rel)?;
    let stamp = ledger::identity(&path)?;
    let input = render::probe(&path)?;
    let rows = input["streams"].as_array().context("缺少媒体轨")?;
    let duration = ns(&input["format"]["duration"])?;
    ensure!(duration > 0, "原片时长无效");
    let audio = rows
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .context("缺少原声")?;
    let wave = input["format"]["format_name"] == "wav";
    let origin = if wave {
        0
    } else {
        ns(&input["format"]["start_time"])?
    };
    let stream = |row: &Value, tolerance: i64| -> Result<i64> {
        let start = if wave {
            0
        } else {
            ns(&row["start_time"])?
                .checked_sub(origin)
                .context("时间偏移溢出")?
        };
        let length = ns(&row["duration"])?;
        ensure!(
            viewing::track(start, length, duration, tolerance),
            "音画起止偏差过大或缺轨，不能推断覆盖"
        );
        Ok(start)
    };
    let audio_start = stream(audio, 25_000_000)?;
    let camera = domain::probe::video(plan::node(&input["streams"]).rows()).map(|i| &rows[i]);
    ensure!(radio || camera.is_some(), "视频缺少画面");
    let (rate, camera_start, size) = if let Some(v) = camera {
        let (n, d) = ratio(&v["avg_frame_rate"])
            .or_else(|| ratio(&v["r_frame_rate"]))
            .context("无法核实帧率")?;
        let tick = (1_000_000_000i64 * i64::from(d) + i64::from(n) - 1) / i64::from(n);
        let start = stream(v, tick.clamp(25_000_000, 250_000_000))?;
        let size = (
            v["width"].as_u64().context("缺少宽度")?,
            v["height"].as_u64().context("缺少高度")?,
        );
        ensure!(size.0 > 0 && size.1 > 0, "画面尺寸无效");
        (Some((n, d)), Some(start), Some(size))
    } else {
        (None, None, None)
    };
    let media = Media {
        path: rel.into(),
        digest: ledger::digest(&path)?,
        bytes: path.metadata()?.len(),
        duration,
        origin,
        audio_start,
        camera_start,
        rate,
        size,
    };
    ensure!(ledger::identity(&path)? == stamp, "探测期间原片变化");
    Ok(media)
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub bytes: u64,
    pub piece_ns: i64,
    pub window_ns: i64,
}
impl Default for Limits {
    fn default() -> Self {
        // Conservative local budget, not a claim about the host's upload quota.
        Self {
            bytes: 64 * 1024 * 1024,
            piece_ns: i64::MAX,
            window_ns: 60_000_000_000,
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub media: Media,
    pub span: Span,
}
pub fn seconds(t: i64) -> String {
    domain::graph::seconds(t as u64)
}
// Decode the original (including context), never a viewing proxy. Failure
// makes this observation ineligible for transfer to another revision.
pub fn fingerprint(root: &Path, m: &Media, span: Span) -> Result<String> {
    let (a, b) = viewing::context(span, m.duration).context("指纹范围无效")?;
    let path = ledger::safe(root, &m.path)?;
    let stamp = ledger::identity(&path)?;
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-v",
        "error",
        "-nostdin",
        "-xerror",
        "-protocol_whitelist",
        "file",
        "-accurate_seek",
        "-ss",
        &seconds(a),
        "-i",
    ])
    .arg(&path)
    .args(["-t", &seconds(b - a), "-map_metadata", "-1"]);
    if m.video() {
        cmd.args([
            "-map",
            "0:V:0",
            "-c:v",
            "rawvideo",
            "-fps_mode",
            "passthrough",
            "-enc_time_base:v",
            "demux",
        ]);
    }
    let out = cmd
        .args([
            "-map",
            "0:a:0",
            "-c:a",
            "pcm_f64le",
            "-f",
            "framehash",
            "-hash",
            "sha256",
            "pipe:1",
        ])
        .output()?;
    ensure!(
        out.status.success() && ledger::identity(&path)? == stamp,
        "原片区间复核失败"
    );
    let report = std::str::from_utf8(&out.stdout)?;
    ensure!(
        report.lines().any(|l| l.starts_with("0,"))
            && (!m.video() || report.lines().any(|l| l.starts_with("1,"))),
        "原片区间解码缺轨"
    );
    Ok(integrity::hash(&out.stdout))
}
pub fn prepare(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
    limits: &Limits,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let video = source.video();
    let path = ledger::safe(root, &source.path)?;
    ensure!(
        path.parent() == Some(root.join("Source").as_path()),
        "仅可从原片切分"
    );
    if video
        && source.bytes <= limits.bytes
        && source.duration <= limits.piece_ns
        && matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("mp4" | "webm")
        )
    {
        return Ok((
            Piece {
                media: source.clone(),
                span: (0, source.duration),
            },
            None,
        ));
    }
    let mut cap = if video {
        limits.piece_ns.min(900_000_000_000)
    } else {
        limits.piece_ns.min(limits.window_ns).min(30_000_000_000)
    };
    loop {
        let wanted = viewing::window(edge, end, cap).context("无法继续分片")?;
        // Round seek down, never across the frontier. Use decoded accurate
        // seek (not keyframe copy), keep relative A/V PTS and fractional fps.
        let start = wanted.0 / 1_000_000 * 1_000_000;
        let length = wanted.1 - start;
        let tmp = tempfile::Builder::new()
            .prefix("watch-")
            .tempdir_in(ledger::safe(root, ".tmp")?)?;
        let file = tmp
            .path()
            .join(if video { "view.mp4" } else { "listen.wav" });
        let mut cmd = Command::new("ffmpeg");
        cmd.args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-n",
            "-protocol_whitelist",
            "file",
            "-accurate_seek",
            "-ss",
            &seconds(start),
            "-i",
        ])
        .arg(&path)
        .args([
            "-t",
            &seconds(length),
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
        ]);
        if video {
            cmd.args([
                "-map",
                "0:V:0",
                "-map",
                "0:a:0",
                "-vf",
                "scale=w='min(1280,iw)':h=-2:force_divisible_by=2,pad=ceil(iw/2)*2:ceil(ih/2)*2",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                "-crf",
                "23",
                "-fps_mode",
                "passthrough",
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-movflags",
                "+faststart",
            ]);
        } else {
            cmd.args([
                "-map",
                "0:a:0",
                "-vn",
                "-c:a",
                "pcm_s16le",
                "-ar",
                "16000",
                "-ac",
                "1",
            ]);
        }
        ensure!(cmd.arg(&file).status()?.success(), "本地分片编码失败");
        let rel = file.strip_prefix(root)?.to_str().context("分片路径无效")?;
        let media = probe(root, rel, !video)?;
        ensure!(media.video() == video, "分片缺轨");
        if media.bytes <= limits.bytes && media.duration <= limits.piece_ns {
            let span = viewing::measured(
                (start, wanted.1),
                edge,
                end,
                media.duration,
                media.bytes,
                limits.bytes,
            )
            .context("分片无有效进展，保留断点")?;
            let decoded = Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-nostdin",
                    "-xerror",
                    "-protocol_whitelist",
                    "file",
                    "-i",
                ])
                .arg(&file)
                .args(["-map", "0:V?", "-map", "0:a:0", "-f", "null", "-"])
                .status()?;
            ensure!(decoded.success(), "分片无法独立解码");
            source.verify(root)?;
            return Ok((Piece { media, span }, Some(tmp)));
        }
        cap = viewing::smaller(cap.min(length)).context("分片已达下限，仍超出有效限制")?;
    }
}
