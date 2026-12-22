#!/usr/bin/env python3
"""Launch `thrum-lightbake-worker` once before any test that starts it is timed.

macOS scans a freshly built program on its first launch. On a busy Mac that takes longer than the
tests wait for the jobs they start (see `tools/thrum-cli/tests/warm_cli_launch.py`).
"""

import os
from pathlib import Path
import subprocess
import sys


def main():
    if sys.platform != "darwin":
        return 0
    root = Path(__file__).resolve().parents[3]
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR") or (root / "target"))
    worker = target_dir / "debug" / "thrum-lightbake-worker"
    if worker.is_file():
        subprocess.run([str(worker), "--version"], stdout=subprocess.DEVNULL, check=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
