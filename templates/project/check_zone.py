"""项目的 B 站分区核验入口。只读回查，不提交稿件。"""
from pathlib import Path
import sys

if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(root / "tools/bilibili"))
    from bili_check_zone import main

    raise SystemExit(main(root))
