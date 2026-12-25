#!/usr/bin/env python3
"""Make a picture or a film of a game ready for the site. Needs ffmpeg and cwebp, which the build does not.

    python3 site/pictures.py shoot <name> <the game's folder>  # play site/shots/<name>.json without a window, and take both
    python3 site/pictures.py picture <name> <from.png>     # site/pictures/<name>-800.webp and -1600, and -2560 of a wide one
    python3 site/pictures.py film <name> <from.mp4>        # site/films/<name>.mp4, 960 wide and small

`thrum shot` plays a game's script, and its row in games.toml says which second is the picture (`still`), which seconds are
the film (`film`) and in which scene to start (`scene`). An engine scene is taken from the page instead, with
`node site/look.mjs play OUT coast --at 6 --film`.
"""
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

SITE = Path(__file__).resolve().parent
THRUM = SITE.parent / "target/debug/thrum"


def run(*command):
    subprocess.run([str(part) for part in command], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)


def width(path):
    return int(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "stream=width", "-of", "csv=p=0", path],
                              check=True, capture_output=True, text=True).stdout.split(",")[0])


def picture(name, source):
    for wide in (800, 1600, 2560):
        if wide > width(source):
            break
        with tempfile.TemporaryDirectory() as scratch:
            small = Path(scratch) / "small.png"
            run("ffmpeg", "-v", "error", "-i", source, "-vf", f"scale={wide}:-2:flags=lanczos", small)
            out = SITE / "pictures" / f"{name}-{wide}.webp"
            run("cwebp", "-quiet", "-m", "6", "-q", "76" if wide < 2560 else "70", "-sharp_yuv", small, "-o", out)
            print(out.name, out.stat().st_size)


def film(name, source):
    out = SITE / "films" / f"{name}.mp4"
    run("ffmpeg", "-v", "error", "-y", "-i", source, "-an", "-vf", "scale=960:-2:flags=lanczos,fps=30", "-c:v", "libx264",
        "-preset", "veryslow", "-crf", "27", "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-map_metadata", "-1", out)
    print(out.name, out.stat().st_size)


def shoot(name, project):
    game = next(game for game in tomllib.loads((SITE / "games.toml").read_text())["game"] if game["slug"] == name)
    with tempfile.TemporaryDirectory() as scratch:
        frames = Path(scratch) / "frames"
        scene = ["--scene", game["scene"]] if "scene" in game else []
        subprocess.run([THRUM, "shot", frames, "--plan", SITE / "shots" / f"{name}.json", "--size", "1600x900", *scene],
                       cwd=project, check=True)
        picture(name, frames / f"{round(game['still'] * 30):04d}.png")
        first, last = game["film"]
        joined = Path(scratch) / "film.mp4"
        run("ffmpeg", "-v", "error", "-framerate", "30", "-start_number", round(first * 30), "-i", frames / "%04d.png",
            "-t", last - first, "-c:v", "libx264", "-crf", "12", "-preset", "fast", "-pix_fmt", "yuv420p", joined)
        film(name, joined)


if __name__ == "__main__":
    if len(sys.argv) != 4 or sys.argv[1] not in ("shoot", "picture", "film"):
        sys.exit(__doc__)
    {"shoot": shoot, "picture": picture, "film": film}[sys.argv[1]](sys.argv[2], Path(sys.argv[3]))
