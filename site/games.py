#!/usr/bin/env python3
"""Export the showcase's games into target/site-games, where site/build.py takes them from.

    python3 site/games.py                      # those that are missing there
    python3 site/games.py rollaway island      # these, again
    python3 site/games.py --pack games.tar     # all of them in one file, for the release the workflow reads

A game is built with this checkout's engine and tool, and the engine once for all of them. An engine scene, such as the
coast, is built by `./dev scene` and put into its folder by `thrum-cook release-folder`. Neither opens a window.
"""
import argparse
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tarfile
import time
import tomllib

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
OUT = ROOT / "target/site-games"
WORK = ROOT / "target/site-work"
THRUM = ROOT / "target/debug/thrum"


def run(*command, folder=ROOT, **options):
    print("$", " ".join(map(str, command)), flush=True)
    subprocess.run([str(part) for part in command], cwd=folder, check=True, **options)


def template(name, folder):
    """A game exactly as `thrum new` writes it."""
    shutil.rmtree(folder, ignore_errors=True)
    folder.parent.mkdir(parents=True, exist_ok=True)
    run(THRUM, "new", folder.name, "--template", name, folder=folder.parent, stdout=subprocess.DEVNULL)


def export(game):
    slug, source = game["slug"], ROOT / game["source"]
    if source.parent.name == "templates":
        folder = WORK / slug
        template(source.name, folder)
    else:
        folder = source
    run(THRUM, "check", "--cook", folder=folder)
    run(THRUM, "export", "--web", "--out", OUT / slug, folder=folder)


def scene(game):
    """`./dev scene --web` builds a scene and then serves it, so it is stopped once it says where."""
    built = WORK / game["slug"]
    built.mkdir(parents=True, exist_ok=True)
    log = built / "build.log"
    with log.open("w") as out:
        command = subprocess.Popen(["./dev", "scene", game["source"], "--web"], cwd=ROOT, stdout=out, stderr=out,
                                   env={**os.environ, "THRUM_SCENE_OUTPUT": str(built)}, start_new_session=True)
        try:
            while "SCENE_URL=" not in log.read_text():
                if command.poll() is not None:
                    sys.exit(f"building {game['source']} failed: {log.read_text()[-2000:]}")
                time.sleep(0.5)
        finally:
            if command.poll() is None:
                os.killpg(command.pid, signal.SIGINT)
            command.wait()
    run(ROOT / "target/release/thrum-cook", "release-folder", SITE / "scenes" / game["slug"] / "release.json",
        built / "web", OUT / game["slug"], "--store", built / "store")


def pack(games, to):
    """The games' folders in one file whose bytes depend on nothing but theirs."""
    def plain(entry):
        entry.uid = entry.gid = entry.mtime = 0
        entry.uname = entry.gname = ""
        entry.mode = 0o644
        return entry
    with tarfile.open(to, "w") as out:
        for game in sorted(games, key=lambda game: game["slug"]):
            for path in sorted((OUT / game["slug"]).rglob("*")):
                if path.is_file():
                    out.add(path, path.relative_to(OUT).as_posix(), filter=plain)
    print(f"{to}: {Path(to).stat().st_size / 1e6:.0f} MB")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("games", nargs="*")
    parser.add_argument("--pack", type=Path)
    args = parser.parse_args()
    known = {game["slug"]: game for game in tomllib.loads((SITE / "games.toml").read_text())["game"]}
    if unknown := set(args.games) - set(known):
        parser.error(f"{', '.join(sorted(unknown))} is in no row of games.toml, which has {', '.join(known)}")
    wanted = args.games or [slug for slug in known if not (OUT / slug / "index.html").is_file()]
    if wanted:
        OUT.mkdir(parents=True, exist_ok=True)
        run("./dev", "cargo", "build", "--quiet", "--locked", "--offline", "-p", "thrum-cli")
        for slug in wanted:
            {"export": export, "scene": scene}[known[slug]["kind"]](known[slug])
    if args.pack:
        pack(known.values(), args.pack)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(f"{Path(str(error.cmd[0])).name} failed ({error.returncode})")
