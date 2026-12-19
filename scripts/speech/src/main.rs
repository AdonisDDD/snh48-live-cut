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
fn segment(samples: &[f32]) -> usize {
    if samples.len() < SAMPLES {
        return samples.len();
    }
    // Same blocked pairwise accumulation as the float32 reduction; sum 10 energies in f64.
    let powers: Vec<_> = samples[160000..]
        .as_chunks::<800>()
        .0
        .iter()
        .map(|s| energy(s) / 800.)
        .collect();
    let scores = powers
        .windows(10)
        .map(|w| w.iter().map(|&e| e as f64).sum::<f64>().to_bits())
        .collect::<Vec<_>>();
    domain::split(domain::earliest_minimum(&scores).unwrap_or(0))
}
fn energy(s: &[f32]) -> f32 {
    if s.len() > 128 {
        let (a, b) = s.split_at(s.len() / 16 * 8);
        return energy(a) + energy(b);
    }
    let mut lanes = [0f32; 8];
    let (chunks, tail) = s.as_chunks::<8>();
    for part in chunks {
        for (v, x) in lanes.iter_mut().zip(part) {
            *v += x * x
        }
    }
    let [a, b, c, d, e, f, g, h] = lanes;
    tail.iter()
        .fold(((a + b) + (c + d)) + ((e + f) + (g + h)), |acc, x| {
            acc + x * x
        })
}
fn transcribe(
    mut input: impl Read,
    mut output: impl Write,
    recognizer: &OfflineRecognizer,
    checkpoint: Option<&Path>,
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
        ensure!(used % 2 == 0, "音频样本截断");
        samples.clear();
        samples.extend(
            bytes[..used]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|x| i16::from_le_bytes(*x) as f32 / 32768.),
        );
        let end = segment(&samples);
        let (next, remaining) =
            domain::pcm_advance(start, end, used).context("音频时间或缓冲区异常")?;
        let pcm = integrity::hash(&bytes[..end * 2]);
        let prior = saved
            .remove(&start)
            .filter(|(_, v)| v["pcm"] == pcm && v["end"] == next);
        let mut block = Vec::new();
        if let Some((name, record)) = prior {
            used_parts.push(name);
            block.extend_from_slice(record["line"].as_str().context("断点异常")?.as_bytes());
        } else {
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
                    &json!({"start":start,"end":next,"pcm":pcm,"line":std::str::from_utf8(&block)?}),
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
    let result = transcribe(
        decoder.stdout.take().unwrap(),
        out,
        &recognizer,
        checkpoint.as_deref().map(Path::new),
    );
    let status = decoder.wait()?;
    let (samples, parts) = result?;
    ensure!(status.success() && samples > 0, "解码失败，转录不完整");
    if checkpoint.is_some() {
        let mut receipt = fs::File::create_new(Path::new(&file).with_extension("complete"))?;
        serde_json::to_writer(&mut receipt, &json!({"samples":samples,"parts":parts}))?;
        receipt.sync_all()?;
    }
    Ok(())
}
#[test]
fn silence_and_ties() {
    assert_eq!(segment(&[0.; 42]), 42);
    assert_eq!(segment(&vec![0.; SAMPLES]), 164000);
    let mut v = vec![1.; SAMPLES];
    v[280000..].fill(0.);
    assert_eq!(segment(&v), 284000);
}
