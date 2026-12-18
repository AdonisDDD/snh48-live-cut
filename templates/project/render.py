"""通用本地渲染器。由 Rust 按当前成员、原片和复核进度调用。"""
from functools import lru_cache
from io import BytesIO
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import numpy as np
from PIL import Image, ImageColor, ImageDraw, ImageFont, ImageOps

ROOT = Path(__file__).resolve().parent
FPS = 20
# 仅由本地源码注册 (成员 ID 字符串, "live" 或 "radio", 创意名称) 对应的绘制函数。
# 二元键保留为该成员此类型的基础设计，数据库和方案均不指定代码路径。
PAINTERS = {}


def painter_for(meta, clip=None):
    key = (meta["member_id"], "radio" if meta["radio"] else "live")
    art = (clip or {}).get("art")
    requested = art.get("creative_name") if isinstance(art, dict) else None
    name = requested if requested is not None else (meta.get("creative") or {}).get("name")
    if requested is not None and (not isinstance(name, str) or not name or (*key, name) not in PAINTERS):
        raise ValueError("本条指定的创意尚未在该成员和类型下注册")
    if name and (*key, name) in PAINTERS:
        chosen = PAINTERS[(*key, name)]
    else:
        if name:
            print("当前创意仅有文字参考，使用成员或基础画面，请核对实际设计", file=sys.stderr)
        chosen = PAINTERS.get(key)
    return chosen


def canvas(painter, meta, clip, *, frame, total, text, peaks, photo=None):
    image = painter(meta, clip, frame=frame, total=total, text=text, peaks=peaks, photo=photo)
    if not isinstance(image, Image.Image) or image.size != (1920, 1080):
        raise ValueError("成员画面需返回 1920 × 1080 的 Pillow 图像")
    return image.convert("RGB")


FONT = next((p for p in (
    os.environ.get("IDOLCUT_FONT"), "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "C:/Windows/Fonts/msyh.ttc") if p and Path(p).is_file()), None)


@lru_cache(maxsize=64)
def font(size):
    if not FONT:
        raise ValueError("请将 IDOLCUT_FONT 指向支持中文的本机字体")
    return ImageFont.truetype(FONT, size)


def label(draw, x, y, text, size, width, color, rows=1):
    # 过长的字幕退回重新断句，不能在画面外截断。
    for px in range(size, max(20, size // 2), -4):
        face = font(px)
        lines = [""]
        for char in text:
            if char == "\n" or face.getlength(lines[-1] + char) > width:
                lines.append("")
            if char != "\n":
                lines[-1] += char
        if len(lines) <= rows:
            for i, line in enumerate(lines):
                dy = (i - (len(lines) - 1) / 2) * px * 1.28
                draw.text((x, y + dy), line, fill=color, font=face, anchor="mm",
                          stroke_width=px // 65, stroke_fill=color)
            return
    raise ValueError("请缩短标题或按语义拆分字幕")


def ff(source, start, *args):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-nostdin", "-ss", str(start),
                                    "-protocol_whitelist", "file", "-i", str(source), *args, "-"])


def waveform(source, parts):
    blocks = [np.frombuffer(ff(source, a, "-t", str(b-a), "-vn", "-ac", "1",
                               "-ar", "8000", "-f", "s16le"), "<i2") for a, b in parts]
    samples = np.abs(np.concatenate(blocks).astype(float))
    if not samples.size:
        raise ValueError("未读到电台音轨")
    peaks = [float(chunk.max(initial=0)) for chunk in np.array_split(samples, 152)]
    return [round(105 * (peak / max(1, max(peaks)))**.7) for peak in peaks]


def scene(meta, title, peaks, cover, photo=None):
    accent = ImageColor.getrgb(meta["color"]["main"])
    dark = sum(c * w for c, w in zip(accent, (.213, .715, .072))) > 148
    bg, ink, muted = (("#101721", "#FAFBFF", "#8693A9") if dark else
                      ("#F7F5F1", "#182231", "#707887"))
    image = Image.new("RGB", (1920, 1080), bg)
    draw = ImageDraw.Draw(image)
    radio = meta["radio"]
    left, center = (200, 960) if radio else (707, 1264)
    if photo:
        fitted = ImageOps.contain(photo, (608, 1080), Image.Resampling.LANCZOS)
        image.paste(fitted, ((608 - fitted.width)//2, (1080 - fitted.height)//2))
    draw.rounded_rectangle((left, 105, left+18, 155), radius=9, fill=accent)
    label(draw, left+255, 130, meta["group"]+"  /  "+meta["name"], 40, 438, ink)
    draw.text((2*center-left, 130), meta["date"][:10].replace("-", "  /  "),
              font=font(34), fill=muted, anchor="rm")
    draw.line((left, 196, 2*center-left, 196), fill=muted, width=2)
    label(draw, center, 316, "电  台    /    RADIO" if radio else "直  播    /    LIVE", 32, 490, ink)
    label(draw, center, 520 if cover else 402, title, 132 if cover else 52,
          2*(center-left), accent if cover else ink, 2 if cover else 1)
    if peaks:
        bars(draw, peaks, 1, accent)
    return image, center, left, accent, muted


def bars(draw, peaks, progress, color):
    for i, val in enumerate(peaks[:round(len(peaks)*progress)]):
        x = 202 + i * 10
        draw.rounded_rectangle((x, 868-val, x+5, 872+val), radius=2, fill=color)


def panels(meta, clip, lengths, peaks, painter=None):
    if painter is None:
        base, center, left, accent, muted = scene(meta, clip["title"], peaks, False)
    total = sum(lengths)
    spans = []
    offset = 0
    # 与项目方案一致，剪点和字幕都使用原片秒数；跨段后映射到成片帧。
    for (start, end), length in zip(clip["parts"], lengths):
        intervals = [(max(0, round((a-start)*FPS)), min(length, round((b-start)*FPS)), t)
                     for a, b, t in clip.get("lines", []) if a < end and b > start]
        edges = {0, length}
        for a, b, _ in intervals:
            edges.update((a, b))
        edges.update(range(0, length, 1 if painter else FPS // 5))
        points = sorted(edges)
        for a, b in zip(points, points[1:]):
            texts = [t for l, r, t in intervals if l <= a < r]
            if len(texts) > 1:
                raise ValueError("字幕重叠，请核对断句")
            spans.append((offset + a, b-a, texts[0] if texts else ""))
        offset += length
    for frame, count, text in spans:
        if painter is not None:
            page = canvas(painter, meta, clip, frame=frame, total=total, text=text, peaks=peaks)
        else:
            page = base.copy()
            draw = ImageDraw.Draw(page)
            if text:
                label(draw, center, 602, text, 93, 2*(center-left), accent, 2)
            if peaks:
                bars(draw, peaks, 1, muted)
                bars(draw, peaks, (frame + count) / total, accent)
            else:
                draw.line((left, 904, 2*center-left, 904), fill=muted, width=4)
                draw.line((left, 904, left+2*(center-left)*(frame+count)/total, 904), fill=accent, width=5)
        out = BytesIO()
        page.save(out, "PNG", compress_level=2)
        yield out.getvalue(), count


def encode(source, clip, lengths, spans, target):
    args = ["ffmpeg", "-v", "error", "-nostdin", "-n"]
    graph = []
    radio = clip["radio"]
    for i, ((start, _), frames) in enumerate(zip(clip["parts"], lengths)):
        d = frames/FPS
        args += ["-ss", str(start), "-t", str(d+.12), "-protocol_whitelist", "file", "-i", str(source)]
        if not radio:
            graph.append(f"[{i}:v]fps={FPS},scale=608:1080:force_original_aspect_ratio=decrease,"
                         f"pad=608:1080:(ow-iw)/2:(oh-ih)/2,setsar=1,tpad=stop_mode=clone:"
                         f"stop_duration=0.2,trim=end_frame={frames},settb=1/{FPS},setpts=N[v{i}]")
        graph.append(f"[{i}:a]aresample=48000,apad,atrim=duration={d},asetpts=PTS-STARTPTS,"
                     f"afade=t=in:d=0.01,afade=t=out:st={d-.02}:d=0.02[a{i}]")
    n = len(lengths)
    graph.append("".join(f"[a{i}]" for i in range(n))+f"concat=n={n}:v=0:a=1[audio]")
    graph.append(f"[{n}:v]format=yuv420p[paper]")
    if radio:
        graph.append("[paper]null[out]")
    else:
        graph.append("".join(f"[v{i}]" for i in range(n))+f"concat=n={n}:v=1:a=0[face]")
        graph.append("[paper][face]overlay=0:0:shortest=1[out]")
    args += ["-f", "image2pipe", "-framerate", str(FPS), "-c:v", "png", "-i", "pipe:0",
             "-filter_complex", ";".join(graph), "-map", "[out]", "-map", "[audio]",
             "-c:v", "libx264", "-preset", "veryfast", "-crf", "17", "-pix_fmt", "yuv420p",
             "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", str(target)]
    with subprocess.Popen(args, stdin=subprocess.PIPE) as proc:
        with proc.stdin:
            for data, count in spans:
                for _ in range(count):
                    proc.stdin.write(data)
        if proc.wait():
            raise RuntimeError("编码失败")
    video, audio = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-show_streams",
                                                      "-of", "json", str(target)]))["streams"]
    if ((video["width"], video["height"], video["codec_name"], audio["codec_name"])
            != (1920, 1080, "h264", "aac") or
            any(abs(float(s["duration"])-sum(lengths)/FPS) > .06 for s in (video, audio))):
        raise RuntimeError("成片规格或时长不符")
    subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i", str(target),
                    "-f", "null", "-"], check=True)


def render(plan):
    meta = plan["source"]
    source = ROOT / meta["path"]
    dest = ROOT / plan["target"]
    if (source.resolve() != source or source.parent != ROOT / "Source" or dest.resolve() != dest
            or ROOT / "Export" not in dest.parents or dest.exists()):
        raise ValueError("原片或输出目录异常")
    duration = float(subprocess.check_output(["ffprobe", "-v", "error", "-protocol_whitelist", "file",
                     "-show_entries", "format=duration", "-of", "csv=p=0", str(source)]))
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / ".tmp") as tmp:
        output = Path(tmp) / "output"
        output.mkdir()
        for i, item in enumerate(plan["clips"], 1):
            clip = dict(item, radio=meta["radio"])
            painter = painter_for(meta, clip)
            title = clip["title"] = clip["title"].strip()
            if (not title or title in (".", "..") or any(c in "/\\:" or ord(c)<32 for c in title)
                    or any(not 0 <= a < b <= duration for a, b in clip["parts"])):
                raise ValueError("标题无效或剪点超出原片")
            lengths = [round((b-a)*FPS) for a, b in clip["parts"]]
            folder = output / f"{plan.get('ordinal') or i:02}-{title}"
            folder.mkdir()
            photo = peaks = None
            if meta["radio"]:
                peaks = waveform(source, clip["parts"])
            else:
                instant = clip.get("cover_at", clip["parts"][0][0])
                if not 0 <= instant < duration:
                    raise ValueError("封面时刻超出原片")
                photo = Image.open(BytesIO(ff(source, instant, "-frames:v", "1",
                                              "-f", "image2pipe", "-c:v", "png")))
            if painter is None:
                cover = scene(meta, title, peaks, True, photo)[0]
            else:
                cover = canvas(painter, meta, clip, frame=None, total=sum(lengths),
                               text=title, peaks=peaks, photo=photo)
            cover.save(folder / "封面.jpg", quality=95)
            encode(source, clip, lengths, panels(meta, clip, lengths, peaks, painter), folder/(title+".mp4"))
            (folder / "投稿标题.txt").write_text(title+"\n", encoding="utf8")
        output.rename(dest)


if __name__ == "__main__":
    if sys.argv[1:] != ["--worker"]:
        raise SystemExit("请使用 ./idolcut render --next 方案.json")
    render(json.load(sys.stdin))
