"""在项目根目录运行。单条 B 站投稿，默认只预览本地参数。"""
import argparse
import json
import re
import sqlite3
from contextlib import closing
from datetime import datetime
import subprocess
import sys
import time
from pathlib import Path

COOKIE = Path.home() / ".config/IdolCut/cookies.json"


def metadata(root, recording, kind, topic):
    match = re.match(r"【([^，,\s-]+)-([^，,】\s]+)】(20[0-9]{6})(?![0-9])", recording.name)
    if not recording.is_file():
        raise ValueError("原片不存在")
    row = None
    if recording.resolve().parent == (root/'Source').resolve() and (root/'data/recordings.sqlite3').exists():
        with closing(sqlite3.connect((root/'data/recordings.sqlite3').as_uri()+'?mode=ro',uri=True)) as db:
            db.execute("ATTACH DATABASE ? AS roster",((root/'data/members.sqlite3').as_uri()+'?mode=ro',))
            rows = db.execute("""SELECT m.group_name,r.member,substr(r.started_at,1,10),r.kind
                FROM recordings r JOIN roster.members m ON m.id=r.member_id
                WHERE r.source_path=? AND r.status='downloaded'""",('Source/'+recording.name,)).fetchall()
            if len(rows)>1:
                raise ValueError("原片对应多个成员记录")
            row=rows[0] if rows else None
    if row:
        group,member,day,stored_kind=row
        if (kind=='电台') != (stored_kind=='电台'):
            raise ValueError("投稿类型与录播登记不一致")
        date=day.replace('-','')
    elif match:
        group,member,date=match.groups()
    else:
        raise ValueError("请先登记原片或使用【团体-姓名】YYYYMMDD 格式")
    stamp = datetime.strptime(date, "%Y%m%d").strftime("%y%m%d")
    prefix = f"{stamp} {member}"
    if len(topic.splitlines()) != 1:
        raise ValueError("投稿标题.txt 只填一行具体题目")
    return {
        "title": f"{prefix}：{topic}",
        "desc": f"{prefix} {kind}",
        "tag": f"{group},{member},直播,切片,AI剪辑",
    }


def config_options(cfg):
    fields = {}
    issues = []
    if "tid_v2" in cfg or cfg.get("tid") != 137 or type(cfg.get("tid")) is not int:
        issues.append("旧版分区需要 tid=137，请移除 tid_v2")
    else:
        fields["tid"] = cfg["tid"]
    human = cfg.get("human_type2")
    if type(human) is not int or human != 1002 or "human2_type" in cfg:
        issues.append("网页分区需要 human_type2=1002（娱乐）")
    # 仅使用有公开实现可核对的声明值，普通标签不能替代声明。
    statement = cfg["statement"]
    codes = {"含AI生成内容": 1, "无需标注": -1}
    if not isinstance(statement, str) or statement not in codes:
        issues.append("创作声明待确认或暂不支持，请按实际内容选择")
    else:
        fields["extra_fields"] = json.dumps({"human_type2": human, "creation_statement": {"id": codes[statement]}})
    for key in ("dynamic", "source"):
        if not isinstance(cfg[key], str):
            raise ValueError(f"{key} 需要字符串")
        if cfg[key].strip():
            fields[key] = cfg[key].strip()
    mode = cfg["copyright"]
    if type(mode) is not int or mode not in (1, 2):
        issues.append("copyright 需要选择 1 自制或 2 转载")
    else:
        fields["copyright"] = mode
        if mode == 2 and "source" not in fields:
            issues.append("转载需要填写 source")
        if mode == 1 and "source" in fields:
            issues.append("自制请清空转载来源 source")
    flags = []
    for key in ("no_reprint", "only_self", "close_reply", "close_danmu"):
        if type(cfg[key]) is not bool:
            raise ValueError(f"{key} 需要 true 或 false")
        if key.startswith("close_"):
            if cfg[key]:
                flags.append("--up-" + key.replace("_", "-"))
        else:
            fields["is_only_self" if key == "only_self" else key] = int(cfg[key])
    return fields, flags, issues


def check_config(root):
    # 与正式投稿共用校验规则。无需视频文件或登录，不输出具体来源和动态内容。
    try:
        cfg = json.loads((root / "biliup.json").read_text(encoding="utf-8"))
        if not isinstance(cfg, dict):
            raise ValueError()
        _, _, issues = config_options(cfg)
    except (OSError, ValueError, KeyError):
        print("投稿配置缺失、字段不全或格式错误，请核对 biliup.json")
        return 1
    if issues:
        print(*issues, sep="\n")
        return 1
    print("投稿默认配置检查通过，实际稿件仍需逐条复核")
    return 0


def prepare(root, folder, cfg, recording, kind, dtime=None):
    videos = [p for p in folder.iterdir() if p.suffix.lower() == ".mp4" and p.is_file()]
    if len(videos) != 1:
        raise ValueError("请指定只含一个 MP4 的成片目录")
    video, cover = videos[0], folder / "封面.jpg"
    title = (folder / "投稿标题.txt").read_text(encoding="utf-8-sig").strip()
    if not title or not cover.is_file() or not cover.stat().st_size or not video.stat().st_size:
        raise ValueError("请检查标题、封面和视频，文件必须存在且非空")
    fields = metadata(root, recording, kind, title)
    fields["cover"] = str(cover)
    options, flags, issues = config_options(cfg)
    fields.update(options)
    if dtime is not None:
        if not time.time() + 14400 < dtime <= 4294967295:
            issues.append("定时需要距提交超过 4 小时的 Unix 秒时间戳")
        fields["dtime"] = dtime
    args = [f"--{k.replace('_', '-')}={v}" for k, v in fields.items()]
    return [*args, *flags, str(video)], issues


def main(project=None):
    root = Path(project or Path.cwd()).resolve()
    if sys.argv[1:] == ["--check-config"]:
        return check_config(root)
    cli = root / ".tools/single_zone"
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False,
                                     epilog="单独运行 submit.py --check-config 可离线核对投稿默认设置，无需成片。")
    parser.add_argument("folder", type=Path, help="单条成片目录")
    parser.add_argument("--source", help="本条转载来源")
    parser.add_argument("--recording", type=Path, required=True, help="原始录播文件，优先使用已登记的团体、姓名和日期")
    parser.add_argument("--kind", choices=["电台", "直播"], required=True)
    parser.add_argument("--statement", choices=["含AI生成内容", "无需标注"], help="本条创作声明")
    parser.add_argument("--dynamic", help="本条动态文案")
    parser.add_argument("--dtime", type=int, help="定时发布的 Unix 秒时间戳")
    parser.add_argument("--check", action="store_true", help="逐条投稿预检，参数或本地文件缺失时返回失败")
    parser.add_argument("--submit", action="store_true", help="确认后执行真实投稿")
    opts = parser.parse_args()
    try:
        cfg = json.loads((root / "biliup.json").read_text(encoding="utf-8"))
        if not isinstance(cfg, dict):
            raise ValueError("biliup.json 需要 JSON 对象")
        for key in ("source", "statement", "dynamic"):
            if getattr(opts, key) is not None:
                cfg[key] = getattr(opts, key)
        args, issues = prepare(root, opts.folder.resolve(), cfg, opts.recording, opts.kind, opts.dtime)
        print("本地投稿预览", f"创作声明 {cfg['statement'] or '待确认'}", *args, *issues, sep="\n")
        if not opts.submit and not opts.check:
            return 0
        if issues:
            parser.error("请先补齐或修正投稿参数")
        if not cli.is_file() or not cli.stat().st_size:
            parser.error("缺少投稿工具，请从项目根目录运行技能中的 scripts/uploader/build.sh")
        if not COOKIE.is_file() or not COOKIE.stat().st_size:
            parser.error("请先在本机完成 B 站登录")
        if Path(args[-1]).stem != (opts.folder / "投稿标题.txt").read_text(encoding="utf-8-sig").strip():
            parser.error("待审视频与标题文件不一致")
        if not opts.submit:
            return 0
        if input("将上传并提交以上稿件，输入「确认投稿」继续：") != "确认投稿":
            return 1
        if opts.dtime and opts.dtime <= time.time() + 14400:
            parser.error("定时时间已不足 4 小时")
        return subprocess.run([cli, "--user-cookie", COOKIE, "--submit", *args],
                              cwd=cli.parent).returncode
    except (OSError, ValueError, KeyError, EOFError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
