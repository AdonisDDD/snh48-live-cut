//! Source-timed dialogue and measured sound. Independent of the camera track.
use super::{Context, Part, Path, Rate, Result, Value, ffmpeg};
use crate::{domain, plan::node};

pub(super) use crate::domain::audio::Level;

pub(super) fn measure_audio(path: &Path, parts: &[Part], rate: Rate) -> Result<Vec<Level>> {
    let mut levels = Vec::with_capacity(parts.len());
    while levels.len() < parts.len() {
        let i = levels.len();
        let meter = domain::graph::meter(&parts[i..], rate).context("连续音频帧数或时钟无效")?;
        let out = ffmpeg()
            .args(meter.logging())
            .args(meter.input.args())
            .arg(path)
            .args(meter.args())
            .output()?;
        let (lufs, peak, level) = meter
            .accept(out.status.success(), &out.stderr, parts.len(), &mut levels)
            .with_context(|| {
                format!(
                    "第 {} 段响度和真峰值测量失败或缺少有效的 EBU R128 读数",
                    i + 1
                )
            })?;
        eprintln!(
            "第 {} 段响度 {:.1} LUFS，真峰值 {:.1} dBTP，增益 {:+.1} dB，限峰 {}",
            i + 1,
            lufs as f64 / 10.,
            peak as f64 / 10.,
            level.gain as f64 / 10.,
            level.limit
        );
    }
    Ok(levels)
}

// One emphasis per utterance. Keep legacy keyword and speaker fields untouched.
pub(super) fn beats(clip: &Value) -> Result<Vec<Option<(i64, u8)>>> {
    domain::cues::assign(&node(clip))
        .context("重音强度须为 1 至 3，每句最多一次，须在保留原声内命中发言并严格递增")
}

pub(super) fn parts(clip: &Value) -> Result<Vec<(i64, i64)>> {
    domain::cues::ranges(&node(&clip["parts"])).context("原声区间无效")
}

// A technical split in uninterrupted speech must not restart the same cue.
pub(super) fn dialogue_windows(clip: &Value) -> Result<Vec<(i64, i64)>> {
    Ok(domain::dialogue::windows(&parts(clip)?))
}
