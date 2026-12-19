//! 仅检查本地媒体。
use super::*;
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
    if !manual || tag.starts_with("live:") {
        ensure!(tag == format!("live:{id}"), "文件不属于本场回放");
    }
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
