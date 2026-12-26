#!/usr/bin/env python3
"""Export the showcase's games into target/site-games, where site/build.py takes them from.

    python3 site/games.py                      # those that are missing there
    python3 site/games.py rollaway island      # these, again
    python3 site/games.py --demos ../demos     # where the games that live outside this repository are
    python3 site/games.py --pack games.tar     # all of them in one file, for the release the workflow reads

A game is built with this checkout's engine and tool, and the engine once for all of them. An engine scene, such as the
coast, is built by `./dev scene` and put into its folder by `thrum-cook release-folder`. A row with `demo` is a game with a
repository of its own: its committed files are copied, `ports/<slug>.patch` brings them to this engine, and its code goes
beside the export as source.zip. Nothing here opens a window.
"""
import argparse
import io
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tarfile
import time
import tomllib
import zipfile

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


def demo(game, demos, folder):
    """The committed files of a game that lives elsewhere, on this checkout's engine."""
    source = demos / game["demo"]
    if not source.is_dir():
        sys.exit(f"{game['slug']} is made from {source}, which is not there. --demos names the folder")
    files = subprocess.run(["git", "-C", source, "archive", "--format=tar", "HEAD"], check=True, capture_output=True).stdout
    kept = WORK / f"{game['slug']}-target"
    if (folder / "target").is_dir():
        (folder / "target").rename(kept)
    shutil.rmtree(folder, ignore_errors=True)
    folder.mkdir(parents=True)
    if kept.is_dir():
        kept.rename(folder / "target")
    with tarfile.open(fileobj=io.BytesIO(files)) as archive:
        archive.extractall(folder, filter="data")
    (folder / "Cargo.toml").write_text(manifest(folder, f'path = "{ROOT / "crates/sdk"}"'))
    (folder / "Cargo.lock").unlink(missing_ok=True)
    port = SITE / "ports" / f"{game['slug']}.patch"
    if port.is_file():
        run("patch", "--silent", "-p1", "-i", port, folder=folder)


def manifest(folder, engine):
    """The game's Cargo.toml with one dependency, the engine at the place that `engine` says."""
    package = tomllib.loads((folder / "Cargo.toml").read_text())["package"]
    return ("[package]\n" + "".join(f'{key} = "{package[key]}"\n' for key in ("name", "version", "edition"))
            + f"\n[workspace]\n\n[dependencies]\nthrum = {{ {engine} }}\n")


def source_zip(game, folder, to):
    """The game's Rust and the scripts that draw its art and play its sound, with the same bytes each time."""
    repository = tomllib.loads((SITE / "facts.toml").read_text())["repository"]
    files = {path.relative_to(folder).as_posix(): path.read_bytes()
             for part in ("src", "tests", "tools") for path in (folder / part).rglob("*") if path.is_file()}
    files["Cargo.toml"] = manifest(folder, f'git = "{repository}"').encode()
    with zipfile.ZipFile(to, "w", zipfile.ZIP_DEFLATED) as archive:
        for name in sorted(files):
            entry = zipfile.ZipInfo(f"{game['slug']}/{name}", (2026, 1, 1, 0, 0, 0))
            entry.compress_type, entry.external_attr = zipfile.ZIP_DEFLATED, 0o644 << 16
            archive.writestr(entry, files[name])


def nameless(folder):
    """A program carries the paths it was built from. None may tell the world where this Mac's owner lives."""
    home = str(Path.home()).encode()
    if telling := [str(path) for path in sorted(folder.rglob("*")) if path.is_file() and home in path.read_bytes()]:
        sys.exit(f"{', '.join(telling)} names {home.decode()}. Build it again with that path mapped to another name")


def export(game, demos):
    slug, source = game["slug"], ROOT / game["source"]
    if "demo" in game:
        folder = WORK / slug
        demo(game, demos, folder)
    elif source.parent.name == "templates":
        folder = WORK / slug
        template(source.name, folder)
    else:
        folder = source
    run(THRUM, "check", "--cook", folder=folder)
    run(THRUM, "export", "--web", "--out", OUT / slug, folder=folder)
    if "demo" in game:
        source_zip(game, folder, OUT / slug / "source.zip")


def scene(game, _):
    """`./dev scene --web` builds a scene and then serves it, so it is stopped once it says where."""
    built = WORK / game["slug"]
    built.mkdir(parents=True, exist_ok=True)
    log = built / "build.log"
    # The last name that fits a path is the one it gets, so the narrower folder comes last.
    names = f"--remap-path-prefix={Path.home()}=home --remap-path-prefix={ROOT}=thrum"
    with log.open("w") as out:
        command = subprocess.Popen(["./dev", "scene", game["source"], "--web"], cwd=ROOT, stdout=out, stderr=out,
                                   env={**os.environ, "THRUM_SCENE_OUTPUT": str(built),
                                        "CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS": names}, start_new_session=True)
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
    parser.add_argument("--demos", type=Path, default=ROOT.parent / "thrum-projects/thrum-demos")
    args = parser.parse_args()
    known = {game["slug"]: game for game in tomllib.loads((SITE / "games.toml").read_text())["game"]}
    if unknown := set(args.games) - set(known):
        parser.error(f"{', '.join(sorted(unknown))} is in no row of games.toml, which has {', '.join(known)}")
    wanted = args.games or [slug for slug in known if not (OUT / slug / "index.html").is_file()]
    if wanted:
        OUT.mkdir(parents=True, exist_ok=True)
        run("./dev", "cargo", "build", "--quiet", "--locked", "--offline", "-p", "thrum-cli")
        for slug in wanted:
            {"export": export, "scene": scene}[known[slug]["kind"]](known[slug], args.demos)
            nameless(OUT / slug)
    if args.pack:
        nameless(OUT)
        pack(known.values(), args.pack)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        sys.exit(f"{Path(str(error.cmd[0])).name} failed ({error.returncode})")
