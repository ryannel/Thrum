#!/usr/bin/env python3
"""Open two new games as `thrum export --web` leaves them, in a Chrome without a window.

    python3 scripts/exported_pages.py [2d | 3d]...

The 2D template is a sprite on a plain colour, exported without the 3D renderer: its ship has to be drawn and to go
where the key says. The 3D template has a person of its own in the middle, a model that the page fetches from its store:
she has to be drawn, and the page has to be silent until she jumps and to sound then. `scripts/exported_pages.mjs` holds
the pages to that. The games keep their builds in target/exported-pages, and the engine's is in THRUM_HOME.
"""
import os
from pathlib import Path
import shutil
import subprocess
import sys

import device_lock

ROOT = Path(__file__).resolve().parents[1]
WORK = ROOT / "target/exported-pages"
THRUM = ROOT / "target/debug/thrum"
TEMPLATES = ("2d", "3d")


def run(command, folder=ROOT, **options):
    subprocess.run([str(part) for part in command], cwd=folder, check=True, **options)


def export(template):
    """A new game of the template, as `thrum new` writes it with this checkout's engine, and its page's folder."""
    game, fresh = WORK / f"page-{template}", WORK / "new"
    shutil.rmtree(fresh, ignore_errors=True)
    fresh.mkdir(parents=True)
    run([THRUM, "new", game.name, "--template", template], fresh, stdout=subprocess.DEVNULL)
    if (game / "target").is_dir():
        (game / "target").rename(fresh / game.name / "target")
    shutil.rmtree(game, ignore_errors=True)
    (fresh / game.name).rename(game)
    run([THRUM, "export", "--web"], game)
    return next((game / "export").rglob("index.html")).parent


def main(templates):
    run([ROOT / "dev", "cargo", "build", "--quiet", "--locked", "--offline", "-p", "thrum-cli"])
    pages = [part for template in templates for part in (template, export(template))]
    look = ["node", ROOT / "scripts/exported_pages.mjs", WORK, *pages]
    return subprocess.run(device_lock.wrap(["gpu", "chrome"], look), cwd=ROOT).returncode


if __name__ == "__main__":
    if set(sys.argv[1:]) - set(TEMPLATES):
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    try:
        sys.exit(main(sys.argv[1:] or TEMPLATES))
    except subprocess.CalledProcessError as error:
        sys.exit(f"{os.path.basename(str(error.cmd[0]))} failed ({error.returncode})")
