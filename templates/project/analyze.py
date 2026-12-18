"""Local draft transcripts. Requires ffmpeg, numpy, sherpa-onnx and SenseVoice int8."""
import argparse
import json
import subprocess
from pathlib import Path

import numpy as np
import sherpa_onnx


def transcribe(recognizer, source, output):
    # Preserve gaps so source times still align after packet loss.
    cmd = ["ffmpeg", "-nostdin", "-v", "error", "-protocol_whitelist", "file", "-i", str(source), "-vn",
           "-af", "aresample=16000:async=1000:first_pts=0", "-ac", "1", "-f", "s16le", "-"]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE) as ffmpeg:
        buf = b""
        start = 0
        while True:
            buf += ffmpeg.stdout.read(576000 - len(buf))
            if not buf:
                break
            samples = np.frombuffer(buf, "<i2").astype("float32") / 32768
            end = len(samples)
            if end == 288000:
                # Choose a quiet 500 ms window after ten seconds.
                energy = (samples.reshape(-1, 800) ** 2).mean(1)
                end = 800 * (205 + np.convolve(energy[200:], np.ones(10), "valid").argmin())
            if np.abs(samples[:end]).max() > .003:
                stream = recognizer.create_stream()
                stream.accept_waveform(16000, samples[:end])
                recognizer.decode_stream(stream)
                result = stream.result
                record = dict(start=start / 16000, end=(start + end) / 16000,
                              text=result.text, tokens=result.tokens,
                              times=[round(start / 16000 + t, 3) for t in result.timestamps])
                print(json.dumps(record, ensure_ascii=False), file=output, flush=True)
            start += end
            buf = buf[2 * end:]
        if ffmpeg.wait():
            raise RuntimeError(f"解码失败，转写可能不完整 {source}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="生成本机机器转写，不改动原片")
    parser.add_argument("source", type=Path)
    parser.add_argument("--model-dir", type=Path, default=Path(".tmp"))
    parser.add_argument('--worker-output',type=Path,required=True)
    args = parser.parse_args()
    model = sherpa_onnx.OfflineRecognizer.from_sense_voice(
        model=str(args.model_dir / "model.int8.onnx"), tokens=str(args.model_dir / "tokens.txt"),
        num_threads=3, language="zh", use_itn=True)
    out = args.worker_output
    out.parent.mkdir(exist_ok=True)
    with out.open("x", encoding="utf8") as file:
        transcribe(model, args.source, file)
    print(out)
