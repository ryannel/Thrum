"""Package T2 submitted frames, lossless PNGs, contact sheets, and FFV1 elapsed videos for FOREST-ASSETS WP3."""
import argparse
from collections import defaultdict
import csv
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess

EXTENT = (1280, 720)
FIXED_SETS = {"side-fixed", "backlit-fixed", "oblique-fixed"}
REALTIME_SETS = {
    "side-takeoff-walk-realtime",
    "side-drink-glide-realtime",
    "backlit-takeoff-walk-realtime",
    "backlit-drink-glide-realtime",
}


def metal(source: Path):
    for directory in sorted(source.glob("*-*")):
        if not directory.is_dir():
            continue
        with (directory / "frames.csv").open() as ledger:
            for row in csv.DictReader(ledger):
                raw = (directory / row["file"]).read_bytes()
                yield directory.name, int(row["submitted_elapsed_ns"]) / 1e6, raw, row


def chrome(source: Path):
    data = json.loads((source / "browser.json").read_text())
    assert not data.get("failure") and not data["errors"] and not data["consoleErrors"], data
    assert tuple(data["extent"]) == EXTENT and not data["adapter"]["fallback"]
    for row in data["records"]:
        raw = gzip.decompress((source / row["file"]).read_bytes())
        assert hashlib.sha256(raw).hexdigest() == row["rgba_sha256"]
        match = re.search(r" elapsed=(\d+(?:\.\d+)?)(ns|µs|ms|s)$", row["identity"])
        assert match and "presented=true" in row["identity"]
        magnitude, units = match.groups()
        elapsed = float(magnitude) * {"ns": 1e-6, "µs": 1e-3, "ms": 1, "s": 1000}[units]
        name = row["name"].rsplit("-", 1)[0] if row["mode"] == "fixed" else row["name"]
        yield name, elapsed, raw, row


def convert_png(raw: bytes, out: Path):
    subprocess.run(
        [
            "ffmpeg", "-loglevel", "error", "-y",
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", f"{EXTENT[0]}x{EXTENT[1]}",
            "-i", "-", "-frames:v", "1", str(out),
        ],
        input=raw,
        check=True,
    )


def pts_expression(pts, first=0):
    if len(pts) == 1:
        return str(pts[0])
    mid = len(pts) // 2
    boundary = first + mid
    return rf"if(lt(N\,{boundary})\,{pts_expression(pts[:mid], first)}\,{pts_expression(pts[mid:], boundary)})"


def encode_mkv(folder: Path, rows):
    pts = [round(row["elapsed_ms"] - rows[0]["elapsed_ms"]) for row in rows]
    assert all(a < b for a, b in zip(pts, pts[1:])), f"elapsed stamps did not advance in {folder}"
    expr = pts_expression(pts)
    video = folder / "submitted.mkv"
    with subprocess.Popen(
        [
            "ffmpeg", "-loglevel", "error", "-y",
            "-f", "rawvideo", "-pix_fmt", "rgba", "-s", f"{EXTENT[0]}x{EXTENT[1]}", "-i", "-",
            "-vf", f"settb=1/1000,setpts={expr}",
            "-enc_time_base", "1:1000", "-fps_mode", "passthrough", "-threads", "4",
            "-c:v", "ffv1", "-level", "3", "-pix_fmt", "bgra", str(video),
        ],
        stdin=subprocess.PIPE,
    ) as ffmpeg:
        for row in rows:
            ffmpeg.stdin.write(gzip.decompress((folder / row["payload"]).read_bytes()))
        ffmpeg.stdin.close()
        if ffmpeg.wait():
            raise ValueError(f"could not encode {folder}")
    actual = json.loads(
        subprocess.check_output(
            [
                "ffprobe", "-v", "error", "-select_streams", "v:0",
                "-show_entries", "packet=pts", "-of", "json", str(video),
            ]
        )
    )
    assert [row["pts"] for row in actual["packets"]] == pts, f"changed elapsed timing in {folder}"


def make_contact_sheet(folder: Path, out_path: Path):
    pngs = sorted(folder.glob("*.png"))
    if len(pngs) < 10:
        return
    subprocess.run(
        [
            "ffmpeg", "-loglevel", "error", "-y",
            "-pattern_type", "glob", "-i", str(folder / "*.png"),
            "-filter_complex", "scale=640:360,tile=5x2",
            "-frames:v", "1", str(out_path),
        ],
        check=True,
    )


def package(kind: str, source: Path, output: Path):
    output.mkdir(parents=True, exist_ok=True)
    records = defaultdict(list)
    for name, elapsed, raw, row in (metal if kind == "metal" else chrome)(source):
        assert len(raw) == EXTENT[0] * EXTENT[1] * 4
        folder = output / name
        folder.mkdir(exist_ok=True)
        path = folder / f"{len(records[name]):03}.rgba.gz"
        path.write_bytes(gzip.compress(raw, 4, mtime=0))
        records[name].append(
            {**row, "payload": path.name, "elapsed_ms": elapsed, "sha256": hashlib.sha256(raw).hexdigest()}
        )

    assert set(records) == FIXED_SETS | REALTIME_SETS, f"unexpected sets: {sorted(records)}"
    for name, rows in records.items():
        folder = output / name
        (folder / "frames.json").write_text(json.dumps(rows, indent=2) + "\n")
        if name.endswith("-realtime"):
            assert len(rows) >= 12, f"too few realtime frames in {name}: {len(rows)}"
            encode_mkv(folder, rows)
        else:
            assert len(rows) == 10, f"expected 10 fixed frames in {name}, got {len(rows)}"
            for i, row in enumerate(rows):
                convert_png(gzip.decompress((folder / row["payload"]).read_bytes()), folder / f"{i:03}.png")
            make_contact_sheet(folder, output / f"{name}-contact.png")

    if kind == "metal":
        (output / "adapter.txt").write_text((source / "adapter.txt").read_text())
    else:
        (output / "browser.json").write_text((source / "browser.json").read_text())
    print(f"PACKAGED {kind} -> {output}")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("target", choices=["metal", "chrome"])
    cli.add_argument("source", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    package(args.target, args.source, args.output)
