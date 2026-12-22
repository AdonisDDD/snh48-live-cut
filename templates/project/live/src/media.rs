//! 只检查本地媒体和已取得的清单，不发起网络请求。
use super::*;
pub(crate) type Live = domain::listing::Record<DateTime<FixedOffset>>;

#[allow(dead_code)]
impl Live {
    pub(crate) fn position(&self) -> domain::listing::Slot {
        domain::listing::position(
            self,
            self.start.date_naive().to_epoch_days(),
            self.start.timestamp(),
            self.start.timestamp_subsec_nanos(),
        )
    }
    pub(crate) fn filename(&self, name: &str, index: usize) -> String {
        use chrono::Datelike;
        domain::listing::filename(
            &self.team,
            name,
            index,
            self.start.year(),
            self.start.month(),
            self.start.day(),
        )
    }
}

pub(crate) fn inspect(
    path: &Path,
    id: i64,
    seconds: Option<i64>,
    manual: bool,
    radio: bool,
) -> Result<i64> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "format=duration:format_tags=comment:stream=codec_type:stream_disposition=attached_pic",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .context("无法启动 ffprobe")?;
    ensure!(output.status.success(), "媒体文件不可读");
    let probe: Value = serde_json::from_slice(&output.stdout)?;
    let tag = probe["format"]["tags"]["comment"]
        .as_str()
        .unwrap_or_default();
    ensure!(
        domain::media_owner(
            manual,
            tag.starts_with(MEDIA_TAG),
            tag == format!("{MEDIA_TAG}{id}")
        ),
        "文件不属于本场回放"
    );
    let actual_ns = probe["format"]["duration"]
        .as_str()
        .and_then(|s| domain::codec::parse_ns(s.as_bytes()))
        .context("缺少时长")?;
    ensure!(actual_ns > 0, "无效时长");
    let streams = probe["streams"].as_array().context("缺少媒体流")?;
    ensure!(
        streams.iter().any(|s| s["codec_type"] == "audio"),
        "缺少音频流"
    );
    ensure!(
        radio || domain::probe::video(plan::node(&probe["streams"]).rows()).is_some(),
        "直播缺少视频流"
    );
    if let Some(expected) = seconds {
        ensure!(
            domain::playlist::within_seconds(actual_ns, expected),
            "文件与回放时长不符"
        );
    }
    Ok(actual_ns)
}

pub(crate) use domain::playlist::Verified;

// A deterministic 480 Hz mono fixture. The caller still reads the real
// container through ffprobe, independently of the sample generator.
#[cfg(test)]
pub(crate) fn tone(path: &Path, samples: u16) -> std::io::Result<()> {
    let bytes = u32::from(samples) * 2;
    let mut wav = b"RIFF".to_vec();
    wav.extend((bytes + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(48_000u32.to_le_bytes());
    wav.extend(96_000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for n in 0..samples {
        wav.extend(domain::pcm::encode(if n % 100 < 50 { 1448 } else { -1448 }));
    }
    std::fs::write(path, wav)
}

// 仅接受已结束、每个分片均有时长的媒体清单。主清单、直播中清单和缺片清单不能作证。
#[allow(dead_code)]
fn vod_lines(text: &str) -> Result<(&str, Vec<&[u8]>, domain::playlist::Tags<'static>)> {
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    let header = lines.next().context("缺少清单头")?;
    let tags = domain::playlist::tags();
    let lines = lines.map(str::as_bytes).collect::<Vec<_>>();
    Ok((header, lines, tags))
}
#[allow(dead_code)]
pub(crate) fn playlist(text: &str) -> Result<domain::playlist::State> {
    let (header, lines, tags) = vod_lines(text)?;
    domain::playlist::parse(header, &lines, &tags).context("媒体清单不完整或分片时长无效")
}

#[allow(dead_code)]
pub(crate) fn verify_playlist(text: &str, actual_ns: i64, bytes: u64) -> Result<Verified> {
    let (header, lines, tags) = vod_lines(text)?;
    domain::playlist::verify(header, &lines, &tags, actual_ns, bytes)
        .context("媒体清单不完整、分片时长无效或下载文件与分片总时长不符")
}
