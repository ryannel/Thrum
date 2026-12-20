"""Package a lighting inspection run: lossless PNG stills, off|screen pairs,
native-size crops and a lossless movie with submitted frame spacing.

    python3 examples/lighting/package_inspection.py <run> <review> [--crops name=x,y,w,h ...]
"""
import argparse
import csv
import hashlib
import json
from pathlib import Path
import subprocess

WIDTH, HEIGHT = 1920, 1080
# Native-size crops: view-hour still, then x, y, width, height in pixels.
CROPS = {
    "red-foot": ("red", (560, 560, 800, 450)),
    "grey-foot": ("grey", (560, 560, 800, 450)),
    "roof-underside": ("porch", (560, 0, 800, 450)),
}


def png(raw, path, crop=None):
    filters = ["-vf", "crop={2}:{3}:{0}:{1}".format(*crop)] if crop else []
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba",
                    "-s", f"{WIDTH}x{HEIGHT}", "-i", str(raw), *filters, "-frames:v", "1", str(path)],
                   check=True)


def pair(left, right, path):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(left), "-i", str(right),
                    "-filter_complex", "hstack=inputs=2", str(path)], check=True)


def movie(folder, path):
    """A 30 Hz lossless movie: each slot shows the newest frame submitted by then,
    so a skipped opportunity holds the previous image for its elapsed gap."""
    rows = list(csv.DictReader((folder / "frames.csv").open()))
    times = [int(row["submitted_elapsed_ns"]) / 1e9 for row in rows]
    times = [time - times[0] for time in times]
    slots = int(times[-1] * 30) + 1
    encoder = subprocess.Popen(
        ["ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba",
         "-s", f"{WIDTH}x{HEIGHT}", "-r", "30", "-i", "-", "-c:v", "libx264rgb", "-crf", "0",
         "-preset", "veryfast", str(path)], stdin=subprocess.PIPE)
    shown = 0
    for slot in range(slots):
        while shown + 1 < len(rows) and times[shown + 1] <= slot / 30 + 1e-6:
            shown += 1
        encoder.stdin.write((folder / rows[shown]["file"]).read_bytes())
    encoder.stdin.close()
    if encoder.wait():
        raise RuntimeError("movie encoding failed")
    return len(rows)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("run", type=Path)
    parser.add_argument("review", type=Path)
    args = parser.parse_args()
    args.review.mkdir(parents=True, exist_ok=False)
    hashes = {}
    for arm in ("off", "screen"):
        for raw in sorted((args.run / arm).glob("*.rgba")):
            data = raw.read_bytes()
            if len(data) != WIDTH * HEIGHT * 4:
                raise ValueError(f"{raw} is not a {WIDTH}x{HEIGHT} RGBA frame")
            hashes[f"{arm}/{raw.name}"] = hashlib.sha256(data).hexdigest()
            png(raw, args.review / f"{raw.stem}-{arm}.png")
    for still in sorted({path.stem.rsplit("-", 1)[0] for path in args.review.glob("*-off.png")}):
        pair(args.review / f"{still}-off.png", args.review / f"{still}-screen.png",
             args.review / f"pair-{still}.png")
    for name, (view, crop) in CROPS.items():
        for hour in ("noon", "low"):
            for arm in ("off", "screen"):
                png(args.run / arm / f"{view}-{hour}.rgba", args.review / f"crop-{name}-{hour}-{arm}.png", crop)
            pair(args.review / f"crop-{name}-{hour}-off.png", args.review / f"crop-{name}-{hour}-screen.png",
                 args.review / f"pair-crop-{name}-{hour}.png")
    frames = 0
    if (args.run / "walk").exists():
        frames = movie(args.run / "walk", args.review / "walk.mkv")
    (args.review / "package.json").write_text(json.dumps(
        {"extent": [WIDTH, HEIGHT], "crops": CROPS, "walk_frames": frames, "rgba_sha256": hashes},
        indent=2) + "\n")


if __name__ == "__main__":
    main()
