"""Package a gloss inspection run: each view and Sun take with the original filter above the filtered chain.

    python3 examples/lighting/package_gloss.py <run> <review>

Stills are lossless PNG crops of the submitted 1920x1080 images. Takes are 60 Hz movies whose
slots show the newest frame submitted by then, and scrub takes pair the same Sun step.
"""
import csv
import json
from pathlib import Path
import subprocess
import sys

WIDTH, HEIGHT = 1920, 1080
TOP, ROWS = 380, 480
RAW = ["-f", "rawvideo", "-pix_fmt", "rgba"]


def crop(path):
    row = WIDTH * 4
    with path.open("rb") as file:
        file.seek(TOP * row)
        return file.read(ROWS * row)


def frames(folder):
    rows = list(csv.DictReader((folder / "frames.csv").open()))
    start = int(rows[0]["submitted_elapsed_ns"])
    return [(folder / row["file"], (int(row["submitted_elapsed_ns"]) - start) / 1e9) for row in rows]


def slots(taken):
    shown, result = 0, []
    for slot in range(int(taken[-1][1] * 60) + 1):
        while shown + 1 < len(taken) and taken[shown + 1][1] <= slot / 60 + 1e-6:
            shown += 1
        result.append(taken[shown][0])
    return result


def main(run, review):
    review.mkdir(parents=True, exist_ok=True)
    record = {"adapter": (run / "adapter.txt").read_text().splitlines(), "takes": {}}
    size = f"{WIDTH}x{2 * ROWS}"
    for full in sorted(run.glob("*-full")):
        name = full.name.removesuffix("-full")
        chain = run / f"{name}-chain"
        if not name.endswith(("clock", "scrub")):
            for still in sorted(full.glob("*.rgba")):
                subprocess.run(["ffmpeg", "-loglevel", "error", "-y", *RAW, "-s", size, "-i", "-", "-frames:v", "1",
                                str(review / f"{name}-{still.stem}.png")],
                               input=crop(still) + crop(chain / still.name), check=True)
            continue
        arms = [frames(full), frames(chain)]
        record["takes"][name] = {arm: {"frames": len(taken), "seconds": taken[-1][1],
                                       "longest_gap_ms": 1000 * max(b[1] - a[1] for a, b in zip(taken, taken[1:]))}
                                 for arm, taken in zip(("full", "chain"), arms)}
        pairs = zip(*arms) if name.endswith("scrub") else zip(*map(slots, arms))
        encoder = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-y", *RAW, "-s", size, "-r", "60", "-i", "-",
                                    "-c:v", "libx264", "-crf", "12", "-pix_fmt", "yuv420p", "-preset", "veryfast",
                                    str(review / f"{name}.mp4")], stdin=subprocess.PIPE)
        for pair in pairs:
            for path in pair:
                encoder.stdin.write(crop(path[0] if isinstance(path, tuple) else path))
        encoder.stdin.close()
        if encoder.wait():
            raise RuntimeError(f"{name} movie encoding failed")
    (review / "takes.json").write_text(json.dumps(record, indent=2) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
