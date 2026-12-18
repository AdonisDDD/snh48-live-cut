"""核对 B 站实际分区。审核中可用 --aid 只回读创作中心。"""
import argparse
import json
import re
from pathlib import Path
from urllib.request import Request, urlopen

from http.client import HTTPSConnection, HTTPException
from contextlib import closing

from bili_submit import COOKIE


def creator_view(aid):
    cookies = json.loads(COOKIE.read_text(encoding="utf-8"))["cookie_info"]["cookies"]
    session = next((c["value"] for c in cookies if c["name"] == "SESSDATA"), None)
    if not isinstance(session, str) or not session or not session.isascii() or not session.isprintable():
        raise ValueError("请先登录 B 站")
    with closing(HTTPSConnection("member.bilibili.com", timeout=12)) as conn:
        conn.request("GET", f"/x/vupre/web/archive/view?aid={int(aid)}", headers={
            "Cookie": "SESSDATA=" + session,
            "Referer": "https://member.bilibili.com/platform/upload/video/frame",
            "User-Agent": "Mozilla/5.0",
        })
        result = json.load(conn.getresponse())
    if result.get("code") != 0:
        raise ValueError("无法读取创作中心稿件，请检查登录状态和稿件归属")
    return result["data"]["archive"]


def main(project=None):
    root = Path(project or Path.cwd()).resolve()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bvid")
    parser.add_argument("--aid", type=int, help="投稿回执中的数字 AV 号，仅查询创作中心")
    args = parser.parse_args()
    bv = args.bvid
    if not re.fullmatch(r"BV[A-Za-z0-9]{10}", bv):
        parser.error("需要完整 BV 号")
    try:
        cfg = json.loads((root / "biliup.json").read_text(encoding="utf-8"))
        expected = cfg["tid"]
        actual = None
        if args.aid is not None:
            if args.aid <= 0:
                parser.error("需要正整数 AV 号")
            archive = creator_view(args.aid)
            if str(archive.get("aid")) != str(args.aid):
                parser.error("创作中心返回的 AV 号不匹配")
            print(bv, archive["title"], "仅核对创作中心")
        else:
            req = Request("https://api.bilibili.com/x/web-interface/view?bvid=" + bv,
                          headers={"User-Agent": "Mozilla/5.0"})
            with urlopen(req, timeout=12) as response:
                result = json.load(response)
            if result.get("code") != 0 or not isinstance(result.get("data"), dict):
                parser.error(result.get("message") or "无法读取公开稿件")
            item = result["data"]
            if item.get("bvid") != bv:
                parser.error("返回的 BV 号不匹配")
            print(bv, item["title"])
            actual = item.get("tid")
            if not actual:
                parser.error("公开详情缺少 tid")
            print(f"投稿目标 tid={expected}  公开详情 tid={actual}")
            archive = creator_view(item["aid"])
        if archive.get("bvid") != bv:
            parser.error("创作中心返回的稿件不匹配")
        zone = archive.get("human_type2")
        if not isinstance(zone, dict) or "id" not in zone or not archive.get("tid"):
            parser.error("创作中心未返回完整分区")
        print("创作中心", archive.get("state_desc"), "tid", archive["tid"],
              "human_type2", zone["id"], zone.get("name") or "未指定",
              "声明", (archive.get("creation_statement") or {}).get("content"))
        matched = (actual is None or actual == expected) and expected == archive["tid"] and zone["id"] == cfg["human_type2"]
        print("分区一致" if matched else "分区不一致")
        return 0 if matched else 1
    except (OSError, ValueError, KeyError, HTTPException, TypeError):
        parser.error("无法核实分区，请检查本机登录、投稿配置和网络状态")


if __name__ == "__main__":
    raise SystemExit(main())
