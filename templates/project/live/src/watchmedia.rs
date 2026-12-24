//! Local-only preparation for the agent. Never accepts a URL, never creates
//! a recording, never sends bytes or launches a model.
use super::*;
use domain::viewing::{self, Span};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Media {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    pub path: String,
    pub digest: String,
    pub bytes: u64,
    pub duration: i64,
    pub origin: i64,
    pub audio_start: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short_audio_end: Option<i64>,
    pub camera_start: Option<i64>,
    pub rate: Option<(u32, u32)>,
    pub size: Option<(u64, u64)>,
}
impl Media {
    pub fn bounds(&self) -> Span {
        (
            if self.video() { 0 } else { self.audio_start },
            self.duration,
        )
    }
    pub fn video(&self) -> bool {
        self.rate.is_some()
    }
    pub fn verify(&self, root: &Path) -> Result<()> {
        self.verified_identity(root).map(drop)
    }
    pub fn verified_identity(&self, root: &Path) -> Result<String> {
        let path = ledger::safe(root, &self.path)?;
        let identity = ledger::identity(&path)?;
        ensure!(
            path.metadata()?.len() == self.bytes
                && ledger::digest(&path)? == self.digest
                && ledger::identity(&path)? == identity,
            "观看素材发生变化，停止使用旧引用"
        );
        Ok(identity)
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
fn audio_stream(input: &Value) -> Result<&Value> {
    input["streams"]
        .as_array()
        .context("缺少媒体轨")?
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .context("缺少原声")
}
fn origin(input: &Value) -> Result<i64> {
    if input["format"]["format_name"] == "wav" {
        Ok(0)
    } else {
        ns(&input["format"]["start_time"])
    }
}
pub fn radio_span(input: &Value) -> Result<Span> {
    let audio = audio_stream(input)?;
    let first = if input["format"]["format_name"] == "wav" {
        0
    } else {
        ns(&audio["start_time"])?
    };
    viewing::radio_span(origin(input)?, first, ns(&audio["duration"])?)
        .context("电台音轨时间范围无效")
}
pub fn probe(root: &Path, rel: &str, radio: bool) -> Result<Media> {
    probe_media(root, rel, radio, None, false, None, false)
}
pub fn probe_legacy(root: &Path, rel: &str, radio: bool) -> Result<Media> {
    probe_media(root, rel, radio, None, false, None, true)
}
fn probe_media(
    root: &Path,
    rel: &str,
    radio: bool,
    original: Option<&Media>,
    silent: bool,
    excerpt_audio_end: Option<i64>,
    legacy: bool,
) -> Result<Media> {
    let path = ledger::safe(root, rel)?;
    let stamp = ledger::identity(&path)?;
    let input = render::probe(&path)?;
    let rows = input["streams"].as_array().context("缺少媒体轨")?;
    let wave = input["format"]["format_name"] == "wav";
    let origin = origin(&input)?;
    let bounds = if radio && !legacy {
        radio_span(&input)?
    } else {
        (0, ns(&input["format"]["duration"])?)
    };
    let duration = bounds.1;
    ensure!(duration > 0, "原片时长无效");
    let stream =
        |row: &Value, tolerance: i64, original_audio: bool| -> Result<(i64, Option<i64>)> {
            let start = if wave {
                0
            } else {
                ns(&row["start_time"])?
                    .checked_sub(origin)
                    .context("时间偏移溢出")?
            };
            let length = ns(&row["duration"])?;
            let limit = if row["codec_type"] == "audio" && excerpt_audio_end.is_some() {
                excerpt_audio_end.context("原声音轨终点缺失")?
            } else if original_audio {
                original.map_or(duration, |m| m.duration)
            } else {
                duration
            };
            let short = if row["codec_type"] == "audio" && excerpt_audio_end.is_some() {
                ensure!(
                    viewing::track(start, length, limit, tolerance),
                    "局部音轨与原片有效终点不符"
                );
                Some(limit)
            } else if original_audio {
                viewing::short_audio_end(start, length, limit)
            } else {
                None
            };
            ensure!(
                short.is_some() || viewing::track(start, length, limit, tolerance),
                "{}轨起止偏差过大或缺轨，起点 {start} ns，轨长 {length} ns，文件 {duration} ns",
                row["codec_type"]
            );
            Ok((start, short))
        };
    let (audio_start, short_audio_end) = if silent {
        ensure!(
            !radio
                && rows.len() == 1
                && rows[0]["codec_name"] == "h264"
                && rows[0]["pix_fmt"] == "yuv420p",
            "概览副本必须是单路彩色 H.264"
        );
        (0, None)
    } else if radio && !legacy {
        (bounds.0, None)
    } else {
        stream(
            audio_stream(&input)?,
            25_000_000,
            !legacy && (rel.starts_with("Source/") || original.is_some()),
        )?
    };
    let video = domain::probe::video(plan::node(&input["streams"]).rows());
    let camera = if legacy && radio {
        video
    } else {
        viewing::camera(radio, video).map_err(anyhow::Error::msg)?
    }
    .map(|i| &rows[i]);
    let (rate, camera_start, size) = if let Some(v) = camera {
        let (n, d) = ratio(&v["avg_frame_rate"])
            .or_else(|| ratio(&v["r_frame_rate"]))
            .context("无法核实帧率")?;
        let tick = (1_000_000_000i64 * i64::from(d) + i64::from(n) - 1) / i64::from(n);
        let (start, _) = stream(v, tick.clamp(25_000_000, 250_000_000), false)?;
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
        silent,
        path: rel.into(),
        digest: ledger::digest(&path)?,
        bytes: path.metadata()?.len(),
        duration,
        origin,
        audio_start,
        short_audio_end,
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
    pub window_ns: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_ns: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_proxy: bool,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            window_ns: viewing::native_window_ns(),
            fallback_ns: None,
            whole_proxy: false,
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
// Compare encoded audio bytes and timing packet by packet, without decoding
// or retiming the original track. Never log packet data.
fn audio_signature(file: &Path) -> Result<String> {
    let report = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "a:0",
            "-show_packets",
            "-show_data_hash",
            "sha256",
            "-show_entries",
            "packet=pts_time,duration_time,size,data_hash",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()?;
    ensure!(
        report.status.success()
            && !report.stdout.is_empty()
            && report.stderr.is_empty()
            && report.stdout.windows(7).any(|s| s == b"SHA256:"),
        "无法确认原声包与时间戳"
    );
    Ok(integrity::hash(&report.stdout))
}

pub(super) fn whole_video(
    root: &Path,
    source: &Media,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let path = ledger::safe(root, &source.path)?;
    ensure!(
        source.video() && path.parent() == Some(root.join("Source").as_path()),
        "整场观看副本只接受直播原片"
    );
    let input = render::probe(&path)?;
    let audio = audio_stream(&input)?["bit_rate"]
        .as_str()
        .context("缺少原声码率")?
        .parse()?;
    let bitrate = viewing::proxy_bitrate(source.duration, audio)
        .context("保留原声后整场画质预算不足，保留断点")?;
    let tmp = tempfile::Builder::new()
        .prefix("watch-")
        .tempdir_in(ledger::safe(root, ".tmp")?)?;
    let file = tmp.path().join("view.mp4");
    let encoded = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-n",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&path)
        .args([
            "-map",
            "0:V:0",
            "-map",
            "0:a:0",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-vf",
            "fps=10:round=up,pad=ceil(iw/2)*2:ceil(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-bf",
            "0",
            "-pix_fmt",
            "yuv420p",
            "-b:v",
            &bitrate.to_string(),
            "-c:a",
            "copy",
            "-movflags",
            "+faststart",
        ])
        .arg(&file)
        .status()?;
    ensure!(encoded.success(), "整场视频编码或复制原声失败，保留原片");
    let rel = file
        .strip_prefix(root)?
        .to_str()
        .context("观看副本路径无效")?;
    let media = probe_media(root, rel, false, Some(source), false, None, false)?;
    let identical = audio_signature(&path)? == audio_signature(&file)?;
    ensure!(
        viewing::whole_proxy(
            source.duration,
            media.duration,
            media.bytes,
            identical,
            media.audio_start == source.audio_start && media.camera_start == source.camera_start
        ),
        "整场观看副本校验未通过，时长 {} ns，大小 {} 字节，原声包和时间戳一致 {}",
        media.duration,
        media.bytes,
        identical
    );
    source.verify(root)?;
    Ok((
        Piece {
            media,
            span: source.bounds(),
        },
        Some(tmp),
    ))
}

// The last sample ends on the source clock, even for a fractional second.
// Use the packet time base explicitly rather than stretching the last GOP.
pub(super) fn silent_video(
    root: &Path,
    source: &Media,
    fine: bool,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let path = ledger::safe(root, &source.path)?;
    ensure!(
        source.video() && !source.silent && path.parent() == Some(root.join("Source").as_path()),
        "概览仅接受直播原片"
    );
    let identity = ledger::identity(&path)?;
    let tmp = tempfile::Builder::new()
        .prefix("watch-")
        .tempdir_in(ledger::safe(root, ".tmp")?)?;
    let file = tmp.path().join("view.mp4");
    let budget = 3_800_000_000_000_000_000i64 / source.duration;
    let rate = budget.min(if fine { 200000 } else { 150000 });
    ensure!(rate >= 100000, "整场画质预算不足，保留断点");
    let side = if fine { 960 } else { 640 };
    let short = if fine { 540 } else { 360 };
    let vf = format!(
        "fps=1:start_time=0:round=up,scale=w='min(iw,if(gt(iw,ih),{side},{short}))':h='min(ih,if(gt(iw,ih),{short},{side}))':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos"
    );
    let us = (source.duration + 999) / 1000;
    let result = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-n",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&path)
        .args([
            "-map",
            "0:V:0",
            "-an",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-vf",
            &vf,
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-bf",
            "0",
            "-pix_fmt",
            "yuv420p",
            "-b:v",
            &rate.to_string(),
            "-enc_time_base:v",
            "1:1000000",
            "-fps_mode:v",
            "passthrough",
            "-video_track_timescale",
            "1000000",
            "-movie_timescale",
            "1000000",
            "-bsf:v",
            &format!("setts=duration='min(DURATION,{us}-PTS)'"),
            "-movflags",
            "+faststart",
        ])
        .arg(&file)
        .status()?;
    ensure!(result.success(), "无声概览编码失败");
    let rel = file.strip_prefix(root)?.to_str().context("概览路径无效")?;
    let media = probe_media(root, rel, false, None, true, None, false)?;
    let packets = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "packet=pts,duration",
            "-of",
            "csv=p=0",
        ])
        .arg(&file)
        .output()?;
    ensure!(
        packets.status.success() && packets.stderr.is_empty(),
        "无法核对概览时码"
    );
    let mut count = 0;
    for line in std::str::from_utf8(&packets.stdout)?.lines() {
        let (t, d) = line.split_once(',').context("概览缺少时码")?;
        ensure!(
            viewing::silent_packet(count, t.parse()?, d.parse()?, us),
            "概览时码偏移 {line}"
        );
        count += 1;
    }
    ensure!(
        media.camera_start == Some(0)
            && viewing::silent_grid(source.duration, media.duration, media.bytes, count)
            && ledger::identity(&path)? == identity,
        "概览覆盖、时长、大小或来源不符，实际 {} ns，{} 帧",
        media.duration,
        count
    );
    Ok((
        Piece {
            media,
            span: source.bounds(),
        },
        Some(tmp),
    ))
}

pub fn prepare(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
    fallback_ns: Option<i64>,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let path = ledger::safe(root, &source.path)?;
    ensure!(
        !source.silent && path.parent() == Some(root.join("Source").as_path()),
        "仅可从原片切分"
    );
    encode_window(root, source, edge, end, fallback_ns)
}

// Preview callers validate media ownership and may restrict the visible range.
pub(super) fn prepare_range(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
    fallback_ns: Option<i64>,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let out = encode_window(root, source, edge, end, fallback_ns)?;
    source.verify(root)?;
    Ok(out)
}
fn encode_window(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
    fallback_ns: Option<i64>,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let Some(mut cap) = fallback_ns else {
        return prepare_media(root, source, edge, end);
    };
    loop {
        let (_, stop) = viewing::window(edge, end, cap).context("备选切分范围无效")?;
        let (piece, tmp) = prepare_media(root, source, edge, stop)?;
        if piece.media.bytes <= viewing::fallback_bytes() {
            return Ok((piece, tmp));
        }
        cap = viewing::rejected_span(stop - edge, piece.media.bytes)
            .context("备选片段仍过大，保留断点")?;
    }
}

fn prepare_media(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    ensure!(!source.silent, "禁止从无声副本精审");
    if let Ok(result) = encode_range(root, source, edge, end, true) {
        return Ok(result);
    }
    encode_range(root, source, edge, end, false)
}
fn encode_range(
    root: &Path,
    source: &Media,
    edge: i64,
    end: i64,
    copy: bool,
) -> Result<(Piece, Option<tempfile::TempDir>)> {
    let video = source.video();
    let path = ledger::safe(root, &source.path)?;
    let initial = ledger::identity(&path)?;
    let bounds = source.bounds();
    ensure!(
        bounds.0 <= edge && edge < end && end <= bounds.1,
        "观看范围超出有效轨道"
    );
    if video
        && edge == 0
        && end == source.duration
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
    // Only an explicit excerpt or a carrier conversion requires encoding.
    let start = edge;
    let length = end - start;
    let decode_length = if video {
        length
    } else {
        viewing::listen_length(length).context("电台分片时长无效")?
    };
    let tmp = tempfile::Builder::new()
        .prefix("watch-")
        .tempdir_in(ledger::safe(root, ".tmp")?)?;
    let file = tmp
        .path()
        .join(if video { "view.mp4" } else { "radio.mp4" });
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
    .arg(&path);
    if !video {
        // A neutral carrier makes audio-only recordings acceptable to
        // Video Understanding. No camera stream from a radio is copied.
        cmd.args(["-f", "lavfi", "-i", "color=c=black:s=32x32:r=50"]);
    }
    cmd.args([
        "-t",
        &seconds(decode_length),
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
            "-movflags",
            "+faststart",
        ]);
        if copy {
            cmd.args(["-c:a", "copy", "-movie_timescale", "1000000"]);
        } else {
            cmd.args(["-c:a", "aac", "-b:a", "192k"]);
        }
    } else if copy {
        // Copy only when the neutral carrier independently decodes and
        // the edit list really starts at zero and covers the requested end.
        cmd.args([
            "-map",
            "0:a:0",
            "-map",
            "1:v:0",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "copy",
            "-movie_timescale",
            "1000000",
            "-movflags",
            "+faststart",
        ]);
    } else {
        cmd.args([
            "-map",
            "0:a:0",
            "-map",
            "1:v:0",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            // Preserve packet gaps against the original recording clock.
            "-af",
            "aresample=48000:async=1:first_pts=0:min_hard_comp=0.001",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-movie_timescale",
            "48000",
            "-movflags",
            "+faststart",
        ]);
    }
    ensure!(cmd.arg(&file).status()?.success(), "本地分片编码失败");
    let rel = file.strip_prefix(root)?.to_str().context("分片路径无效")?;
    let tail = source
        .short_audio_end
        .filter(|&t| video && t < end)
        .map(|t| t - edge);
    ensure!(tail.is_none_or(|t| t > 0), "无声片尾须向前扩展至有原声区间");
    let media = probe_media(root, rel, false, None, false, tail, false)?;
    ensure!(media.video(), "原生观看分片缺轨");
    if copy {
        let input = render::probe(&file)?;
        let audio = radio_span(&input)?;
        let target = tail.unwrap_or(length);
        ensure!(
            audio.0 == 0 && (target..=target + 25_000_000).contains(&audio.1),
            "原声包边界无法对齐"
        );
        let packets = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-select_streams",
                "a:0",
                "-read_intervals",
                "%+#1",
                "-show_entries",
                "packet=pts_time",
                "-of",
                "csv=p=0",
            ])
            .arg(&file)
            .output()?;
        let first = std::str::from_utf8(&packets.stdout)?
            .split(',')
            .next()
            .context("缺少首包")?
            .trim()
            .parse::<f64>()?;
        ensure!(
            packets.status.success() && (-0.025..=0.0).contains(&first),
            "原声包预卷超出允许范围"
        );
    }
    let actual = if video {
        media.duration
    } else {
        let audio = radio_span(&render::probe(&file)?)?;
        ensure!(audio.0 == 0, "电台分片原声起点异常");
        audio.1.min(media.duration)
    };
    let span = viewing::measured((start, end), edge, end, actual, media.bytes)
        .context("媒体无有效进展，保留断点")?;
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
    ensure!(ledger::identity(&path)? == initial, "精审期间原片改变");
    Ok((Piece { media, span }, Some(tmp)))
}
