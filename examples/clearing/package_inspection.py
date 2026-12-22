"""Package T2 source frames and elapsed submission sequences for review."""
import argparse
import csv
import gzip
import hashlib
import itertools
import json
from pathlib import Path
import re
import subprocess

from collections import defaultdict

EXTENT = (1280, 720)


def metal(source):
    for directory in sorted(source.glob("*-*")):
        if not directory.is_dir():
            continue
        with (directory / "frames.csv").open() as ledger:
            for row in csv.DictReader(ledger):
                raw = directory / row["file"]
                yield directory.name, int(row["submitted_elapsed_ns"]) / 1e6, raw.read_bytes(), row


def chrome(source):
    data = json.loads((source / "browser.json").read_text())
    assert not data.get("failure") and not data["errors"] and not data["consoleErrors"]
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


def frames(kind, sources):
    """Every source's frames; a take comes whole from one source, so a capture too large for one
    run (Chrome's output allowance) is split across runs by THRUM_CLEARING_TAKES."""
    owner = {}
    for source in sources:
        for name, elapsed, raw, row in (metal if kind == "metal" else chrome)(source):
            assert owner.setdefault(name, source) == source, f"{name} is in more than one source"
            yield name, elapsed, raw, row


def packet(kind, sources, output):
    output.mkdir(parents=True)
    records = defaultdict(list)
    for name, elapsed, raw, row in frames(kind, sources):
        assert len(raw) == EXTENT[0] * EXTENT[1] * 4
        folder = output / name
        folder.mkdir(exist_ok=True)
        path = folder / f"{len(records[name]):03}.rgba.gz"
        path.write_bytes(gzip.compress(raw, 4, mtime=0))
        records[name].append({**row, "payload": path.name, "elapsed_ms": elapsed,
                              "sha256": hashlib.sha256(raw).hexdigest()})
    # The takes of `TAKES` in src/inspection.rs and of scripts/check_mirror_browser.mjs.
    # A packet holds any of the pace takes, the ground takes and the activity takes, chosen by
    # THRUM_CLEARING_TAKES.
    pace = {f"{shot}-fixed" for shot in ("side", "silhouette", "above", "stop", "turn", "mirror")}
    pace |= {f"{shot}-realtime" for shot in ("side", "silhouette", "above", "mirror")}
    ground = {f"{shot}-{mode}" for shot in ("ground-side", "ground-front", "feet", "watch")
              for mode in ("fixed", "realtime")}
    activity = {f"{shot}-{mode}" for shot in ("drink-side", "drink-front", "drink-feet", "rest-side",
                                              "rest-feet", "pair-side", "pair-feet", "walker-side",
                                              "walker-front", "walker-feet")
                for mode in ("fixed", "realtime")}
    herd = {f"{shot}-{mode}" for shot in ("wide", "travel", "pool")
            for mode in ("fixed", "realtime")}
    # The fauna takes may come one at a time: a full-length run of each is large.
    fauna = {f"{shot}-{mode}" for shot in ("paces-side", "paces-front", "paces-backlit", "paces-feet", "fawn-side", "fawn-feet", "drink-side", "drink-backlit", "drink-feet", "bed-side", "bed-fawn", "bed-backlit", "hawk-perch", "hawk-flight", "hawk-land")
             for mode in ("fixed", "realtime")}
    if kind == "metal" and herd.intersection(records):
        for name, rows in records.items():
            if name in herd:
                assert all(int(r["far_poses"]) == int(r["far_palette_bytes"]) == 0 for r in rows)
            if name.startswith("wide-"):
                assert all(int(r["main"]) == 2000 and int(r["far"]) > 0 for r in rows)
            if name.startswith("pool-"):
                assert all(int(r["secondary"]) > 0 for r in rows)
    groups = (pace, ground, activity, herd)
    assert set(records) and (set(records) <= fauna or any(set(records) == set().union(*(g for g, on in zip(groups, chosen) if on))
                                for chosen in itertools.product((False, True), repeat=len(groups)))), sorted(records)
    assert all(len(rows) >= 13 for rows in records.values())
    for name, rows in records.items():
        folder = output / name
        (folder / "frames.json").write_text(json.dumps(rows, indent=2) + "\n")
        if name.endswith("-realtime"):
            encode(folder, rows)
        else:
            for i in range(len(rows)):
                convert(gzip.decompress((folder / rows[i]["payload"]).read_bytes()), folder / f"{i:03}.png")
    for i, source in enumerate(sources):
        suffix = "" if i == 0 else f"-{i + 1}"
        if kind == "metal":
            (output / f"adapter{suffix}.txt").write_text((source / "adapter.txt").read_text())
        else:
            (output / f"browser{suffix}.json").write_text((source / "browser.json").read_text())


def convert(raw, out):
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
                    "-s", "1280x720", "-i", "-", "-frames:v", "1", out], input=raw, check=True)


def pts_expression(pts, first=0):
    if len(pts) == 1:
        return str(pts[0])
    mid = len(pts) // 2
    boundary = first + mid
    return rf"if(lt(N\,{boundary})\,{pts_expression(pts[:mid], first)}\,{pts_expression(pts[mid:], boundary)})"


def encode(folder, rows, extent=EXTENT):
    pts = [round(row["elapsed_ms"] - rows[0]["elapsed_ms"]) for row in rows]
    assert all(a < b for a,b in zip(pts,pts[1:])), "elapsed stamps did not advance"
    # Balance the lookup so FFmpeg's expression depth grows logarithmically.
    expr = pts_expression(pts)
    video = folder / "submitted.mkv"
    with subprocess.Popen(["ffmpeg", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba",
                           "-s", f"{extent[0]}x{extent[1]}", "-i", "-", "-vf", f"settb=1/1000,setpts={expr}",
                           "-enc_time_base", "1:1000", "-fps_mode", "passthrough", "-threads", "4",
                           "-c:v", "ffv1", "-level", "3", "-pix_fmt", "bgra", video],
                          stdin=subprocess.PIPE) as ffmpeg:
        for row in rows:
            ffmpeg.stdin.write(gzip.decompress((folder / row["payload"]).read_bytes()))
        ffmpeg.stdin.close()
        if ffmpeg.wait():
            raise ValueError(f"could not encode {folder}")
    raw = subprocess.Popen(["ffmpeg", "-loglevel", "error", "-i", video, "-f", "rawvideo",
                            "-pix_fmt", "rgba", "-vf", "settb=1/1000,setpts=N",
                            "-enc_time_base", "1:1000", "-fps_mode", "passthrough", "-"],
                           stdout=subprocess.PIPE)
    payload = extent[0] * extent[1] * 4
    with raw:
        for row in rows:
            assert hashlib.sha256(raw.stdout.read(payload)).hexdigest() == row["sha256"]
        assert not raw.stdout.read(1) and raw.wait() == 0
    actual = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0",
                                                "-show_entries", "packet=pts", "-of", "json", video]))
    assert [row["pts"] for row in actual["packets"]] == pts, f"changed elapsed timing in {folder}"


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("target", choices=["metal", "chrome"])
    cli.add_argument("sources", type=Path, nargs="+", help="capture runs, then the output folder")
    args = cli.parse_args()
    assert len(args.sources) >= 2, "give at least one source and the output folder"
    packet(args.target, args.sources[:-1], args.sources[-1])
