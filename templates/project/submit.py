"""项目的投稿入口。参数预览与提交逻辑在 snh48-live-cut 中。"""
from pathlib import Path
import sys

if __name__ == "__main__":
    root = Path(__file__).resolve().parent
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(root / "tools/bilibili"))
    from bili_submit import main

    raise SystemExit(main(root))
