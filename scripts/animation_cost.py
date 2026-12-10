"""Record and check ANIMATION's near/far locomotion cost beside FAUNA's single-clip walk.

`capture WP1` runs the clearing's cost mode twice on the shared Metal Mac: the ANIMATION build,
whose two fixture animals are posed from their committed routes, and a FAUNA build of the same
clearing, whose animals play one clip through the example's pose driver. Each run records the
build, device and backend, viewport, concurrent load and, for 72 paired near and far frames,
joints, poses evaluated, animation CPU time, palette bytes and skinned draw GPU time. `check WP1`
fails on a missing measurement or a performance collapse and prints the figures side by side.
"""
import argparse
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import threading
import time

# A frame's animation CPU time or its isolated skinned draw at p95 past these is a collapse.
CPU_P95_LIMIT_NS = 750_000
GPU_P95_LIMIT_NS = 16_666_667
# Posing two animals from committed motion may cost more than replaying one clip, but not this
# many times more plus this floor.
CPU_RATIO_LIMIT = 8.0
CPU_FLOOR_NS = 250_000
SAMPLES = 72
FIELDS = ("instances", "joints", "sampled_joints", "animation_cpu_ns", "palette_bytes",
          "skinned_draw_gpu_ns")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def snapshots(stop, rows):
    while True:
        rows.append({"monotonic_ns": time.monotonic_ns(), "load_1_5_15": os.getloadavg()})
        if stop.wait(.15):
            return


def capture(directory, binary, store, build):
    directory.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_CLEARING_COST=str(directory), THRUM_ASSET_STORE=str(store))
    stop = threading.Event()
    load = []
    monitor = threading.Thread(target=snapshots, args=(stop, load))
    monitor.start()
    try:
        subprocess.run([binary], env=env, check=True)
    finally:
        stop.set()
        monitor.join()
    record = {
        "build": build, "binary_sha256": digest(binary), "store_head_sha256": digest(store / "HEAD"),
        "system": platform.platform(), "logical_cpus": os.cpu_count(), "concurrent_load": load,
        "inputs": {name: digest(directory / name) for name in ("adapter.txt", "near.csv", "far.csv")},
    }
    (directory / "run.json").write_text(json.dumps(record, indent=2) + "\n")


def run(directory, locomotion):
    record = json.loads((directory / "run.json").read_text())
    for name in ("build", "system", "binary_sha256", "store_head_sha256", "logical_cpus"):
        assert record[name], f"{directory}: missing {name}"
    assert len(record["concurrent_load"]) >= 2, f"{directory}: missing concurrent load"
    for row in record["concurrent_load"]:
        assert len(row["load_1_5_15"]) == 3 and all(math.isfinite(x) and x >= 0 for x in row["load_1_5_15"])
    for name in ("adapter.txt", "near.csv", "far.csv"):
        assert digest(directory / name) == record["inputs"][name], f"{directory}: changed {name}"
    adapter = (directory / "adapter.txt").read_text()
    assert "backend: Metal" in adapter and "Viewport:" in adapter, f"{directory}: device or viewport"
    figures = {"build": record["build"], "adapter": adapter.splitlines()[0],
               "viewport": next(line for line in adapter.splitlines() if line.startswith("Viewport:")),
               "load_1min": [round(row["load_1_5_15"][0], 2) for row in record["concurrent_load"][::20]]}
    seconds = {}
    for label in ("near", "far"):
        with (directory / f"{label}.csv").open() as stream:
            rows = [{key: float(val) for key, val in row.items()} for row in csv.DictReader(stream)]
        assert len(rows) == SAMPLES, f"{directory}: {label} has {len(rows)} samples"
        assert [row["sample"] for row in rows] == list(range(SAMPLES))
        assert all(a["submission"] < b["submission"] for a, b in zip(rows, rows[1:]))
        fields = FIELDS + (("locomotion_poses", "legs_solved") if locomotion else ())
        values = {key: [row[key] for row in rows] for key in fields}
        assert all(math.isfinite(v) and v >= 0 for seq in values.values() for v in seq), "non-finite"
        assert all(i == 2 for i in values["instances"]), f"{label}: not both animals"
        assert min(values["joints"]) > 0 and min(values["joints"]) == max(values["joints"])
        assert min(values["animation_cpu_ns"]) > 0, f"{label}: missing animation CPU time"
        assert sum(values["skinned_draw_gpu_ns"]) > 0, f"{label}: missing skinned draw GPU time"
        if locomotion:
            # One locomotion pose for each animal on each frame, and never two gaits blended.
            assert all(p == 2 for p in values["locomotion_poses"]), f"{label}: poses evaluated"

        def p95(key):
            return sorted(values[key])[math.ceil(len(rows) * .95) - 1]

        assert p95("animation_cpu_ns") <= CPU_P95_LIMIT_NS, f"{directory} {label}: animation CPU collapse"
        assert p95("skinned_draw_gpu_ns") < GPU_P95_LIMIT_NS, f"{directory} {label}: skinned draw collapse"
        seconds[label] = [row["seconds"] for row in rows]
        figures[label] = {
            "palette_joints": values["joints"][0], "sampled_joints": sum(values["sampled_joints"]),
            "palette_bytes": sum(values["palette_bytes"]),
            "cpu_median_ns": statistics.median(values["animation_cpu_ns"]), "cpu_p95_ns": p95("animation_cpu_ns"),
            "gpu_median_ns": statistics.median(values["skinned_draw_gpu_ns"]), "gpu_p95_ns": p95("skinned_draw_gpu_ns"),
        }
        if locomotion:
            figures[label]["locomotion_poses"] = sum(values["locomotion_poses"])
            figures[label]["legs_solved"] = sum(values["legs_solved"])
    assert seconds["near"] == seconds["far"], f"{directory}: different action interval"
    figures["interval_seconds"] = [seconds["near"][0], seconds["near"][-1]]
    return figures


def check(evidence, package):
    root = evidence / package / "cost"
    animation = run(root / "animation", locomotion=True)
    fauna = run(root / "fauna", locomotion=False)
    for label in ("near", "far"):
        ours, theirs = animation[label], fauna[label]
        assert ours["cpu_p95_ns"] <= CPU_RATIO_LIMIT * theirs["cpu_p95_ns"] + CPU_FLOOR_NS, \
            f"{label}: locomotion CPU collapse beside FAUNA's single clip"
        assert ours["gpu_p95_ns"] < 3 * theirs["gpu_p95_ns"] + 300_000, f"{label}: skinned draw GPU collapse"
    assert animation["far"]["gpu_p95_ns"] < 3 * animation["near"]["gpu_p95_ns"] + 300_000, "far GPU collapse"
    summary = {"animation": animation, "fauna_single_clip": fauna}
    (root / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("command", choices=["capture", "check"])
    cli.add_argument("package", choices=["WP1"])
    cli.add_argument("--binary", type=Path, default=Path("target/release/fauna-clearing"))
    cli.add_argument("--store", type=Path)
    cli.add_argument("--fauna-binary", type=Path, help="the clearing built at FAUNA's last change")
    cli.add_argument("--fauna-store", type=Path)
    cli.add_argument("--fauna-build", help="the commit the FAUNA binary was built from")
    cli.add_argument("--evidence", type=Path, default=Path(".orchestrate/evidence/ANIMATION"))
    args = cli.parse_args()
    root = args.evidence / args.package / "cost"
    if args.command == "capture":
        if None in (args.store, args.fauna_binary, args.fauna_store, args.fauna_build):
            cli.error("capture needs --store, --fauna-binary, --fauna-store and --fauna-build")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        capture(root / "animation", args.binary.resolve(), args.store.resolve(), head)
        capture(root / "fauna", args.fauna_binary.resolve(), args.fauna_store.resolve(), args.fauna_build)
    check(args.evidence, args.package)
