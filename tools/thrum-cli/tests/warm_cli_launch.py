#!/usr/bin/env python3
"""Warm macOS first-launch scanning for `thrum` and static CLI fixture scripts.

On macOS APFS, `cargo test --no-run` (invoked on every `cargo nextest run`,
including solo retries) uplifts `target/debug/thrum` to a new inode even when
nothing was recompiled. Under concurrent builds or test binaries, the first
`execve` of that fresh inode (or of newly checked-out fixture scripts) can
block in `syspolicyd` at `_dyld_start + 0` for 5 to 16 s. Running one no-op
launch here completes that scan once before any test timer starts.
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
    thrum = target_dir / "debug" / "thrum"
    if thrum.is_file():
        subprocess.run(
            [str(thrum), "--version"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            check=True,
        )

    fixture_bin = root / "tools/thrum-cli/tests/fixtures/bin"
    warm_env = dict(os.environ, THRUM_WARM_LAUNCH="1")
    for name in (
        "cargo",
        "open-tools",
        "rules-entry",
        "rustc",
        "test-host",
        "wasm-bindgen",
        "wasm-bindgen-locked",
    ):
        script = fixture_bin / name
        if script.is_file():
            subprocess.run(
                [str(script)],
                env=warm_env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=True,
            )
    return 0


if __name__ == "__main__":
    sys.exit(main())
