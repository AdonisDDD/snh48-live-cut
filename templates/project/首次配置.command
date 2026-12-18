#!/usr/bin/env python3
"""在用户自己的终端一次准备本机凭据。无投稿入口，不把 Token 交给其他进程。"""
import argparse
import getpass
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import warnings

ROOT = Path(__file__).resolve().parent


def present(path):
    if path.is_symlink() or path.parent.resolve() != path.parent:
        raise ValueError("配置路径含符号链接，已保留原文件，请在本机核实")
    if not path.exists():
        return False
    if not path.is_file():
        raise ValueError("配置路径应指向普通文件")
    return path.stat().st_size > 0


def store(path, value):
    if present(path):
        raise ValueError("已有非空凭据，跳过写入")
    with tempfile.TemporaryDirectory(dir=path.parent) as work:
        temp = Path(work) / "new"
        temp.write_bytes(value)
        temp.chmod(0o600)
        if path.exists() and not present(path):
            temp.replace(path)
        else:
            os.link(temp, path)


def token(root):
    path = root / "Config/livetoken.config"
    # 安装后可能另建仓库、改过忽略规则，或已将文件强制加入索引。
    if any((d / ".git").exists() for d in (root, *root.parents)):
        check = subprocess.run(["git", "-c", "core.fsmonitor=false", "check-ignore", "-q",
                                "--", path.relative_to(root)], cwd=root, capture_output=True)
        if check.returncode:
            raise ValueError("Git 未忽略直播凭据或已跟踪文件，请先用 --protect-git 核查，未写入凭据")
    if present(path):
        print("已有直播凭据，保留原文件。")
        return
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with warnings.catch_warnings():
        warnings.simplefilter("error", getpass.GetPassWarning)
        value = getpass.getpass("请粘贴自己的直播 Token，输入隐藏。直接回车可稍后配置。").strip()
    if not value:
        print("已跳过直播凭据。")
        return
    if not all(33 <= ord(c) <= 126 for c in value):
        raise ValueError("凭据应为不含空格的单行文本，未保存")
    store(path, (value + "\n").encode("ascii"))
    print("直播凭据已保存在本机，未发起直播请求。")


def login(root):
    path = Path.home().resolve() / ".config/IdolCut/cookies.json"
    if present(path):
        print("已有 B 站登录文件，保留原文件。")
        return
    cli = root / ".tools/biliup"
    if not cli.is_file() or not os.access(cli, os.X_OK):
        raise ValueError("B 站登录工具尚未就绪，请由 Codex 补齐后再扫码")
    if input("输入 y 开始 B 站登录，选择扫码登录后用手机客户端确认。回车可跳过。").strip().lower() != "y":
        print("已跳过 B 站登录。")
        return
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as work:
        # 登录失败不留下残缺账号文件，结束时移除二维码。
        cookie = Path(work) / "cookies.json"
        subprocess.run([cli, "--user-cookie", cookie, "login"], cwd=work, check=True)
        if not present(cookie):
            raise ValueError("登录工具未生成登录文件")
        raw = cookie.read_bytes()
        try:
            data = json.loads(raw)
        except (ValueError, UnicodeError):
            data = None
        if not isinstance(data, dict) or not data:
            raise ValueError("登录文件格式异常，请重新扫码")
        store(path, raw)
    print("B 站登录文件已保存在本机，尚未核实账号。")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--token-only", action="store_true", help="只补直播凭据")
    group.add_argument("--bili-only", action="store_true", help="只补 B 站登录")
    args = parser.parse_args()
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        parser.error("只允许在本机交互式终端使用，请勿通过聊天、管道或命令参数传递凭据")
    os.umask(0o077)
    print("本机首次配置。不会投稿、下载回放或改写已有非空凭据。")
    failed = False
    for enabled, action in ((not args.bili_only, token), (not args.token_only, login)):
        if not enabled:
            continue
        try:
            action(ROOT)
        except ValueError as exc:
            print(exc, file=sys.stderr)
            failed = True
        except (getpass.GetPassWarning, OSError, subprocess.CalledProcessError):
            print("此项未完成，请检查终端、工具或文件权限。", file=sys.stderr)
            failed = True
    print("回到 Codex 回复已完成的项目和普通设置。请勿发送 Token、Cookie 或二维码。")
    return int(failed)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (EOFError, KeyboardInterrupt):
        raise SystemExit("已停止，已保存的配置继续有效。")
