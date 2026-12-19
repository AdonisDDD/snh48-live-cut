// Local review only. Read existing artifacts without advancing a job.
use super::*;
use std::io::{BufRead, BufReader, Write};

#[cfg(test)]
#[test]
fn reject_invalid_preview_inputs() {
    for raw in ["NaN", "inf", "-0.1", ""] {
        assert!(seconds(raw).is_err());
    }
    assert_eq!(seconds("12.25").unwrap(), 12.25);
    for path in ["../outside.mp4", "Source/../data/current.js", "/etc/passwd"] {
        assert!(
            run(
                Path::new(ROOT),
                &["audio".into(), path.into(), "0".into(), "2".into()]
            )
            .is_err()
        );
    }
}

fn seconds(raw: &str) -> Result<f64> {
    let t: f64 = raw.parse()?;
    ensure!(t.is_finite() && t >= 0., "时间必须为非负秒数");
    Ok(t)
}

fn transcript(path: &Path, args: &[String]) -> Result<()> {
    let range = match args {
        [] => None,
        [a, b] => {
            let (a, b) = (seconds(a)?, seconds(b)?);
            ensure!(b > a, "结束时间应晚于开始时间");
            Some((a, b))
        }
        _ => bail!("提供起止秒数，或省略以显示全文"),
    };
    for line in BufReader::new(fs::File::open(path)?).lines() {
        let v: Value = serde_json::from_str(&line?)?;
        let start = v["start"].as_f64().context("缺少开始时间")?;
        let end = v["end"].as_f64().context("缺少结束时间")?;
        if let Some((a, b)) = range {
            if start >= b || end <= a {
                continue;
            }
            if let (Some(times), Some(tokens)) = (v["times"].as_array(), v["tokens"].as_array())
                && keywords::aligned_tokens(
                    &v,
                    v["text"].as_str().context("缺少文本")?,
                    plan::nanos(&v["start"])?,
                    plan::nanos(&v["end"])?,
                )
                .is_some()
            {
                for (i, (time, word)) in times.iter().zip(tokens).enumerate() {
                    let t = time.as_f64().context("词时间异常")?;
                    if t < b && times.get(i + 1).and_then(Value::as_f64).unwrap_or(end) > a {
                        print!("{t:.2}{}", word.as_str().context("词异常")?);
                        reply::append("tokens", json!({"start":t,"word":word}));
                    }
                }
                println!();
                continue;
            }
        }
        println!("{start:.1} {}", v["text"].as_str().context("缺少文本")?);
        reply::append("segments", v);
    }
    Ok(())
}

fn decoder(path: &Path, t: f64) -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin",
        "-v",
        "error",
        "-xerror",
        "-protocol_whitelist",
        "file",
    ]);
    if t > 0.0 {
        cmd.args(["-ss", &t.to_string()]);
    }
    cmd.arg("-i").arg(path);
    cmd
}

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    if let [mode, id, flag] = args
        && mode == "finish"
        && flag == "--reviewed"
    {
        return finish(root, id);
    }
    let task = Uuid::new_v4().to_string();
    let (args, task) = match args {
        [args @ .., flag, id] if flag == "--task" => {
            component(id)?;
            (args, id.as_str())
        }
        _ => (args, task.as_str()),
    };
    if let [mode, key, kind, rest @ ..] = args
        && mode == "design"
    {
        let db = recordings::open(root)?;
        let m = profile::resolve(root, key)?;
        let info = profile::brief(root, &m)?;
        let radio = kind == "radio";
        let (path, time, date) = match (kind.as_str(), rest) {
            ("radio", []) => (root.to_owned(), 0., "设计预览".to_string()),
            ("live", [live, t]) => {
                let (file,date):(String,String)=db.query_row("SELECT source_path,started_at FROM recordings WHERE member_id=? AND live_id=? AND kind!='电台'",rusqlite::params![m.id,live],|r|Ok((r.get(0)?,r.get(1)?)))?;
                ensure!(file.starts_with("Source/"), "请用登记的原片");
                (ledger::safe(root, file)?, seconds(t)?, date)
            }
            _ => bail!("preview design 成员 radio 或 live 场次 秒数"),
        };
        let meta = json!({"member_id":m.id.to_string(),"name":m.name,"group":m.group,"date":date,"color":info["palette"],"radio":radio,"design":profile::design(&db,m.id,radio)?,"creative":designs::active(&designs::open(root)?,m.id,kind)?});
        pipeline::assets(root, &meta["design"])?;
        let temp = tempfile::tempdir_in(ledger::safe(root, ".tmp")?)?;
        render::sample(root, &meta, &path, time, temp.path())?;
        for name in ["封面", "正片"] {
            let out = ledger::safe(root, format!(".tmp/preview-{}-{name}.jpg", Uuid::new_v4()))?;
            ledger::publish_directory(root, &temp.path().join(format!("{name}.jpg")), &out)?;
            register(root, task, &out)?;
        }
        return Ok(());
    }
    let [mode, file, rest @ ..] = args else {
        bail!("preview text|frames|audio 文件 参数")
    };
    let path = ledger::safe(root, file)?;
    if mode == "report" {
        ensure!(
            file.starts_with("Export/") && path.is_dir(),
            "请指定本地导出目录"
        );
        return report(root, &path, rest, task);
    }
    ensure!(path.is_file(), "找不到文件");
    if mode == "text" {
        ensure!(
            file.starts_with(".tmp/") && file.ends_with(".jsonl"),
            "请使用项目转录文件"
        );
        return transcript(&path, rest);
    }
    ensure!(
        (file.starts_with("Source/") || file.starts_with("Export/"))
            && (file.ends_with(".mp4")
                || (mode == "audio" && file.ends_with(".m4a"))
                || (mode == "frames" && file.ends_with("/封面.jpg"))),
        "请使用项目原片或成片"
    );
    let dir = ledger::safe(root, ".tmp")?;
    let ext = match mode.as_str() {
        "frames" => "jpg",
        "audio" => "wav",
        _ => bail!("未知预览类型"),
    };
    let temp = tempfile::Builder::new()
        .prefix("preview-")
        .suffix(&format!(".{ext}"))
        .tempfile_in(dir)?;
    match rest {
        [start, duration] if mode == "audio" => {
            let dur = seconds(duration)?;
            ensure!(dur > 0. && dur <= 180., "单次回听最多180秒");
            ensure!(
                decoder(&path, seconds(start)?)
                    .args([
                        "-abort_on",
                        "empty_output",
                        "-t",
                        &dur.to_string(),
                        "-vn",
                        "-ac",
                        "1",
                        "-ar",
                        "16000",
                        "-y"
                    ])
                    .arg(temp.path())
                    .status()?
                    .success(),
                "回听解码失败"
            );
        }
        [cols, width, times @ ..] if mode == "frames" => {
            let n: usize = cols.parse()?;
            let w: usize = width.parse()?;
            ensure!(
                (1..=times.len()).contains(&n)
                    && times.len() <= 100
                    && (64..=960).contains(&w)
                    && w * w * times.len() <= 8_000_000,
                "检查列数、单帧宽度和抽帧数量"
            );
            let mut data = Vec::new();
            for t in times {
                let frame = decoder(&path, seconds(t)?)
                    .args([
                        "-frames:v",
                        "1",
                        "-vf",
                        &format!("scale={w}:-2"),
                        "-f",
                        "image2pipe",
                        "-vcodec",
                        "mjpeg",
                        "-",
                    ])
                    .output()?;
                ensure!(
                    frame.status.success() && !frame.stdout.is_empty(),
                    "{t} 秒抽帧失败"
                );
                data.extend(frame.stdout);
            }
            let mut child = Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "image2pipe",
                    "-vcodec",
                    "mjpeg",
                    "-i",
                    "-",
                    "-vf",
                    &format!("tile={n}x{}", times.len().div_ceil(n)),
                    "-frames:v",
                    "1",
                    "-q:v",
                    "2",
                    "-y",
                ])
                .arg(temp.path())
                .stdin(Stdio::piped())
                .spawn()?;
            let result = child.stdin.take().unwrap().write_all(&data);
            let status = child.wait()?;
            result?;
            ensure!(status.success(), "拼图失败");
        }
        _ => bail!("frames 列数 宽度 秒数… 或 audio 起点 时长"),
    }
    ensure!(temp.as_file().metadata()?.len() > 0, "预览为空");
    let (_, out) = temp.keep()?;
    register(root, task, &out)
}
fn register(root: &Path, task: &str, out: &Path) -> Result<()> {
    let path = out.strip_prefix(root)?.to_str().context("路径无效")?;
    recordings::open(root)?.execute(
        "INSERT INTO review_files VALUES(?,?,?)",
        rusqlite::params![path, task, ledger::identity(out)?],
    )?;
    println!("审片任务 {task}\n{}", out.display());
    reply::append("files", json!({"task":task,"path":path}));
    Ok(())
}
fn finish(root: &Path, task: &str) -> Result<()> {
    let db = recordings::open(root)?;
    let mut stmt = db.prepare("SELECT path,identity,task FROM review_files WHERE task=?")?;
    let rows = stmt
        .query_map([task], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(!rows.is_empty(), "无此审片任务");
    for (rel, identity, owner) in rows {
        let path = ledger::safe(root, &rel)?;
        let exists = path.try_exists()?;
        ensure!(
            domain::preview_owned(
                !identity.is_empty(),
                task == owner,
                rel.starts_with(".tmp/preview-")
                    && path.parent() == Some(root.join(".tmp").as_path()),
                exists,
                !exists || ledger::identity(&path)? == identity
            ),
            "预览文件变动，停止清理"
        );
        if exists {
            fs::remove_file(path)?;
        }
        db.execute(
            "DELETE FROM review_files WHERE path=? AND task=?",
            [&rel, task],
        )?;
        println!("已清理 {rel}");
        reply::append("removed", json!(rel));
    }
    Ok(())
}

fn report(root: &Path, dir: &Path, args: &[String], task: &str) -> Result<()> {
    use rusqlite::OptionalExtension;
    let rel = dir.strip_prefix(root)?.to_str().context("目录名异常")?;
    let db = recordings::open(root)?;
    let raw: Option<String> = db
        .query_row("SELECT state FROM local_tasks WHERE folder=?", [rel], |r| {
            r.get(0)
        })
        .optional()?;
    let saved: Value = raw
        .as_deref()
        .map(serde_json::from_str)
        .transpose()?
        .unwrap_or_default();
    if let Some(rows) = saved["items"].as_array() {
        for row in rows.iter().filter(|r| r["status"] == "done") {
            local::verify(root, rel, row)?;
        }
    }
    let items = match args {
        [] => Value::Null,
        [flag] if flag == "--cuts" => saved["items"].clone(),
        [flag, path] if flag == "--cuts" => {
            let plan: Value = serde_json::from_slice(&fs::read(path)?)?;
            let clips = plan["clips"].as_array().context("缺少候选")?;
            let formal: Option<(i64, String, String, String, usize)> = db
                .query_row(
                    "SELECT c.member_id,c.live_id,c.clip_id,c.signature,c.position
                 FROM render_versions v JOIN candidates c USING(clip_id) WHERE v.folder=?",
                    [rel],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            if let Some((member, live, id, signature, n)) = formal {
                let mut row = clips
                    .get(n.checked_sub(1).context("无效序号")?)
                    .context("方案缺少待审条目")?
                    .clone();
                ensure!(
                    domain::review_target(
                        plan["member_id"] == member.to_string(),
                        plan["live_id"] == live,
                        row["clip_id"] == id,
                        plan::signature(&row)? == signature,
                        n,
                        clips.len()
                    ),
                    "请提供该版本的已保存方案"
                );
                row["dir"] = json!(format!(
                    "{n:02}-{}",
                    row["title"].as_str().context("缺少标题")?
                ));
                json!([row])
            } else {
                plan["clips"].clone()
            }
        }
        _ => bail!("可选 --cuts [方案.json]"),
    };
    ensure!(args.is_empty() || items.is_array(), "缺少剪点");
    let mut entries = fs::read_dir(dir)?
        .map(|x| x.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort();
    let mut seconds = 0.;
    let mut bytes = 0;
    let mut count = 0;
    for entry in entries {
        if !entry.is_dir() {
            continue;
        }
        let folder = ledger::safe(root, entry.strip_prefix(root)?)?;
        let q = quality(&folder)?;
        let t = q["duration"].as_f64().unwrap();
        if let Some(rows) = items.as_array() {
            let name = folder.file_name().unwrap().to_string_lossy();
            let row = rows
                .iter()
                .enumerate()
                .find(|(i, r)| match r["dir"].as_str() {
                    Some(expected) => expected == name,
                    None => format!("{:02}-{}", i + 1, r["title"].as_str().unwrap_or("")) == name,
                })
                .context("目录与方案不匹配")?
                .1;
            let mut times = vec![0.];
            let rate = q["rate"].as_str().context("缺少帧率")?;
            let (n, d) = rate.split_once('/').context("帧率无效")?;
            let step = d.parse::<f64>()? / n.parse::<f64>()?;
            let frames = (t / step).round() as usize;
            let mut elapsed = 0.;
            for pair in row["parts"].as_array().context("缺少剪点")? {
                let (a, b) = plan::range(pair, i64::MAX)?;
                elapsed += render::rounded_duration(b - a, rate)?;
                let (last, next) = domain::cut_frames((elapsed / step).round() as usize, frames)
                    .context("剪点超出成片")?;
                for i in [Some(last), next].into_iter().flatten() {
                    times.push((i as f64 * step - 0.00001).max(0.));
                }
            }
            ensure!((elapsed - t).abs() < 0.061, "剪点与时长不符");
            times.dedup();
            for group in times.chunks(48) {
                let mut call = vec![
                    "frames".into(),
                    folder
                        .join("视频.mp4")
                        .strip_prefix(root)?
                        .to_string_lossy()
                        .into_owned(),
                    group.len().min(4).to_string(),
                    "360".into(),
                ];
                call.extend(group.iter().map(ToString::to_string));
                call.extend(["--task".into(), task.into()]);
                run(root, &call)?;
            }
        }
        seconds += t;
        bytes += q["bytes"].as_u64().unwrap();
        count += 1;
    }
    ensure!(count > 0, "没有可检查的成片");
    if let Some(rows) = items.as_array() {
        ensure!(
            count
                == rows
                    .iter()
                    .filter(|r| r["status"].is_null() || r["status"] == "done")
                    .count(),
            "成片目录不完整"
        );
    }
    reply::put(json!({"count":count,"seconds":seconds,"bytes":bytes}));
    println!(
        "共 {count} 条，{seconds:.2} 秒，视频 {:.2} MB",
        bytes as f64 / 1e6
    );
    Ok(())
}
pub fn quality(folder: &Path) -> Result<Value> {
    let video = ledger::safe(&folder, "视频.mp4")?;
    let cover = ledger::safe(&folder, "封面.jpg")?;
    ensure!(video.is_file() && cover.is_file(), "缺少视频或封面");
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "stream=codec_name,width,height,duration,avg_frame_rate",
            "-of",
            "json",
        ])
        .arg(&video)
        .output()?;
    ensure!(probe.status.success(), "无法读取视频");
    let data: Value = serde_json::from_slice(&probe.stdout)?;
    let (v, a) = (&data["streams"][0], &data["streams"][1]);
    let t = v["duration"].as_str().context("缺少时长")?.parse::<f64>()?;
    let delta = (a["duration"]
        .as_str()
        .context("缺少音频时长")?
        .parse::<f64>()?
        - t)
        .abs();
    ensure!(
        t > 0.
            && t.is_finite()
            && v["codec_name"] == "h264"
            && a["codec_name"] == "aac"
            && v["width"] == 1920
            && v["height"] == 1080
            && delta <= 0.06,
        "成片规格异常"
    );
    let size = video.metadata()?.len();
    println!(
        "{}  {t:.2}s  {:.2}MB  Δ{:.1}ms  {}",
        folder.file_name().unwrap().to_string_lossy(),
        size as f64 / 1e6,
        delta * 1000.,
        v["avg_frame_rate"]
    );
    let check = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "stream=width,height",
            "-of",
            "json",
        ])
        .arg(&cover)
        .output()?;
    let stream = &serde_json::from_slice::<Value>(&check.stdout)?["streams"][0];
    ensure!(
        check.status.success() && stream["width"] == 1920 && stream["height"] == 1080,
        "封面尺寸异常"
    );
    let luma = decoder(&cover, 0.)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "crop=960:540,format=gray",
            "-f",
            "rawvideo",
            "-",
        ])
        .output()?;
    ensure!(
        luma.status.success() && luma.stdout.len() == 960 * 540,
        "封面解码失败"
    );
    let px = &luma.stdout;
    let mut sum = 0.;
    let mut square = 0.;
    for y in 1..539 {
        for x in 1..959 {
            let i = y * 960 + x;
            let v = 4. * px[i] as f64
                - [i - 1, i + 1, i - 960, i + 960]
                    .iter()
                    .map(|&j| px[j] as f64)
                    .sum::<f64>();
            sum += v;
            square += v * v;
        }
    }
    let n = 538. * 958.;
    let sharp = square / n - (sum / n).powi(2);
    println!(
        "H.264 / AAC · 封面 1920×1080 · 中央清晰度 {sharp:.1} {}",
        if sharp < 30. {
            "偏低，请目视检查"
        } else {
            ""
        }
    );
    Ok(
        json!({"duration":t,"bytes":size,"rate":v["avg_frame_rate"],"delta":delta,"sharpness":sharp,"cover":[1920,1080],"video":"h264","audio":"aac"}),
    )
}
