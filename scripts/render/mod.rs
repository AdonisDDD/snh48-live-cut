//! Render one plan locally. FFmpeg handles the original pictures and sound.
//! The Rust renderer paints the background, subtitles, waveform and cover.
mod scene;
pub fn available_font(root: &std::path::Path) -> bool {
    scene::fonts(root).is_ok()
}
use anyhow::{Context, Result, ensure};
#[allow(unused_imports)]
pub use scene::{Canvas, Scene, TextArea, Wave, escape};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rate(u32, u32);
impl Rate {
    fn fps(self) -> f64 {
        self.0 as f64 / self.1 as f64
    }
    fn frames(self, ns: i64) -> Result<usize> {
        let top = u128::try_from(ns)? * u128::from(self.0);
        let bottom = u128::from(self.1) * 1_000_000_000;
        ensure!(bottom > 0 && self.0 > 0, "无效帧率");
        let (n, r) = (top / bottom, top % bottom);
        crate::domain::round_frames(n.try_into()?, r.try_into()?, bottom.try_into()?)
            .context("帧数溢出")
    }
    fn midpoint(self, local: usize) -> Result<i64> {
        let top = (local as u128 * 2 + 1) * 500_000_000 * u128::from(self.1);
        Ok(i64::try_from(top / u128::from(self.0))?)
    }
}

#[derive(Debug)]
struct Layout {
    rate: Rate,
    video: Option<[u32; 4]>,
    wide: bool,
}

fn layout(probe: &Value, radio: bool, rect: &Value) -> Result<Layout> {
    if radio {
        return Ok(Layout {
            rate: Rate(20, 1),
            video: None,
            wide: false,
        });
    }
    let v = probe["streams"]
        .as_array()
        .context("缺少媒体流")?
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .context("直播缺少视频流")?;
    let mut w = v["width"].as_u64().context("没有画面宽度")?;
    let mut h = v["height"].as_u64().context("没有画面高度")?;
    if v["side_data_list"].as_array().is_some_and(|tags| {
        tags.iter()
            .any(|s| s["rotation"].as_i64().unwrap_or(0) % 180 != 0)
    }) {
        std::mem::swap(&mut w, &mut h);
    }
    let rate = ["avg_frame_rate", "r_frame_rate"]
        .iter()
        .find_map(|&key| {
            let (n, d) = v[key].as_str()?.split_once('/')?;
            let r = Rate(n.parse().ok()?, d.parse().ok()?);
            (r.fps() > 0. && r.fps() <= 240.).then_some(r)
        })
        .context("无有效原片帧率")?;
    let wide = w >= h;
    let video = if rect.is_null() {
        if wide {
            [0, 0, 1920, 900]
        } else {
            [0, 0, 608, 1080]
        }
    } else {
        serde_json::from_value::<[u32; 4]>(rect.clone()).context("video_rect 需为四个非负偶数")?
    };
    let [x, y, width, height] = video;
    ensure!(
        crate::domain::video_rect(x as usize, y as usize, width as usize, height as usize),
        "人物区域超出画布或坐标、尺寸不是偶数"
    );
    Ok(Layout {
        rate,
        video: Some(video),
        wide,
    })
}

fn parts_for(clip: &Value, duration: i64, rate: Rate) -> Result<Vec<Part>> {
    let mut parts = vec![];
    for pair in clip["parts"].as_array().context("缺少剪点")? {
        let (a, b) = crate::plan::range(pair, duration)?;
        parts.push(Part {
            start_ns: a,
            end_ns: b,
            frames: rate.frames(b - a)?,
        });
    }
    ensure!(!parts.is_empty(), "至少需要一个切片区间");
    for (i, line) in clip["lines"].as_array().into_iter().flatten().enumerate() {
        let (a, b) = (crate::plan::nanos(&line[0])?, crate::plan::nanos(&line[1])?);
        ensure!(b <= duration, "第 {} 句超出原片", i + 1);
        let mut visible = false;
        for p in &parts {
            if a >= p.end_ns || b <= p.start_ns {
                continue;
            }
            let (mut lo, mut hi) = (0, p.frames);
            while lo < hi {
                let at = lo + (hi - lo) / 2;
                if p.time(rate, at)? < a {
                    lo = at + 1
                } else {
                    hi = at
                }
            }
            if lo < p.frames && crate::domain::subtitle(a, b, p.time(rate, lo)?) {
                visible = true;
                break;
            }
        }
        ensure!(visible, "第 {} 句没有可显示帧，请调整字幕或剪点", i + 1);
    }
    Ok(parts)
}
impl Part {
    fn time(&self, rate: Rate, local: usize) -> Result<i64> {
        crate::domain::source_time(
            self.start_ns,
            self.end_ns,
            rate.midpoint(local)?,
            local,
            self.frames,
        )
        .context("帧位置无效")
    }
}
fn duration_ns(data: &Value) -> Result<i64> {
    crate::plan::nanos(&serde_json::from_str(
        data["format"]["duration"]
            .as_str()
            .context("缺少原片时长")?,
    )?)
}
pub fn preflight(path: &Path, radio: bool, clips: &[Value]) -> Result<()> {
    let data = probe(path)?;
    let duration = duration_ns(&data)?;
    ensure!(
        data["streams"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v["codec_type"] == "audio")),
        "原片缺少音频"
    );
    for clip in clips {
        let layout = layout(&data, radio, &clip["art"]["video_rect"])?;
        parts_for(clip, duration, layout.rate)?;
        cover_at(clip, radio, duration)?;
    }
    Ok(())
}
fn cover_at(clip: &Value, radio: bool, duration: i64) -> Result<f64> {
    let at = if radio {
        None
    } else {
        clip.get("cover_at").map(crate::plan::nanos).transpose()?
    };
    ensure!(
        crate::domain::cover_valid(radio, at, duration),
        "真人封面请先选帧并填写原片范围内的 cover_at"
    );
    Ok(at.unwrap_or_default() as f64 / 1e9)
}
pub fn scene_check(probe: &Value, meta: &Value, clip: &Value) -> Result<()> {
    let layout = layout(probe, meta["radio"] == true, &clip["art"]["video_rect"])?;
    let total = parts_for(clip, duration_ns(probe)?, layout.rate)?
        .iter()
        .try_fold(0, |base, p| crate::domain::extend(base, p.frames))
        .context("总帧数超出范围")?;
    for cover in [true, false] {
        let c = Canvas {
            meta,
            clip,
            wide: layout.wide,
            video: layout.video,
            cover,
            peaks: &[0; 144],
            accent: meta["color"]["main"].as_str().context("缺少主色")?,
            total,
            fps: layout.rate.fps(),
        };
        scene::design(&c)?;
    }
    Ok(())
}
pub(crate) fn probe(path: &Path) -> Result<Value> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_streams",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()?;
    ensure!(out.status.success(), "无法读取媒体信息");
    Ok(serde_json::from_slice(&out.stdout)?)
}

fn ffmpeg() -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-n"]);
    cmd
}

struct Part {
    start_ns: i64,
    end_ns: i64,
    frames: usize,
}

impl Part {
    fn input(&self, cmd: &mut Command, path: &Path) -> Result<String> {
        let (start, length) =
            crate::domain::media_window(self.start_ns, self.end_ns).context("原声区间无效")?;
        let length = format!("{length}us");
        cmd.args([
            "-ss",
            &format!("{start}us"),
            "-t",
            &length,
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path);
        Ok(length)
    }
}

fn waveform(path: &Path, parts: &[Part], fps: f64) -> Result<Vec<u8>> {
    let mut samples = Vec::new();
    for part in parts {
        let mut cmd = ffmpeg();
        let limit = part.input(&mut cmd, path)?;
        let duration = part.frames as f64 / fps;
        let out = cmd
            .args([
                "-af",
                &format!("atrim=duration={limit},aresample=8000,apad,atrim=duration={duration}"),
            ])
            .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"])
            .output()?;
        ensure!(
            out.status.success() && !out.stdout.is_empty(),
            "选段缺少可用音频"
        );
        samples.extend(
            out.stdout
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b).unsigned_abs()),
        );
    }
    let peaks: Vec<_> = (0..144)
        .map(|n| {
            let (first, last) = crate::domain::bin(n, samples.len(), 144);
            *samples[first..last].iter().max().unwrap_or(&0)
        })
        .collect();
    let max = (*peaks.iter().max().unwrap()).max(1) as f32;
    Ok(peaks
        .iter()
        .map(|p| (100. * (*p as f32 / max).powf(0.7)).round() as u8)
        .collect())
}

fn cover(
    path: &Path,
    time: f64,
    background: &[u8],
    rect: Option<[u32; 4]>,
    output: &Path,
) -> Result<()> {
    let mut cmd = ffmpeg();
    raw_input(&mut cmd, Rate(1, 1));
    if let Some([x, y, w, h]) = rect {
        cmd.args([
            "-ss",
            &time.to_string(),
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path);
        // A fractional seek can leave the first decoded picture after t=0.
        // Align it with the single poster frame before overlaying.
        let graph = format!(
            "[1:V:0]trim=end_frame=1,setpts=PTS-STARTPTS,{}[still];[0:v][still]overlay={x}:{y}:shortest=1[out]",
            fit(w, h)
        );
        cmd.args(["-filter_complex", &graph, "-map", "[out]"]);
    }
    cmd.args(["-frames:v", "1", "-q:v", "2", "-pix_fmt", "yuvj444p"])
        .arg(output);
    stream(cmd, |input| Ok(input.write_all(background)?))?;
    ensure!(output.is_file(), "无法取得封面帧");
    Ok(())
}

fn stream(
    mut cmd: Command,
    write: impl FnOnce(&mut std::process::ChildStdin) -> Result<()>,
) -> Result<()> {
    let mut process = cmd
        .stdin(Stdio::piped())
        .spawn()
        .context("无法启动 FFmpeg")?;
    let mut input = process.stdin.take().unwrap();
    let result = write(&mut input);
    drop(input);
    let status = process.wait()?;
    result?;
    ensure!(status.success(), "FFmpeg 编码失败");
    Ok(())
}

fn raw_input(cmd: &mut Command, rate: Rate) {
    cmd.args([
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        "1920x1080",
        "-framerate",
        &format!("{}/{}", rate.0, rate.1),
        "-i",
        "pipe:0",
    ]);
}

fn fit(w: u32, h: u32) -> String {
    format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"
    )
}

fn encoder(path: &Path, parts: &[Part], layout: &Layout, output: &Path) -> Result<Command> {
    let mut cmd = ffmpeg();
    let mut graph = Vec::new();
    let mut audio = String::new();
    let mut video = String::new();
    let Rate(n, d) = layout.rate;
    for (i, part) in parts.iter().enumerate() {
        let frames = part.frames;
        let duration = frames as f64 / layout.rate.fps();
        let limit = part.input(&mut cmd, path)?;
        if let Some([_, _, w, h]) = layout.video {
            graph.push(format!("[{i}:V:0]trim=duration={limit},setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop=2,fps={n}/{d},{},trim=end_frame={frames},settb={d}/{n},setpts=N[v{i}]",fit(w,h)));
            video += &format!("[v{i}]");
        }
        // Trim each sound segment to the actual number of video frames.
        graph.push(format!("[{i}:a:0]atrim=duration={limit},aresample=48000,apad,atrim=duration={duration},asetpts=PTS-STARTPTS,afade=t=in:d=0.045,afade=t=out:st={}:d=0.075[a{i}]",(duration-0.075).max(0.)));
        audio += &format!("[a{i}]");
    }
    let count = parts.len();
    graph.push(format!("{audio}concat=n={count}:v=0:a=1[sound]"));
    raw_input(&mut cmd, layout.rate);
    graph.push(format!("[{count}:v]format=yuv420p[paper]"));
    if let Some([x, y, _, _]) = layout.video {
        // concat uses microseconds. Return to the canvas frame clock before
        // overlay so rounding at the last frame cannot shorten a multi-cut.
        graph.push(format!(
            "{video}concat=n={count}:v=1:a=0,settb={d}/{n},setpts=N[face]"
        ));
        graph.push(format!("[paper][face]overlay={x}:{y}:shortest=1[out]"));
    } else {
        graph.push("[paper]null[out]".into());
    }
    cmd.args([
        "-filter_complex",
        &graph.join(";"),
        "-map",
        "[out]",
        "-map",
        "[sound]",
        "-c:v",
        "libx264",
        "-enc_time_base:v",
        &format!("{d}:{n}"),
        "-video_track_timescale",
        &n.to_string(),
        "-fps_mode:v",
        "passthrough",
        "-preset",
        "veryfast",
        "-crf",
        "17",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
    ])
    .arg(output);
    Ok(cmd)
}

fn validate(path: &Path, frames: usize, rate: Rate) -> Result<()> {
    let data = probe(path)?;
    let v = &data["streams"][0];
    let a = &data["streams"][1];
    ensure!(
        v["width"] == 1920
            && v["height"] == 1080
            && v["codec_name"] == "h264"
            && a["codec_name"] == "aac"
            && v["nb_frames"].as_str().and_then(|x| x.parse().ok()) == Some(frames),
        "成片规格或帧数不符，目标 {frames} 帧，实际 {} 帧，目标帧率 {}/{}，实际 {}",
        v["nb_frames"],
        rate.0,
        rate.1,
        v["avg_frame_rate"]
    );
    let (n, d) = v["avg_frame_rate"]
        .as_str()
        .and_then(|s| s.split_once('/'))
        .context("缺少成片帧率")?;
    let (n, d) = (n.parse::<u32>()?, d.parse::<u32>()?);
    ensure!(
        n > 0 && d > 0 && u64::from(n) * u64::from(rate.1) == u64::from(d) * u64::from(rate.0),
        "成片帧率不符，目标 {}/{}，实际 {n}/{d}",
        rate.0,
        rate.1
    );
    for s in [v, a] {
        let t: f64 = s["duration"].as_str().context("缺少成片时长")?.parse()?;
        ensure!(
            (t - frames as f64 / rate.fps()).abs() <= 0.06,
            "成片时长不符"
        );
    }
    Ok(())
}

pub fn rounded_duration(ns: i64, fps: &str) -> Result<f64> {
    let (n, d) = fps.split_once('/').context("缺少帧率")?;
    let rate = Rate(n.parse()?, d.parse()?);
    Ok(rate.frames(ns)? as f64 / rate.fps())
}
pub fn sample(root: &Path, meta: &Value, path: &Path, time: f64, out: &Path) -> Result<()> {
    let radio = meta["radio"] == true;
    let data = if radio { Value::Null } else { probe(path)? };
    let layout = layout(&data, radio, &Value::Null)?;
    let fonts = scene::fonts(root)?;
    let clip = serde_json::json!({"title":"设计预览","art":{"topic":"设计预览"},"parts":[[0,10]],"lines":[[0,10,"今天过得怎么样","今天"]]});
    let peaks = (0..180)
        .map(|i| (40 + (i * 37) % 160) as u8)
        .collect::<Vec<_>>();
    let mut ctx = Canvas {
        meta,
        clip: &clip,
        wide: layout.wide,
        video: layout.video,
        cover: true,
        peaks: &peaks,
        accent: meta["color"]["main"].as_str().context("请先设置应援色")?,
        total: 200,
        fps: 20.,
    };
    cover(
        path,
        time,
        scene::paint(&ctx, &fonts, "今天过得怎么样")?.data(),
        ctx.video,
        &out.join("封面.jpg"),
    )?;
    ctx.cover = false;
    let mut painter = scene::Painter::new(&ctx, &fonts)?;
    cover(
        path,
        time,
        painter.frame(&ctx, 100, 0, 5_000_000_000)?,
        ctx.video,
        &out.join("正片.jpg"),
    )
}
pub fn run(
    root: &Path,
    plan: &Value,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    render_to(root, plan, false, before_publish)
}
pub fn local_clip(
    root: &Path,
    plan: &Value,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    ensure!(
        plan["clips"].as_array().is_some_and(|c| c.len() == 1),
        "本地每次只提交一条"
    );
    render_to(root, plan, true, before_publish)
}
fn render_to(
    root: &Path,
    plan: &Value,
    flat: bool,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let root = root.canonicalize()?;
    let meta = &plan["source"];
    let path = root.join(meta["path"].as_str().context("缺少原片")?);
    if let Some(asset) = meta["design"]["cover_asset"].as_str() {
        ensure!(
            crate::ledger::safe(&root, asset)?.is_file(),
            "指定的封面资源缺失"
        );
    }
    let dest = crate::ledger::safe(&root, plan["target"].as_str().context("缺少输出目录")?)?;
    ensure!(
        path.canonicalize()? == path && path.parent() == Some(&root.join("Source")),
        "原片目录异常"
    );
    let parent = dest.parent().context("缺少导出目录")?;
    ensure!(
        !dest.try_exists()? && parent.starts_with(root.join("Export")),
        "导出路径无效或已存在"
    );
    fs::create_dir_all(parent)?;
    ensure!(parent.canonicalize()? == parent, "导出目录异常");
    fs::create_dir_all(root.join(".tmp"))?;
    let tmp = tempfile::tempdir_in(root.join(".tmp"))?;
    let data = probe(&path)?;
    let fonts = scene::fonts(&root)?;
    let radio = meta["radio"] == true;
    for (index, clip) in plan["clips"]
        .as_array()
        .context("缺少片段")?
        .iter()
        .enumerate()
    {
        let number = plan["ordinal"]
            .as_u64()
            .filter(|&n| n > 0)
            .unwrap_or(index as u64 + 1);
        let title = clip["title"].as_str().context("缺少标题")?.trim();
        let folder = tmp.path().join(if flat {
            "clip".into()
        } else {
            format!("{number:02}-{title}")
        });
        fs::create_dir(&folder)?;
        let layout = layout(&data, radio, &clip["art"]["video_rect"])?;
        let fps = layout.rate.fps();
        let parts = parts_for(clip, duration_ns(&data)?, layout.rate)?;
        let total = parts
            .iter()
            .try_fold(0, |base, p| crate::domain::extend(base, p.frames))
            .context("总帧数超出范围")?;
        let peaks = if radio {
            waveform(&path, &parts, fps)?
        } else {
            vec![]
        };
        let mut ctx = Canvas {
            meta,
            clip,
            wide: layout.wide,
            video: layout.video,
            cover: true,
            peaks: &peaks,
            accent: meta["color"]["main"].as_str().context("缺少成员应援色")?,
            total,
            fps,
        };
        let instant = cover_at(clip, radio, duration_ns(&data)?)?;
        let poster = scene::paint(&ctx, &fonts, title)?;
        cover(
            &path,
            instant,
            poster.data(),
            ctx.video,
            &folder.join("封面.jpg"),
        )?;
        ctx.cover = false;
        let output = folder.join("视频.mp4");
        let mut painter = scene::Painter::new(&ctx, &fonts)?;
        stream(encoder(&path, &parts, &layout, &output)?, |input| {
            let mut base = 0;
            for (i, part) in parts.iter().enumerate() {
                for local in 0..part.frames {
                    let at = part.time(layout.rate, local)?;
                    let frame = crate::domain::frame(base, part.frames, local)
                        .context("片段帧号超出范围")?;
                    input.write_all(painter.frame(&ctx, frame, i, at)?)?;
                }
                base = crate::domain::extend(base, part.frames).context("总帧数超出范围")?;
            }
            Ok(())
        })?;
        validate(&output, total, layout.rate)?;
        for path in [&output, &folder.join("封面.jpg")] {
            let decode = ffmpeg()
                .args(["-xerror", "-protocol_whitelist", "file", "-i"])
                .arg(path)
                .args(["-map", "0:v", "-map", "0:a?", "-f", "null", "-"])
                .output()?;
            ensure!(decode.status.success(), "完整解码检查失败");
        }
        let cover = probe(&folder.join("封面.jpg"))?;
        ensure!(
            cover["streams"][0]["width"] == 1920 && cover["streams"][0]["height"] == 1080,
            "封面尺寸异常"
        );
    }
    let staging = if flat {
        tmp.path().join("clip")
    } else {
        tmp.path().to_owned()
    };
    before_publish(&staging)?;
    crate::ledger::publish_directory(&root, &staging, &dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    // A 50 ms selection must occupy one 200 ms frame. The remaining 150 ms
    // must never be sourced from the following tone or white picture.
    #[test]
    fn subframe_cut_excludes_outside_samples() -> Result<()> {
        let temp = tempfile::tempdir_in(Path::new(crate::ROOT).join(".tmp"))?;
        let source = temp.path().join("markers.mkv");
        let output = temp.path().join("cut.mp4");
        let made = ffmpeg()
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=c=black:s=160x90:r=5:d=1,drawbox=c=white:t=fill:enable='gte(t,0.2)'",
                "-f",
                "lavfi",
                "-i",
                r"aevalsrc=0.7*sin(2*PI*440*t)*gte(t\,0.1):s=48000:d=1",
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&source)
            .status()?;
        assert!(made.success());
        let peak = |path: &Path| -> Result<u16> {
            let pcm = ffmpeg()
                .arg("-i")
                .arg(path)
                .args(["-map", "0:a", "-ac", "1", "-f", "s16le", "-"])
                .output()?;
            ensure!(
                pcm.status.success() && pcm.stdout.len() >= 18000,
                "未解出完整音频"
            );
            pcm.stdout
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b).unsigned_abs())
                .max()
                .context("音频为空")
        };
        let white = |path: &Path| -> Result<u8> {
            let pixels = ffmpeg()
                .arg("-i")
                .arg(path)
                .args(["-vf", "scale=16:9,format=gray", "-f", "rawvideo", "-"])
                .output()?;
            ensure!(pixels.status.success(), "解码失败");
            pixels.stdout.into_iter().max().context("画面为空")
        };
        assert!(peak(&source)? > 10000 && white(&source)? > 230);
        let layout = Layout {
            rate: Rate(5, 1),
            video: Some([0, 0, 1920, 1080]),
            wide: true,
        };
        let parts = parts_for(&json!({"parts":[[0,0.05]]}), 1_000_000_000, layout.rate)?;
        assert_eq!(waveform(&source, &parts, layout.rate.fps())?, vec![0; 144]);
        stream(encoder(&source, &parts, &layout, &output)?, |input| {
            Ok(input.write_all(&vec![0; 1920 * 1080 * 4])?)
        })?;
        validate(&output, 1, layout.rate)?;
        assert!(peak(&output)? <= 2 && white(&output)? < 10);
        Ok(())
    }
    #[test]
    fn fractional_clock_survives_concatenation() -> Result<()> {
        assert_eq!(Rate(5, 1).frames(500_000_000)?, 2);
        assert_eq!(Rate(5, 1).frames(700_000_000)?, 4);
        assert_eq!(crate::domain::round_frames(usize::MAX, 2, 3), None);
        let layout = Layout {
            rate: Rate(73_031_500, 3_652_191),
            video: Some([0, 0, 608, 1080]),
            wide: false,
        };
        let parts = parts_for(
            &json!({"parts":[[0,0.5],[1,1.7]]}),
            2_000_000_000,
            layout.rate,
        )?;
        let cmd = encoder(
            Path::new("source.mp4"),
            &parts,
            &layout,
            Path::new("out.mp4"),
        )?;
        let args: Vec<_> = cmd.get_args().map(|s| s.to_string_lossy()).collect();
        assert!(
            args.iter()
                .any(|s| s.contains("concat=n=2:v=1:a=0,settb=3652191/73031500,setpts=N"))
        );
        assert!(
            args.windows(2)
                .any(|a| a == ["-video_track_timescale", "73031500"])
        );
        assert!(
            args.windows(2)
                .any(|a| a == ["-enc_time_base:v", "3652191:73031500"])
        );
        Ok(())
    }
    #[test]
    fn rotation_frame_rate_and_bounds() -> Result<()> {
        for (turn, rect) in [(0, [0, 0, 1920, 900]), (90, [0, 0, 608, 1080])] {
            let data = json!({"streams":[{"codec_type":"video","width":1920,"height":1080,
                "avg_frame_rate":"30000/1001","side_data_list":[{"rotation":turn}]}]});
            let src = layout(&data, false, &Value::Null)?;
            assert_eq!(src.rate, Rate(30000, 1001));
            assert_eq!(src.video, Some(rect));
            assert_eq!(
                layout(&data, false, &json!([100, 50, 1520, 840]))?.video,
                Some([100, 50, 1520, 840])
            );
            assert!(layout(&data, false, &json!([100, 100, 1920, 1080])).is_err());
            assert!(layout(&data, false, &json!([1, 0, 600, 1080])).is_err());
        }
        assert_eq!(layout(&Value::Null, true, &Value::Null)?.rate, Rate(20, 1));
        Ok(())
    }
}
