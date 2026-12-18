"""把通用工具安装到当前工作目录。默认只写缺少的文件，不访问网络。"""
import argparse
import hashlib
from pathlib import Path
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile

SKILL = Path(__file__).resolve().parents[1]
ROOT = Path.cwd().resolve()
MODEL = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17"
WEIGHTS = ("model.int8.onnx", "tokens.txt")
CORE = ("Cargo.lock", "Cargo.toml", "src/cut.rs", "src/designs.rs", "src/main.rs", "src/media.rs",
        "src/members.rs", "src/pipeline.rs", "src/profile.rs", "src/recordings.rs",
        "src/replay.rs", "src/setup.rs", "src/work.rs")
PRIVATE_PATHS = ("Config/", "data/", "Source/", "Export/", ".tmp/", ".tools/",
                 "biliup.json", "live/resources/")
UPLOADER = ("build.sh", "Cargo.toml", "Cargo.lock", "single_zone.rs", "biliup-LICENSE",
            "ORIGIN.md", "biliup/client.rs", "biliup/error.rs", "biliup/lib.rs",
            "biliup/uploader.rs", "biliup/uploader/bilibili.rs", "biliup/uploader/credential.rs",
            "biliup/uploader/line.rs", "biliup/uploader/line/upos.rs")


def layout():
    # 保留模板授权，避免覆盖用户项目自己的 LICENSE。
    yield "LICENSE", "LICENSE.snh48-live-cut"
    for name in ("idolcut", "analyze.py", "render.py", "submit.py", "check_zone.py",
                 "B站登录.command", "首次配置.command", "README.md", "README.en.md",
                 *(f"live/{p}" for p in CORE)):
        yield f"templates/project/{name}", name
    for name in ("Cargo.toml", "Cargo.lock", "src/members.sql", "src/main.rs"):
        yield f"templates/member-bootstrap/{name}", f"tools/member-bootstrap/{name}"
    for name in ("bili_submit.py", "bili_check_zone.py"):
        yield f"scripts/{name}", f"tools/bilibili/{name}"
    for name in UPLOADER:
        yield f"scripts/uploader/{name}", f"uploader/{name}"
    yield "references/biliup.example.json", "biliup.json"


def safe(name):
    path = ROOT / name
    if path.resolve() != path or path.is_symlink():
        raise SystemExit(f"路径含符号链接，已停止 {name}")
    return path


def git_output(*args, data=None, allowed=(0,)):
    try:
        proc = subprocess.run(["git", "-c", "core.fsmonitor=false", *args], cwd=ROOT,
                              input=data, capture_output=True)
    except OSError:
        raise SystemExit("无法运行 Git，未完成本地资料保护检查") from None
    if proc.returncode not in allowed:
        raise SystemExit("Git 无法核实本地资料的忽略状态，请先检查工作区")
    return proc.stdout


def protect_git():
    """只追加规则，不读取账号内容，不改动 Git 索引。目录规则也要覆盖未来创建的文件。"""
    ignore = safe(".gitignore")
    if ignore.exists() and (not ignore.is_file() or ignore.stat().st_nlink != 1):
        raise SystemExit(".gitignore 不是独立普通文件，已停止写入")
    original = ignore.read_bytes() if ignore.exists() else b""
    if b"\0" in original:
        raise SystemExit(".gitignore 含空字节，请检查文件编码")
    lines = original.splitlines()
    in_repo = any((d / ".git").exists() for d in (ROOT, *ROOT.parents))
    probes = {p: (p + ".idolcut-check" if p.endswith("/") else p).encode()
              for p in PRIVATE_PATHS}
    probes["Config/"] = b"Config/livetoken.config"

    def uncovered():
        ignored = git_output("check-ignore", "--no-index", "-z", "--stdin",
                             data=b"\0".join(probes.values()) + b"\0", allowed=(0, 1))
        matches = set(ignored.split(b"\0"))
        return {path for path, test in probes.items() if test not in matches}

    # 旧文件可能先忽略目录、随后又以 ! 重新纳入。只在原规则失效时重新追加。
    ineffective = uncovered() if in_repo else set()
    last_exception = max((i for i, line in enumerate(lines) if line.startswith(b"!")), default=-1)
    existing = set(lines if in_repo else lines[last_exception + 1:])
    missing = [b"/" + path.encode() for path in PRIVATE_PATHS
               if b"/" + path.encode() not in existing or path in ineffective]
    if missing:
        eol = b"\r\n" if b"\r\n" in original else b"\n"
        prefix = eol if original and not original.endswith(b"\n") else b""
        with ignore.open("ab") as file:
            file.write(prefix + eol.join(missing) + eol)
    if in_repo:
        tracked = git_output("ls-files", "--cached", "-z", "--", *PRIVATE_PATHS)
        if tracked:
            raise SystemExit("本地资料路径中已有 Git 跟踪或暂存的文件。忽略规则不能取消跟踪。"
                             "请先核对索引和提交历史，未改动索引，暂勿填写凭据。")
        if uncovered() or git_output("ls-files", "--others", "--exclude-standard",
                                     "-z", "--", *PRIVATE_PATHS):
            raise SystemExit("仍有本地资料未被 Git 忽略，暂勿填写凭据")
        print("已用 Git 核实本地配置、名册、数据库、工具和媒体的忽略规则")
    else:
        print("已准备 .gitignore，当前目录不在 Git 工作区内")


def install(protect_only=False):
    if ROOT == SKILL or SKILL in ROOT.parents or ROOT == SKILL.parent or ROOT.name == ".agents":
        raise SystemExit("请在目标项目根目录执行，不能向技能目录写入项目资料")
    if protect_only:
        protect_git()
        return
    files = [(SKILL / src, safe(dest)) for src, dest in layout()]
    marker = safe(".idolcut-project")
    if marker.exists() and marker.read_bytes() != b"snh48-live-cut\n":
        raise SystemExit("项目标识冲突，请检查现有工具")
    for src, dst in files:
        if not src.is_file() or src.resolve() != src:
            raise SystemExit(f"模板无效 {src.name}")
        if dst.exists() and not dst.is_file():
            raise SystemExit(f"目标不是普通文件 {dst.name}")
        if (not marker.exists() and dst.exists() and dst.name not in ("README.md", "README.en.md", "biliup.json")
                and src.read_bytes() != dst.read_bytes()):
            raise SystemExit(f"检测到现有实现 {dst.relative_to(ROOT)}，请复用并按缺项整合")
    protect_git()
    for name in ("Source", "Config", "data", "Export", ".tmp", ".tools",
                 "live/resources", ".tmp/live/target", ".tmp/member-build"):
        safe(name).mkdir(mode=0o700, parents=True, exist_ok=True)
    if not marker.exists():
        marker.write_bytes(b"snh48-live-cut\n")
    added = 0
    for src, dst in files:
        if dst.exists():
            continue
        dst.parent.mkdir(parents=True, exist_ok=True)
        with dst.open("xb") as output:
            output.write(src.read_bytes())
        if dst.name in ("idolcut", "B站登录.command", "首次配置.command", "build.sh"):
            dst.chmod(0o755)
        added += 1
    print(f"项目已补齐 {added} 个模板文件，保留已有文件。", flush=True)


def build(online):
    for folder, target in (("tools/member-bootstrap", ".tmp/member-build"),
                           ("live", ".tmp/live/target")):
        subprocess.run(["cargo", "build", "--locked", "--quiet", *([] if online else ["--offline"]),
                        "--manifest-path", folder + "/Cargo.toml", "--target-dir", target], check=True)
    help_text = subprocess.check_output(["./idolcut", "--help"], text=True)
    print(help_text, flush=True)
    if "db init" in help_text:
        subprocess.run(["./idolcut", "db", "init"], check=True)
    else:
        print("已有项目缺少 db init，请先按项目准备指南整合创意库，原代码已保留")


def media(online):
    for cmd in ("ffmpeg", "ffprobe"):
        if not shutil.which(cmd):
            raise SystemExit(f"缺少 {cmd}，请先准备 FFmpeg")
    default = safe(".tmp/venv") / "bin/python3"
    python = os.environ.get("IDOLCUT_PYTHON") or str(default)
    if not Path(python).is_file():
        if not online or os.environ.get("IDOLCUT_PYTHON"):
            raise SystemExit("缺少媒体环境，请指定 IDOLCUT_PYTHON 绝对路径或获准后加 --online")
        subprocess.run([shutil.which("python3.11") or sys.executable, "-m", "venv", ".tmp/venv"], check=True)
    check = [python, "-B", "-c", "import numpy, sherpa_onnx, PIL.ImageFont"]
    if subprocess.run(check, stderr=subprocess.DEVNULL).returncode:
        if not online or os.environ.get("IDOLCUT_PYTHON"):
            raise SystemExit("Python 环境缺少 numpy、sherpa-onnx 或 Pillow，未更改外部环境")
        subprocess.run([python, "-m", "pip", "install", "numpy", "sherpa-onnx", "Pillow"], check=True)
        subprocess.run(check, check=True)
    dest = [safe(".tmp/" + name) for name in WEIGHTS]
    if all(p.is_file() and p.stat().st_size for p in dest):
        print("已找到本地模型和词表")
        return
    if any(p.exists() for p in dest) or not online:
        raise SystemExit("请检查 .tmp 中配套的模型和词表。仅在两者都不存在且允许联网时自动准备")
    with tempfile.TemporaryDirectory(dir=ROOT / ".tmp") as work:
        base = Path(work)
        archive = base / "model.tar.bz2"
        url = f"https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/{MODEL}.tar.bz2"
        subprocess.run(["curl", "-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
                        "--max-time", "900", "-o", str(archive), url], check=True)
        with tarfile.open(archive, "r:bz2") as tar:
            for name in WEIGHTS:
                item = tar.getmember(f"{MODEL}/{name}")
                if not item.isfile() or not 0 < item.size < 512 * 1024**2:
                    raise SystemExit("模型包格式异常")
                with tar.extractfile(item) as file, (base / name).open("xb") as out:
                    shutil.copyfileobj(file, out)
        for path in dest:
            os.link(base / path.name, path)


def account_cli(online, local):
    """只安装登录和合集工具。不会登录或读取账号。"""
    target = safe(".tools/biliup")
    if target.exists():
        if not target.is_file() or not target.stat().st_size or not os.access(target, os.X_OK):
            raise SystemExit("已有 .tools/biliup 不可执行，已保留原文件，请检查安装")
        print("沿用已有 .tools/biliup，请检查版本和 season --help")
        return
    machine = {"arm64": "aarch64", "amd64": "x86_64"}.get(platform.machine().lower(),
                                                            platform.machine().lower())
    system = {"Darwin": "macos", "Linux": "linux"}.get(platform.system())
    key = f"{machine}-{system}"
    # 上游 v1.3.8 Release 资产摘要，仅校验工具包，不用于回放去重。
    checks = {
        "aarch64-macos": "49fd2c5c9aa32365838695310cb7892ce4c62be94bceb6e728abce4264789488",
        "aarch64-linux": "b7750b66eaf801899a3b89a693efe62f09f492a72fafe265ff0fe3f4b6fe681d",
        "x86_64-linux": "1dd2d1c6128923e11210328f3cc0d07d2360cc02d506358b06b8a8605f6a33e5",
    }
    if key not in checks:
        raise SystemExit("此系统未配置匹配的工具包，请从上游核对适合本机的 biliup CLI")
    name = f"biliupR-v1.3.8-{key}"
    with tempfile.TemporaryDirectory(dir=ROOT / ".tmp") as work:
        folder = Path(work)
        archive = folder / (name + ".tar.xz")
        if local:
            shutil.copyfile(local, archive)
        elif online:
            url = "https://github.com/biliup/biliup/releases/download/v1.3.8/" + archive.name
            subprocess.run(["curl", "-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
                            "--max-time", "600", "-o", str(archive), url], check=True)
        else:
            raise SystemExit("请提供 --bili-archive 本机发布包或获准后加 --online")
        digest = hashlib.sha256()
        with archive.open("rb") as data:
            for block in iter(lambda: data.read(1024 * 1024), b""):
                digest.update(block)
        if digest.hexdigest() != checks[key]:
            raise SystemExit("登录工具包校验失败，未安装")
        with tarfile.open(archive, "r:xz") as tar:
            for filename in ("biliup", "THIRD-PARTY-NOTICES.txt"):
                item = tar.getmember(name + "/" + filename)
                if not item.isfile():
                    raise SystemExit("登录工具包格式异常")
                with tar.extractfile(item) as src, (folder / filename).open("xb") as out:
                    shutil.copyfileobj(src, out)
        notice = safe(".tools/THIRD-PARTY-NOTICES.txt")
        if not notice.exists():
            os.link(folder / notice.name, notice)
        (folder / "biliup").chmod(0o755)
        os.link(folder / "biliup", target)
    print("已安装账号与合集工具，尚未登录")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--protect-git", action="store_true", help="只补齐并核实本地资料的 Git 忽略规则")
    parser.add_argument("--onboard", action="store_true", help="安装后准备项目、数据库和登录工具，汇总缺项，不自动登录")
    parser.add_argument("--build", action="store_true", help="编译两个 Rust 工具")
    parser.add_argument("--media", action="store_true", help="检查媒体环境和模型")
    parser.add_argument("--bili", action="store_true", help="仅准备 B 站登录与合集工具")
    parser.add_argument("--bili-archive", type=Path, help="指定本机官方 biliup 发布包")
    parser.add_argument("--online", action="store_true", help="允许所选阶段下载缺失依赖")
    args = parser.parse_args()
    if args.protect_git and any((args.onboard, args.build, args.media, args.bili, args.bili_archive, args.online)):
        parser.error("--protect-git 只能单独使用")
    install(args.protect_git)
    if args.onboard:
        # 任一准备步骤出错时，继续独立步骤，给 Codex 一份可合并处理的清单。
        pending = []
        for label, step in (
                ("项目构建和数据库", lambda: build(args.online)),
                ("登录工具", lambda: account_cli(args.online, args.bili_archive))):
            try:
                step()
            except (OSError, SystemExit, subprocess.CalledProcessError, tarfile.TarError, KeyError) as exc:
                pending.append(f"{label}待补齐（{exc}）")
        if not pending:
            print("基础工具已准备。Codex 请按安装后配置指南核实名册和回放接入，用 ./idolcut setup 汇总用户缺项。")
        else:
            print(*pending, sep="\n", file=sys.stderr)
        print("本机凭据入口为项目中的 首次配置.command。已有配置自动复用，不会自动登录。")
    elif args.build:
        build(args.online)
    if args.media:
        media(args.online)
    if not args.onboard and (args.bili or args.bili_archive):
        account_cli(args.online, args.bili_archive)
    if args.onboard and pending:
        raise SystemExit(1)
