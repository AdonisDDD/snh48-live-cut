//! Render one plan locally. FFmpeg handles the original pictures and sound.
//! The Rust renderer paints the background, subtitles, waveform and cover.
mod chapters;
mod dynamics;
mod marks;
mod progression;
mod scene;
pub fn available_font(root: &std::path::Path) -> bool {
    scene::fonts(root).is_ok()
}
use anyhow::{Context, Result, ensure};
pub use chapters::validate as validate_chapters;
#[allow(unused_imports)]
pub use chapters::{chapter, reactions, story};
pub(crate) use marks::revise_marks;
pub use scene::portrait_signature;
#[allow(unused_imports)]
pub use scene::{Canvas, Scene, TextArea, Wave, escape};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use crate::domain::{Part, Rate, clock, graph, probe::Layout};

impl Rate {
    fn fps(self) -> f64 {
        self.0 as f64 / self.1 as f64
    }
}

fn layout(probe: &Value, radio: bool, rect: &Value) -> Result<Layout> {
    crate::domain::probe::read(&crate::plan::node(probe), radio, &crate::plan::node(rect))
        .map_err(anyhow::Error::msg)
}

pub(crate) fn features<'a>(
    data: &Value,
    meta: &'a Value,
    clip: &'a Value,
) -> Result<(scene::Features<'a>, Rate)> {
    let radio = meta["radio"].as_bool().context("缺少节目类型")?;
    let layout = layout(data, radio, &clip["art"]["video_rect"])?;
    Ok((
        scene::features(meta, clip, radio, layout.wide)?,
        layout.rate,
    ))
}

// Use the same independently rounded parts and frame centres as the painter.
pub(crate) fn shot_frames(clip: &Value, rate: Rate) -> Result<Vec<Vec<usize>>> {
    let cuts = dynamics::parts(clip)?;
    let board = &clip["storyboard"];
    let doc = crate::plan::project(board, |s| s);
    match crate::domain::director::check(&doc, &cuts, &crate::domain::tree::Node::Absent, false) {
        Some(0) => {
            anyhow::bail!("请填写 storyboard.intent 和与每个剪段对应的 storyboard.parts 分镜组")
        }
        Some(i) => anyhow::bail!(
            "第 {i} 段分镜须从剪段起点开始，at 在段内严格递增，逐镜填写 source、purpose、treatment"
        ),
        None => (),
    }
    let mut base = 0;
    let mut result = Vec::new();
    for (i, (a, b)) in cuts.into_iter().enumerate() {
        let p = clock::part(a, b, i64::MAX, rate).context("分镜剪段时钟无效")?;
        let shots = board["parts"][i].as_array().context("缺少分镜组")?;
        let mut starts = Vec::new();
        for (j, shot) in shots.iter().enumerate() {
            let t = crate::plan::nanos(&shot["at"])?;
            let end = shots
                .get(j + 1)
                .map(|x| crate::plan::nanos(&x["at"]))
                .transpose()?
                .unwrap_or(b);
            let f = clock::first_visible(&p, rate, t, end)
                .flatten()
                .with_context(|| format!("第 {} 段第 {} 镜没有可显示帧", i + 1, j + 1))?;
            starts.push(crate::domain::frame(base, p.frames, f).context("分镜帧位置溢出")?);
        }
        result.push(starts);
        base = crate::domain::extend(base, p.frames).context("分镜总帧数溢出")?;
    }
    Ok(result)
}

fn parts_for(clip: &Value, duration: i64, rate: Rate) -> Result<Vec<Part>> {
    let mut parts = vec![];
    for pair in clip["parts"].as_array().context("缺少剪点")? {
        let (a, b) = crate::plan::range(pair, duration)?;
        parts.push(clock::part(a, b, duration, rate).context("无效时长、帧率或帧时钟溢出")?);
    }
    ensure!(!parts.is_empty(), "至少需要一个切片区间");
    for (i, line) in clip["lines"].as_array().into_iter().flatten().enumerate() {
        let (a, b) = (crate::plan::nanos(&line[0])?, crate::plan::nanos(&line[1])?);
        ensure!(b <= duration, "第 {} 句超出原片", i + 1);
        ensure!(
            clock::any_visible(&parts, rate, a, b),
            "第 {} 句没有可显示帧，请调整字幕或剪点",
            i + 1
        );
    }
    Ok(parts)
}
impl Part {
    fn time(&self, rate: Rate, local: usize) -> Result<i64> {
        clock::time(self, rate, local).context("帧位置无效")
    }
}
fn duration_ns(data: &Value, radio: bool) -> Result<i64> {
    if radio {
        return Ok(crate::watch_media::radio_span(data)?.1);
    }
    crate::plan::nanos(&serde_json::from_str(
        data["format"]["duration"]
            .as_str()
            .context("缺少原片时长")?,
    )?)
}
pub fn preflight(path: &Path, radio: bool, clips: &[Value]) -> Result<Value> {
    let data = probe(path)?;
    let duration = duration_ns(&data, radio)?;
    ensure!(
        data["streams"]
            .as_array()
            .is_some_and(|s| s.iter().any(|v| v["codec_type"] == "audio")),
        "原片缺少音频"
    );
    for clip in clips {
        let layout = layout(&data, radio, &clip["art"]["video_rect"])?;
        parts_for(clip, duration, layout.rate)?;
        cover_at(
            clip,
            crate::domain::art::format(radio, layout.wide),
            duration,
        )?;
    }
    Ok(data)
}
fn cover_at(clip: &Value, format: crate::domain::art::Format, duration: i64) -> Result<f64> {
    let radio = format == crate::domain::art::Format::Radio;
    ensure!(
        crate::domain::art::video_fields(format, &crate::plan::project(clip, |s| s)),
        "电台省略 cover_at 和 art.video_rect。直播请核对两个字段的位置"
    );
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
pub fn scene_check(root: &Path, probe: &Value, meta: &Value, clip: &Value) -> Result<()> {
    let layout = layout(probe, meta["radio"] == true, &clip["art"]["video_rect"])?;
    let total = parts_for(
        clip,
        duration_ns(probe, meta["radio"] == true)?,
        layout.rate,
    )?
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
        if cover && scene::pinned(&c) {
            scene::verify_portrait(&c, &scene::fonts(root)?)?;
        }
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
            "format=duration,start_time,format_name:format_tags=title",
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

impl Part {
    fn input(&self, cmd: &mut Command, path: &Path) -> Result<String> {
        let input = graph::input(self).context("原声区间无效")?;
        cmd.args(input.args()).arg(path);
        Ok(input.length)
    }
}

// Feed the waveform and the encoder the same pre-AAC audio.
fn waveform(
    path: &Path,
    parts: &[Part],
    rate: Rate,
    levels: &[dynamics::Level],
) -> Result<Vec<u8>> {
    let mut samples = Vec::new();
    ensure!(parts.len() == levels.len(), "缺少波形对应的音频测量");
    for (i, part) in parts.iter().enumerate() {
        let mut cmd = ffmpeg();
        part.input(&mut cmd, path)?;
        let sound = graph::sound(parts, i, rate, levels[i]).context("波形选段或时钟无效")?;
        let out = cmd
            .args(["-af", &sound])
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
                .map(|b| crate::domain::pcm::decode(b[0], b[1]).unsigned_abs()),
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
    still(path, time, background, rect, output, None)
}

fn still(
    path: &Path,
    time: f64,
    background: &[u8],
    rect: Option<[u32; 4]>,
    output: &Path,
    cut: Option<(&Part, Rate, usize)>,
) -> Result<()> {
    let mut cmd = ffmpeg();
    raw_input(&mut cmd, Rate(1, 1));
    if let Some([x, y, w, h]) = rect {
        let filters = if let Some((part, rate, local)) = cut {
            let limit = part.input(&mut cmd, path)?;
            format!(
                "{},trim=start_frame={local}:end_frame={},setpts=PTS-STARTPTS",
                graph::camera(&limit, part.frames, rate, w, h),
                local + 1
            )
        } else {
            cmd.args([
                "-ss",
                &time.to_string(),
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(path);
            format!("trim=end_frame=1,setpts=PTS-STARTPTS,{}", graph::fit(w, h))
        };
        // A fractional seek can leave the first decoded picture after t=0.
        // Align it with the single poster frame before overlaying.
        let graph = format!("[1:V:0]{filters}[still];[0:v][still]overlay={x}:{y}:shortest=1[out]");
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
    cmd.args(graph::raw(&graph::framerate(rate)));
}

struct EncoderTarget<'a> {
    file: &'a Path,
    title: Option<&'a str>,
}

impl<'a, P: AsRef<Path> + ?Sized> From<&'a P> for EncoderTarget<'a> {
    fn from(path: &'a P) -> Self {
        Self {
            file: path.as_ref(),
            title: None,
        }
    }
}

fn encoder<'a>(
    path: &Path,
    parts: &[Part],
    layout: &Layout,
    output: impl Into<EncoderTarget<'a>>,
    levels: &[dynamics::Level],
) -> Result<Command> {
    let EncoderTarget { file, title } = output.into();
    let plan = graph::compile(parts, layout.rate, levels, layout.video)
        .context("音频测量、剪点数量或滤镜时钟无效")?;
    let mut cmd = ffmpeg();
    for part in parts {
        part.input(&mut cmd, path)?;
    }
    raw_input(&mut cmd, layout.rate);
    cmd.args(plan.args());
    if let Some(t) = title {
        cmd.arg("-metadata")
            .arg(crate::domain::headline::metadata(t));
    }
    cmd.arg(file);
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

use crate::domain::boundary::{SampleClock, sample_clock};

pub fn sample(root: &Path, meta: &Value, path: &Path, ns: i64, out: &Path) -> Result<()> {
    let time = ns as f64 / 1e9;
    let radio = meta["radio"] == true;
    let data = if radio { Value::Null } else { probe(path)? };
    let layout = layout(&data, radio, &meta["sample_clip"]["art"]["video_rect"])?;
    let fonts = scene::fonts(root)?;
    let supplied = meta["sample_clip"].is_object();
    let clip = if supplied {
        meta["sample_clip"].clone()
    } else {
        let mut sample = serde_json::json!({"title":"设计预览","art":{"topic":"设计预览"},"parts":[[0,10]],"lines":[[0,10,"今天过得怎么样"]]});
        if !radio
            && !layout.wide
            && meta["design"]["chapter_templates"]
                .as_array()
                .is_some_and(|a| a.iter().any(|name| name == &meta["creative"]["name"]))
        {
            sample["art"]["chapters"] = serde_json::json!([{"at":0,"label":"题图位置示意",
                "svg":"<rect x='5' y='5' width='590' height='290' rx='20' fill='none' stroke='#aaaaaa' stroke-width='2'/>"}]);
        }
        sample
    };
    crate::plan::check_titles(&clip)?;
    let parts = if supplied {
        scene::features(meta, &clip, radio, layout.wide)?.check(&clip, layout.rate)?;
        parts_for(&clip, duration_ns(&data, radio)?, layout.rate)?
    } else {
        vec![]
    };
    let clock = if supplied {
        sample_clock(&parts, layout.rate, ns).context("预览时间须唯一落在保留剪点内且帧号有效")?
    } else {
        SampleClock {
            total: 200,
            frame: 100,
            part: 0,
            local: 0,
            at: 5_000_000_000,
        }
    };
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
        total: clock.total,
        fps: if supplied { layout.rate.fps() } else { 20. },
    };
    scene::verify_portrait(&ctx, &fonts)?;
    cover(
        path,
        clip["cover_at"].as_f64().unwrap_or(time),
        scene::paint(
            &ctx,
            &fonts,
            if supplied {
                clip["title"].as_str().unwrap_or_default()
            } else {
                "今天过得怎么样"
            },
        )?
        .data(),
        ctx.video,
        &out.join("封面.jpg"),
    )?;
    ctx.cover = false;
    let mut painter = scene::Painter::new(&ctx, &fonts, &progression::speech(root, meta)?)?;
    still(
        path,
        time,
        painter.frame(clock.frame, clock.part, clock.at)?,
        ctx.video,
        &out.join("正片.jpg"),
        parts.get(clock.part).map(|p| (p, layout.rate, clock.local)),
    )
}
pub fn run(
    root: &Path,
    plan: &Value,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    render_to(root, plan, false, false, before_publish).map(|_| ())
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
    render_to(root, plan, true, false, before_publish).map(|_| ())
}
pub fn review_clip(
    root: &Path,
    meta: &Value,
    clip: &Value,
    out: &Path,
) -> Result<Option<crate::domain::PortraitCheck>> {
    let plan = serde_json::json!({"source":meta,"clips":[clip],"target":out.strip_prefix(root)?});
    render_to(root, &plan, true, true, |_| Ok(()))
}
fn render_to(
    root: &Path,
    plan: &Value,
    flat: bool,
    preview: bool,
    before_publish: impl FnOnce(&Path) -> Result<()>,
) -> Result<Option<crate::domain::PortraitCheck>> {
    let root = root.canonicalize()?;
    let meta = &plan["source"];
    let speech = progression::speech(&root, meta)?;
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
        !dest.try_exists()?
            && parent.starts_with(root.join(if preview { ".tmp" } else { "Export" })),
        "导出路径无效或已存在"
    );
    fs::create_dir_all(parent)?;
    ensure!(parent.canonicalize()? == parent, "导出目录异常");
    fs::create_dir_all(root.join(".tmp"))?;
    let tmp = tempfile::tempdir_in(root.join(".tmp"))?;
    let data = probe(&path)?;
    let fonts = scene::fonts(&root)?;
    let radio = meta["radio"] == true;
    let mut pinned = None;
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
        crate::plan::check_titles(clip)?;
        let title = clip["title"].as_str().context("缺少标题")?;
        let full_title = crate::pipeline::cover_title(
            meta["prefix"].as_str().context("缺少录制日期及成员")?,
            clip,
        )?;
        let folder = tmp.path().join(if flat {
            "clip".into()
        } else {
            format!("{number:02}-{title}")
        });
        fs::create_dir(&folder)?;
        let layout = layout(&data, radio, &clip["art"]["video_rect"])?;
        scene::features(meta, clip, radio, layout.wide)?.check(clip, layout.rate)?;
        let fps = layout.rate.fps();
        let parts = parts_for(clip, duration_ns(&data, radio)?, layout.rate)?;
        let total = parts
            .iter()
            .try_fold(0, |base, p| crate::domain::extend(base, p.frames))
            .context("总帧数超出范围")?;
        let levels = dynamics::measure_audio(&path, &parts, layout.rate)?;
        let peaks = if radio {
            waveform(&path, &parts, layout.rate, &levels)?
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
        let instant = cover_at(
            clip,
            crate::domain::art::format(radio, layout.wide),
            duration_ns(&data, radio)?,
        )?;
        pinned = scene::verify_portrait(&ctx, &fonts)?;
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
        let mut painter = scene::Painter::new(&ctx, &fonts, &speech)?;
        stream(
            encoder(
                &path,
                &parts,
                &layout,
                EncoderTarget {
                    file: &output,
                    title: Some(&full_title),
                },
                &levels,
            )?,
            |input| {
                let mut base = 0;
                for (i, part) in parts.iter().enumerate() {
                    for local in 0..part.frames {
                        let at = part.time(layout.rate, local)?;
                        let frame = crate::domain::frame(base, part.frames, local)
                            .context("片段帧号超出范围")?;
                        input.write_all(painter.frame(frame, i, at)?)?;
                    }
                    base = crate::domain::extend(base, part.frames).context("总帧数超出范围")?;
                }
                Ok(())
            },
        )?;
        validate(&output, total, layout.rate)?;
        ensure!(
            crate::domain::headline::matches(
                &crate::observe::fields(&probe(&output)?["format"]["tags"]),
                full_title.as_bytes()
            ),
            "视频元数据与完整封面标题不符"
        );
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
    Ok(pinned)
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
        let parts = parts_for(
            &json!({"parts":[[0,0.05]],"lines":[[0,1,"短句"]]}),
            1_000_000_000,
            layout.rate,
        )?;
        let poster = temp.path().join("selected.jpg");
        still(
            &source,
            0.049,
            &vec![0; 1920 * 1080 * 4],
            layout.video,
            &poster,
            Some((&parts[0], layout.rate, 0)),
        )?;
        assert!(white(&poster)? < 25);
        let levels = dynamics::measure_audio(&source, &parts, layout.rate)?;
        // Both durations round to five frames. Only a full second of original
        // audio can qualify for positive gain.
        let tone = temp.path().join("quiet.wav");
        crate::media::tone(&tone, 48_000)?;
        for (duration, boost) in [(0.98, false), (1., true)] {
            let selected = parts_for(&json!({"parts":[[0,duration]]}), 1_000_000_000, layout.rate)?;
            let measured = dynamics::measure_audio(&tone, &selected, layout.rate)?;
            assert_eq!(measured[0].filter().contains("volume="), boost);
        }
        assert_eq!(
            waveform(&source, &parts, layout.rate, &levels)?,
            vec![0; 144]
        );
        stream(
            encoder(&source, &parts, &layout, &output, &levels)?,
            |input| Ok(input.write_all(&vec![0; 1920 * 1080 * 4])?),
        )?;
        validate(&output, 1, layout.rate)?;
        assert!(peak(&output)? <= 2 && white(&output)? < 10);
        Ok(())
    }
    #[test]
    fn decoded_camera_blends_while_paper_stays_lit() -> Result<()> {
        let dir = tempfile::tempdir_in(Path::new(crate::ROOT).join(".tmp"))?;
        let source = dir.path().join("input.mkv");
        let output = dir.path().join("mix.mp4");
        let made = ffmpeg()
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=c=white:s=180x320:r=20:d=2,drawbox=c=gray:t=fill:enable='gte(t,1)'",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=mono:d=2",
                "-c:v",
                "ffv1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&source)
            .status()?;
        ensure!(made.success());
        let rate = Rate(20, 1);
        let layout = Layout {
            rate,
            video: Some([0, 0, 608, 1080]),
            wide: false,
        };
        let parts = parts_for(
            &json!({"parts":[[0,0.6],[1,1.6],[0,0.6]]}),
            2_000_000_000,
            rate,
        )?;
        let levels = dynamics::measure_audio(&source, &parts, layout.rate)?;
        stream(
            encoder(&source, &parts, &layout, &output, &levels)?,
            |input| {
                let paper = [222, 222, 222, 255].repeat(1920 * 1080);
                for _ in 0..36 {
                    input.write_all(&paper)?
                }
                Ok(())
            },
        )?;
        validate(&output, 36, rate)?;
        let decoded = ffmpeg()
            .arg("-i")
            .arg(output)
            .args(["-vf", "scale=96:54,format=gray", "-f", "rawvideo", "-"])
            .output()?;
        ensure!(decoded.status.success());
        let frames = decoded.stdout.as_chunks::<{ 96 * 54 }>().0;
        assert_eq!(frames.len(), 36);
        let left: Vec<_> = frames.iter().map(|f| f[27 * 96 + 15]).collect();
        assert!(left[9..=15].windows(2).all(|a| a[0] > a[1]));
        assert!(left[21..=27].windows(2).all(|a| a[0] < a[1]));
        assert!(left.iter().all(|&y| y >= 120));
        for i in [12, 24] {
            assert!((178..=204).contains(&left[i]));
        }
        assert!(frames.iter().all(|f| f[27 * 96 + 64].abs_diff(222) < 4));
        Ok(())
    }
    #[test]
    fn fractional_clock_survives_concatenation() -> Result<()> {
        let layout = Layout {
            rate: Rate(73_031_500, 3_652_191),
            video: Some([0, 0, 608, 1080]),
            wide: false,
        };
        let parts = parts_for(
            &json!({"parts":[[0,0.5],[1,1.7]],"lines":[[1,2,"第二段"]]}),
            2_000_000_000,
            layout.rate,
        )?;
        let cmd = encoder(
            Path::new("source.mp4"),
            &parts,
            &layout,
            Path::new("out.mp4"),
            &[dynamics::Level::default(); 2],
        )?;
        let args: Vec<_> = cmd.get_args().map(|s| s.to_string_lossy()).collect();
        assert!(
            args.iter()
                .any(|s| s.contains("settb=3652191/73031500,setpts=N[mix0]"))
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
}
