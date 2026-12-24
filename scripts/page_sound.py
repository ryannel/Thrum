#!/usr/bin/env python3
"""Hear a game's web page in Chrome: silence until the player jumps, and then the jump.

    python3 scripts/page_sound.py

The first-person template, linked to this checkout, is exported as `thrum export --web` does, served as it is and
opened in a Chrome without a window. `scripts/page_sound.mjs` presses the jump key and measures what the page sends to
its speakers, which are muted. The game keeps its builds in target/page-sound, so a second run compiles what changed.
"""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

import device_lock
from rust_compiler import CARGO

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / "target/page-sound"
GAME = WORK / "heard"


def run(command, folder=ROOT, **options):
    subprocess.run([str(part) for part in command], cwd=folder, check=True, **options)


def make():
    """The template as `thrum new` writes it, with the engine of this checkout in place of a published one."""
    fresh = WORK / "new"
    shutil.rmtree(fresh, ignore_errors=True)
    fresh.mkdir(parents=True)
    run([ROOT / "target/debug/thrum", "new", "heard", "--template", "first-person"], fresh)
    manifest = fresh / "heard/Cargo.toml"
    text = manifest.read_text()
    # The engine and the two crates it patches, in the order the manifest names them.
    folders = ["crates/thrum", "vendor/wgpu-core-30.0.1", "vendor/wgpu-hal-30.0.1"]
    text, found = re.subn(r'git = "[^"]*", rev = "[^"]*"',
                          lambda _: f"path = {json.dumps(str(ROOT / folders.pop(0)))}", text)
    assert found == 3, "thrum new writes another manifest now"
    manifest.write_text(text)
    if (GAME / "target").is_dir():
        (GAME / "target").rename(fresh / "heard/target")
    shutil.rmtree(GAME, ignore_errors=True)
    (fresh / "heard").rename(GAME)
    # The checkout's own entry point takes a finished lockfile.
    run([*CARGO, "metadata", "--quiet", "--offline", "--format-version", "1"], GAME, stdout=subprocess.DEVNULL)


def main():
    run([ROOT / "dev", "cargo", "build", "--quiet", "--locked", "--offline", "-p", "thrum-cli", "-p", "xtask"])
    make()
    run([ROOT / "target/debug/xtask", "play", "export", "--web"], GAME)
    page = next((GAME / "export").rglob("index.html")).parent
    listen = ["node", ROOT / "scripts/page_sound.mjs", page, WORK]
    return subprocess.run(device_lock.wrap(["gpu", "chrome"], listen), cwd=ROOT).returncode


if __name__ == "__main__":
    if sys.argv[1:]:
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as error:
        sys.exit(f"{os.path.basename(str(error.cmd[0]))} failed ({error.returncode})")
