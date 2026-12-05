"""Record and check the FAUNA near/far animation tripwire on the shared Metal Mac."""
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


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def snapshots(stop, rows):
    while True:
        rows.append({"monotonic_ns": time.monotonic_ns(), "load_1_5_15": os.getloadavg()})
        if stop.wait(.15):
            return


def capture(directory, binary, store):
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
        "build": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        "binary_sha256": digest(binary), "store_head_sha256": digest(store / "HEAD"),
        "system": platform.platform(), "logical_cpus": os.cpu_count(),
        "concurrent_load": load,
        "inputs": {name: digest(directory / name) for name in ("adapter.txt", "near.csv", "far.csv")},
    }
    (directory / "run.json").write_text(json.dumps(record, indent=2) + "\n")


def check(directory, package):
    directory = directory / "cost"
    record = json.loads((directory / "run.json").read_text())
    for name in ("build", "system", "binary_sha256", "store_head_sha256", "logical_cpus", "concurrent_load"):
        assert record[name], f"missing {name}"
    assert len(record["concurrent_load"]) >= 2, "missing concurrent load interval"
    for row in record["concurrent_load"]:
        assert len(row["load_1_5_15"]) == 3 and all(math.isfinite(x) and x >= 0 for x in row["load_1_5_15"])
    for name in ("adapter.txt", "near.csv", "far.csv"):
        assert digest(directory / name) == record["inputs"][name], f"changed {name}"
    adapter = (directory / "adapter.txt").read_text()
    assert "backend: Metal" in adapter and "Viewport:" in adapter
    samples = {}
    totals = {}
    for label in ("near", "far"):
        with (directory / f"{label}.csv").open() as stream:
            rows = [{key: float(val) for key, val in row.items()} for row in csv.DictReader(stream)]
        assert len(rows) == 72, f"{label} did not retain the 72-sample interval"
        samples[label] = [row["seconds"] for row in rows]
        assert [row["sample"] for row in rows] == list(range(72))
        assert all(a["submission"] < b["submission"] for a, b in zip(rows, rows[1:]))
        values = {key: [row[key] for row in rows] for key in (
            "instances", "joints", "sampled_joints", "animation_cpu_ns", "palette_bytes", "skinned_draw_gpu_ns",
        )}
        assert all(math.isfinite(value) and value >= 0 for seq in values.values() for value in seq)
        assert all(i == 2 for i in values["instances"])
        assert min(values["joints"]) > 0 and min(values["joints"]) == max(values["joints"])
        assert all(sampled <= joints for sampled, joints in zip(values["sampled_joints"], values["joints"]))
        assert min(values["animation_cpu_ns"]) > 0, "missing render-thread CPU duration"
        assert sum(values["skinned_draw_gpu_ns"]) > 0, "missing Metal draw timestamps"
        def p95(key):
            return sorted(values[key])[math.ceil(len(rows)*.95)-1]
        assert p95("animation_cpu_ns") <= 750_000, f"{label} animation CPU collapse"
        # The isolated pass includes tile attachment load/store and shares the
        # GPU with the other runs. If this pass alone consumes a 60 Hz frame at
        # p95, the pair fails even if the near/far ratio looks healthy.
        assert p95("skinned_draw_gpu_ns") < 16_666_667, f"{label} skinned draw GPU collapse"
        totals[label] = dict(joints=sum(values["sampled_joints"]), bytes=sum(values["palette_bytes"]),
                             palette_joints=values["joints"][0], cpu_p95_ns=p95("animation_cpu_ns"),
                             gpu_p95_ns=p95("skinned_draw_gpu_ns"),
                             gpu_median_ns=statistics.median(values["skinned_draw_gpu_ns"]))
    assert samples["near"] == samples["far"], "different action interval"
    near, far = totals["near"], totals["far"]
    assert near["palette_joints"] == far["palette_joints"]
    if package == "WP1":
        assert near["palette_joints"] == 32
    for field in ("joints", "bytes"):
        assert 0 < far[field] < .70 * near[field], f"far did not reduce {field}"
    assert far["gpu_p95_ns"] < 3*near["gpu_p95_ns"] + 300_000, "far GPU collapse"
    print(json.dumps({"build": record["build"], "paired_action": [samples["near"][0], samples["near"][-1]],
                      **totals}, indent=2))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("command", choices=["capture", "check"])
    cli.add_argument("package", choices=["WP1", "WP2"])
    cli.add_argument("--binary", type=Path, default=Path("target/release/fauna-clearing"))
    cli.add_argument("--store", type=Path)
    cli.add_argument("--evidence", type=Path, default=Path(".orchestrate/evidence/FAUNA"))
    args = cli.parse_args()
    directory = args.evidence / args.package
    if args.command == "capture":
        if args.store is None:
            cli.error("capture needs --store")
        capture(directory / "cost", args.binary.resolve(), args.store.resolve())
    check(directory, args.package)
