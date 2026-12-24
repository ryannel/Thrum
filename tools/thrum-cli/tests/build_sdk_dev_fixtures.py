#!/usr/bin/env python3
"""Build both halves of the SDK feature test before Nextest starts its case timers."""

import os
from pathlib import Path
import subprocess
import sys


def main():
    root = Path(__file__).resolve().parents[3]
    sdk = (root / "tools/thrum-cli/support/sdk-package.txt").read_text().strip()
    fixtures = root / "target" / "wp28-fixture"
    env = dict(os.environ)
    env.setdefault("CARGO_BUILD_BUILD_DIR", str(root / "target"))
    cargo = env.get("CARGO", "cargo")
    for mode, flags in (
        ("dev", ("--no-default-features", "--features", "dev")),
        ("plain", ("--no-default-features",)),
        ("default", ()),
    ):
        binaries = ["--bin", "sdk-fixture-dev-link"]
        if mode == "dev":
            binaries = ["--bin", "sdk-fixture-dev-link-enabled", "--bin", "sdk-fixture-playtest"]
        subprocess.run(
            [cargo, "build", "--locked", "--offline", "--profile", "test",
             "-p", sdk, *binaries,
             "--target-dir", str(fixtures / mode), *flags],
            cwd=root, env=env, check=True,
        )
    nextest_env = os.environ.get("NEXTEST_ENV")
    if nextest_env is not None:
        with open(nextest_env, "a", encoding="utf-8") as output:
            print(f"THRUM_SDK_DEV_FIXTURES={fixtures}", file=output)
    return 0


if __name__ == "__main__":
    sys.exit(main())
