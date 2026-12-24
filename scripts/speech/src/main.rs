mod acoustic;
#[path = "../../domain/mod.rs"]
mod domain;
#[path = "../../integrity.rs"]
mod integrity;
#[path = "../../model.rs"]
mod model;
use anyhow::{Context, Result, ensure};
use serde_json::json;
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig};
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};

const SAMPLES: usize = 288000;
fn transcribe(
    mut input: impl Read,
    mut output: impl Write,
    recognizer: &OfflineRecognizer,
    checkpoint: Option<&Path>,
    meter: &mut acoustic::Meter,
) -> Result<(u64, Vec<String>)> {
    use std::collections::HashMap;
    let mut saved = HashMap::new();
    let mut used_parts = vec![];
    if let Some(dir) = checkpoint {
        ensure!(dir.canonicalize()? == dir, "断点目录异常");
        for entry in fs::read_dir(dir)?.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !entry.file_type()?.is_file()
                || !name.ends_with(".part")
                || !name.is_ascii()
                || name.len() != 69
            {
                continue;
            }
            let raw = fs::read(entry.path())?;
            if integrity::hash(&raw) != name[..64] {
                continue;
            }
            let value: serde_json::Value = serde_json::from_slice(&raw)?;
            if let Some(at) = value["start"].as_u64() {
                saved.insert(at, (name, value));
            }
        }
    }
    let mut bytes = vec![0u8; SAMPLES * 2];
    let mut samples = Vec::with_capacity(SAMPLES);
    let mut used = 0;
    let mut start = 0u64;
    loop {
        while used < bytes.len() {
            let n = input.read(&mut bytes[used..])?;
            if n == 0 {
                break;
            }
            used += n;
        }
        if used == 0 {
            break;
        }
        let end = domain::pcm::segment(&bytes[..used]).context("音频样本截断或切分窗口异常")?;
        let (next, remaining) =
            domain::pcm_advance(start, end, used).context("音频时间或缓冲区异常")?;
        let pcm = integrity::hash(&bytes[..end * 2]);
        let prior = saved.remove(&start).filter(|(_, v)| {
            v["pcm"] == pcm && v["end"] == next && v["format"] == acoustic::FORMAT
        });
        let cached: Option<Vec<acoustic::Bin>> = prior
            .as_ref()
            .and_then(|(_, v)| serde_json::from_value(v["bins"].clone()).ok());
        let bins = meter.feed(&bytes[..end * 2], cached.as_deref());
        let mut block = Vec::new();
        if let Some((name, record)) = prior {
            used_parts.push(name);
            block.extend_from_slice(record["line"].as_str().context("断点异常")?.as_bytes());
        } else {
            samples.clear();
            samples.extend(
                bytes[..end * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|x| domain::pcm::decode(x[0], x[1]) as f32 / 32768.),
            );
            if samples[..end].iter().any(|s| s.abs() > 0.003) {
                let stream = recognizer.create_stream();
                stream.accept_waveform(16000, &samples[..end]);
                recognizer.decode(&stream);
                let r = stream.get_result().context("无法取得转录结果")?;
                let offset = start as f64 / 16000.;
                let times: Vec<f64> = r
                    .timestamps
                    .unwrap_or_default()
                    .into_iter()
                    .map(|t| ((offset + t as f64) * 1000.).round_ties_even() / 1000.)
                    .collect();
                writeln!(
                    block,
                    "{}",
                    json!({"start":offset,"end":next as f64/16000.,"text":r.text,"tokens":r.tokens,"times":times})
                )?;
            }
            if let Some(dir) = checkpoint {
                let data = serde_json::to_vec(
                    &json!({"start":start,"end":next,"pcm":pcm,"line":std::str::from_utf8(&block)?,"format":acoustic::FORMAT,"bins":bins}),
                )?;
                let name = format!("{}.part", integrity::hash(&data));
                let path = dir.join(&name);
                let stage = dir.join(format!(".{}-{}", name, std::process::id()));
                let mut f = fs::File::create_new(&stage)?;
                f.write_all(&data)?;
                f.sync_all()?;
                let linked = fs::hard_link(&stage, &path);
                fs::remove_file(stage)?;
                linked?;
                used_parts.push(name);
            }
        }
        output.write_all(&block)?;
        output.flush()?;
        start = next;
        bytes.copy_within(end * 2..used, 0);
        used = remaining;
    }
    Ok((start, used_parts))
}
fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let source = args.next().context("缺少音频")?;
    let mut dir = String::from(".tools/models");
    let mut out = None;
    let mut checkpoint = None;
    while let Some(opt) = args.next() {
        let value = args.next().context("缺少路径")?;
        match opt.as_str() {
            "--model-dir" => dir = value,
            "--worker-output" => out = Some(value),
            "--checkpoint" => checkpoint = Some(value),
            _ => anyhow::bail!("不支持的选项"),
        }
    }
    let check = source == "--check";
    ensure!(check || out.is_some(), "缺少 --worker-output");
    model::verify(Path::new(&dir))?;
    let mut cfg = OfflineRecognizerConfig::default();
    let m = &mut cfg.model_config;
    m.sense_voice.model = Some(format!("{dir}/model.int8.onnx"));
    m.sense_voice.language = Some("zh".into());
    m.sense_voice.use_itn = true;
    m.tokens = Some(format!("{dir}/tokens.txt"));
    m.provider = Some("cpu".into());
    m.num_threads = 3;
    let recognizer = OfflineRecognizer::create(&cfg).context("无法加载 SenseVoice")?;
    if check {
        return Ok(());
    }
    let file = out.context("缺少 --worker-output")?;
    let out = fs::File::create_new(&file)?;
    let mut decoder = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-i",
            &source,
            "-map",
            "0:a:0",
            "-xerror",
            "-vn",
            "-af",
            "aresample=16000:async=1000:first_pts=0",
            "-ac",
            "1",
            "-f",
            "s16le",
            "-",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut meter = acoustic::Meter::default();
    let result = transcribe(
        decoder.stdout.take().unwrap(),
        out,
        &recognizer,
        checkpoint.as_deref().map(Path::new),
        &mut meter,
    );
    let status = decoder.wait()?;
    let (samples, parts) = result?;
    ensure!(status.success() && samples > 0, "解码失败，转录不完整");
    if checkpoint.is_some() {
        let mut receipt = fs::File::create_new(Path::new(&file).with_extension("complete"))?;
        let (count, bins) = meter.finish();
        ensure!(count == samples, "声音特征与转录时轴不符");
        serde_json::to_writer(
            &mut receipt,
            &json!({"samples":samples,"parts":parts,"acoustic":[acoustic::FORMAT,count,bins]}),
        )?;
        receipt.sync_all()?;
    }
    Ok(())
}
