//! 只检查本地媒体和已取得的清单，不发起网络请求。
use super::*;
#[allow(dead_code)]
#[derive(Debug)]
pub(crate) struct Live {
    pub(crate) id: i64,
    pub(crate) start: DateTime<FixedOffset>,
    pub(crate) team: String,
    pub(crate) radio: bool,
    pub(crate) uid: Option<i64>,
    pub(crate) title: String,
    pub(crate) seconds: Option<i64>,
}

#[allow(dead_code)]
impl Live {
    pub(crate) fn filename(&self, name: &str, index: usize) -> String {
        format!(
            "{}_{}_{}_{index:02}.mp4",
            self.team,
            self.start.format("%Y%m%d"),
            name
        )
    }
}

pub(crate) fn inspect(
    path: &Path,
    id: i64,
    seconds: Option<i64>,
    manual: bool,
    radio: bool,
) -> Result<f64> {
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
    let actual = probe["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .context("缺少时长")?;
    ensure!(actual.is_finite() && actual > 0.0, "无效时长");
    let streams = probe["streams"].as_array().context("缺少媒体流")?;
    ensure!(
        streams.iter().any(|s| s["codec_type"] == "audio"),
        "缺少音频流"
    );
    ensure!(
        radio
            || streams
                .iter()
                .any(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1),
        "直播缺少视频流"
    );
    if let Some(expected) = seconds {
        ensure!(
            (actual - expected as f64).abs() <= 2.0,
            "文件与回放时长不符"
        );
    }
    Ok(actual)
}

#[allow(dead_code)]
pub(crate) struct Verified {
    pub bytes: u64,
    pub duration_ms: i64,
    pub playlist_ms: i64,
    pub segments: usize,
}

// 仅接受已结束、每个分片均有时长的媒体清单。主清单、直播中清单和缺片清单不能作证。
#[allow(dead_code)]
pub(crate) fn verify_playlist(text: &str, actual: f64, bytes: u64) -> Result<Verified> {
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    ensure!(lines.next() == Some("#EXTM3U"), "媒体清单格式错误");
    let mut pending = None;
    let mut total = 0.0;
    let mut segments = 0;
    let mut ended = false;
    for line in lines {
        ensure!(!ended, "媒体清单结束后仍有内容");
        if let Some(t) = line.strip_prefix("#EXTINF:") {
            ensure!(pending.is_none(), "缺失分片地址");
            let n = t.split(',').next().unwrap_or_default().parse::<f64>()?;
            ensure!(n.is_finite() && n > 0.0, "分片时长无效");
            pending = Some(n);
        } else if line == "#EXT-X-ENDLIST" {
            ended = true;
        } else if line.starts_with("#EXT-X-STREAM-INF")
            || line == "#EXT-X-GAP"
            || line.starts_with("#EXT-X-SKIP:")
        {
            bail!("主清单或缺片清单无法用于时长核验");
        } else if !line.starts_with('#') {
            total += pending.take().context("缺失分片时长")?;
            segments += 1;
        }
    }
    ensure!(
        domain::complete_playlist(ended, pending.is_some(), segments),
        "媒体清单不完整"
    );
    // 长回放的 EXTINF 可能有毫秒级累积偏差。上限保持在四秒内。
    let tolerance = (total * 0.0005_f64).clamp(0.5, 4.0);
    ensure!(
        (total - actual).abs() <= tolerance,
        "下载文件与分片总时长不符"
    );
    Ok(Verified {
        bytes,
        duration_ms: (actual * 1000.0).round() as i64,
        playlist_ms: (total * 1000.0).round() as i64,
        segments,
    })
}

#[test]
fn playlist_duration_requires_complete_vod() {
    let vod =
        "#EXTM3U\n#EXTINF:3.4,\na.ts\n#EXT-X-DISCONTINUITY\n#EXTINF:4.1,\nb.ts\n#EXT-X-ENDLIST";
    let verified = verify_playlist(vod, 7.51, 500).unwrap();
    assert_eq!((verified.segments, verified.playlist_ms), (2, 7500));
    assert!(verify_playlist(vod, 3.4, 200).is_err());
    for tag in ["#EXT-X-GAP", "", "#EXT-X-SKIP:SKIPPED-SEGMENTS=1"] {
        assert!(verify_playlist(&vod.replace("#EXT-X-ENDLIST", tag), 7.5, 500).is_err());
    }
    assert!(verify_playlist(&vod.replace("b.ts", ""), 7.5, 500).is_err());
    assert!(
        verify_playlist(
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1000\nother.m3u8",
            7.5,
            500
        )
        .is_err()
    );
}
