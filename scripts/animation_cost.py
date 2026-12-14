"""Record and check ANIMATION's near/far locomotion cost beside FAUNA's single-clip walk.

`capture WP1` runs the clearing's cost mode twice on the shared Metal Mac: the ANIMATION build,
whose two fixture animals are posed from their committed routes, and a FAUNA build of the same
clearing, whose animals play one clip through the example's pose driver. Each run records the
build, device and backend, viewport, concurrent load and, for 72 paired near and far frames,
joints, poses evaluated, animation CPU time, palette bytes and skinned draw GPU time. `check WP1`
fails on a missing measurement or a performance collapse and prints the figures side by side.

`capture WP2` runs the clearing's cost mode once with `THRUM_CLEARING_COST_PAIR=ground`: the two
fixture animals through the ground take, with the ground layer on and then off, each recording
the same figures and the ground queries made. `check WP2` fails on a missing measurement, a
ground layer that makes no queries or one made with it off, or a performance collapse, and prints
the ground layer's shared-machine cost on the Mac.

`capture WP3 --store STORE` measures identical wide frames with tiers enabled and then all 2,000
placements held near. Record bytes count the complete stable-slot write including empty slots.
The gate compares records plus joint uploads and checks every frame for work on a far palette.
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
import sys
import threading
import time

# A frame's animation CPU time or its isolated skinned draw at p95 past these is a collapse.
CPU_P95_LIMIT_NS = 750_000
GPU_P95_LIMIT_NS = 16_666_667
# Posing two animals from committed motion may cost more than replaying one clip, but not this
# many times more plus this floor.
CPU_RATIO_LIMIT = 8.0
CPU_FLOOR_NS = 250_000
# The ground layer may cost more than posing on flat ground, but not this many times more plus
# the floor.
GROUND_CPU_RATIO_LIMIT = 4.0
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


def capture(directory, binary, store, build, labels=("near", "far"), pair=None):
    directory.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, THRUM_CLEARING_COST=str(directory), THRUM_ASSET_STORE=str(store))
    if pair:
        env["THRUM_CLEARING_COST_PAIR"] = pair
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
        "inputs": {name: digest(directory / name)
                   for name in ("adapter.txt", *(f"{label}.csv" for label in labels))},
    }
    (directory / "run.json").write_text(json.dumps(record, indent=2) + "\n")


def run(directory, locomotion, labels=("near", "far"), ground=False, herd=False):
    record = json.loads((directory / "run.json").read_text())
    for name in ("build", "system", "binary_sha256", "store_head_sha256", "logical_cpus"):
        assert record[name], f"{directory}: missing {name}"
    assert len(record["concurrent_load"]) >= 2, f"{directory}: missing concurrent load"
    for row in record["concurrent_load"]:
        assert len(row["load_1_5_15"]) == 3 and all(math.isfinite(x) and x >= 0 for x in row["load_1_5_15"])
    for name in ("adapter.txt", *(f"{label}.csv" for label in labels)):
        assert digest(directory / name) == record["inputs"][name], f"{directory}: changed {name}"
    adapter = (directory / "adapter.txt").read_text()
    assert "backend: Metal" in adapter and "Viewport:" in adapter, f"{directory}: device or viewport"
    figures = {"build": record["build"], "adapter": adapter.splitlines()[0],
               "viewport": next(line for line in adapter.splitlines() if line.startswith("Viewport:")),
               "load_1min": [round(row["load_1_5_15"][0], 2) for row in record["concurrent_load"][::20]]}
    seconds = {}
    for label in labels:
        with (directory / f"{label}.csv").open() as stream:
            rows = [{key: float(val) for key, val in row.items()} for row in csv.DictReader(stream)]
        assert len(rows) == SAMPLES, f"{directory}: {label} has {len(rows)} samples"
        assert [row["sample"] for row in rows] == list(range(SAMPLES))
        assert all(a["submission"] < b["submission"] for a, b in zip(rows, rows[1:]))
        fields = FIELDS + (("locomotion_poses", "legs_solved") if locomotion else ()) \
            + (("ground_queries",) if ground else ())
        if herd:
            fields += ("near", "mid", "far", "record_bytes", "far_poses", "far_palette_bytes")
        values = {key: [row[key] for row in rows] for key in fields}
        assert all(math.isfinite(v) and v >= 0 for seq in values.values() for v in seq), "non-finite"
        expected = 2000 if herd else 2
        assert all(i == expected for i in values["instances"]), f"{label}: expected {expected} animals"
        assert min(values["joints"]) > 0 and min(values["joints"]) == max(values["joints"])
        assert min(values["animation_cpu_ns"]) > 0, f"{label}: missing animation CPU time"
        assert sum(values["skinned_draw_gpu_ns"]) > 0, f"{label}: missing skinned draw GPU time"
        if herd:
            assert min(values["skinned_draw_gpu_ns"]) > 0, f"{label}: missing GPU sample"
            for row in rows:
                assert math.isfinite(row["seconds"]) and row["submission"] > 0
                assert row["near"] + row["mid"] + row["far"] == 2000
                assert row["far_poses"] == row["far_palette_bytes"] == 0
                if label == "tiers":
                    assert row["far"] > 0 and row["record_bytes"] > 0
                else:
                    assert row["near"] == row["locomotion_poses"] == 2000
                    assert row["record_bytes"] == 0
        elif locomotion:
            # One locomotion pose for each animal on each frame, and never two gaits blended.
            assert all(p == 2 for p in values["locomotion_poses"]), f"{label}: poses evaluated"

        def p95(key):
            return sorted(values[key])[math.ceil(len(rows) * .95) - 1]

        # For the 2,000-body take a full 60 Hz frame on either processor is a collapse.
        if not herd or label == "tiers":
            assert p95("animation_cpu_ns") <= (GPU_P95_LIMIT_NS if herd else CPU_P95_LIMIT_NS), f"{directory} {label}: animation CPU collapse"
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
        if herd:
            figures[label]["upload_bytes"] = sum(values["record_bytes"]) + sum(values["palette_bytes"])
            for field in ("near", "mid", "far", "record_bytes"):
                figures[label][field] = statistics.mean(values[field])
        if ground:
            figures[label]["ground_queries"] = sum(values["ground_queries"])
    first, second = labels
    assert seconds[first] == seconds[second], f"{directory}: different action interval"
    figures["interval_seconds"] = [seconds[first][0], seconds[first][-1]]
    return figures


def check_ground(evidence):
    root = evidence / "WP2" / "cost"
    figures = run(root / "ground", locomotion=True, labels=("on", "off"), ground=True)
    on, off = figures["on"], figures["off"]
    assert on["ground_queries"] > 0, "the ground layer made no ground queries"
    assert off["ground_queries"] == 0, "ground queries were made with the ground layer off"
    assert on["cpu_p95_ns"] <= GROUND_CPU_RATIO_LIMIT * off["cpu_p95_ns"] + CPU_FLOOR_NS, \
        "ground layer CPU collapse beside the same animals without it"
    assert on["gpu_p95_ns"] < 3 * off["gpu_p95_ns"] + 300_000, "skinned draw GPU collapse with the ground layer"
    figures["ground_layer_cost"] = {
        "cpu_median_ns": on["cpu_median_ns"] - off["cpu_median_ns"],
        "cpu_p95_ns": on["cpu_p95_ns"] - off["cpu_p95_ns"],
        "ground_queries_per_frame": on["ground_queries"] / SAMPLES,
    }
    (root / "summary.json").write_text(json.dumps(figures, indent=2) + "\n")
    print(json.dumps(figures, indent=2))


def check_wp4_arm(directory, take, backend_token):
    record = json.loads((directory / "run.json").read_text())
    for name in ("build", "system", "binary_sha256", "store_head_sha256", "logical_cpus"):
        assert record[name], f"{directory}: missing {name}"
    assert len(record["concurrent_load"]) >= 2, f"{directory}: missing concurrent load"
    for row in record["concurrent_load"]:
        assert len(row["load_1_5_15"]) == 3 and all(math.isfinite(x) and x >= 0 for x in row["load_1_5_15"])
    for name in ("adapter.txt", "vertex.csv", "compute_once.csv"):
        assert digest(directory / name) == record["inputs"][name], f"{directory}: changed {name}"
    adapter = (directory / "adapter.txt").read_text()
    assert backend_token in adapter and "Viewport:" in adapter and "TimerResolutionNs:" in adapter, \
        f"{directory}: adapter.txt missing backend/viewport/timer resolution"

    num_fields = (
        "skin_compute_dispatches", "instances", "views", "joints", "sampled_joints",
        "near", "mid", "far", "main_draws", "secondary_draws", "main_shadow_draws",
        "secondary_shadow_draws", "skinning_pass_gpu_ns", "skinned_draws_gpu_ns",
        "frame_gpu_ns", "frame_cpu_ns", "animation_cpu_ns", "timer_resolution_ns",
        "palette_bytes", "record_bytes",
    )
    out = {
        "build": record["build"],
        "adapter": adapter.splitlines()[0],
        "viewport": next(line for line in adapter.splitlines() if line.startswith("Viewport:")),
        "load_1min": [round(row["load_1_5_15"][0], 2) for row in record["concurrent_load"][::max(1, len(record["concurrent_load"]) // 6)]],
    }
    seconds = {}
    for arm, expected_path in (("vertex", "vertex"), ("compute_once", "compute-once")):
        with (directory / f"{arm}.csv").open() as stream:
            raw_rows = list(csv.DictReader(stream))
        assert len(raw_rows) == SAMPLES, f"{directory} {arm}: expected {SAMPLES} samples, got {len(raw_rows)}"
        rows = []
        for row in raw_rows:
            assert row["skinning_path"] == expected_path, \
                f"{directory} {arm}: expected skinning_path={expected_path}, got {row['skinning_path']}"
            parsed = {"sample": int(row["sample"]), "seconds": float(row["seconds"]), "submission": int(row["submission"])}
            for key in num_fields:
                val = float(row[key])
                assert math.isfinite(val) and val >= 0.0, f"{directory} {arm}: non-finite {key}={val}"
                parsed[key] = val
            rows.append(parsed)
        assert [r["sample"] for r in rows] == list(range(SAMPLES)), f"{directory} {arm}: sample indices"
        assert all(a["submission"] < b["submission"] for a, b in zip(rows, rows[1:])), f"{directory} {arm}: submissions"
        seconds[arm] = [round(r["seconds"], 6) for r in rows]
        for r in rows:
            assert r["joints"] > 0, f"{directory} {arm}: missing joints"
            assert r["frame_gpu_ns"] > 0, f"{directory} {arm}: missing frame_gpu_ns"
            assert r["frame_cpu_ns"] > 0, f"{directory} {arm}: missing frame_cpu_ns"
            assert r["timer_resolution_ns"] > 0, f"{directory} {arm}: missing timer_resolution_ns"
            if take == "views":
                assert r["instances"] == 8, f"{directory} {arm}: expected 8 views instances, got {r['instances']}"
                assert r["near"] > 0 and r["mid"] > 0 and r["far"] == 0, \
                    f"{directory} {arm}: views take must have near and mid animals (near={r['near']} mid={r['mid']} far={r['far']})"
                assert r["near"] + r["mid"] == 8
                assert r["main_draws"] == 8, f"{directory} {arm}: main_draws={r['main_draws']}"
                assert r["secondary_draws"] == 8, f"{directory} {arm}: secondary_draws={r['secondary_draws']}"
                assert r["main_shadow_draws"] >= 8, f"{directory} {arm}: main_shadow_draws={r['main_shadow_draws']}"
                assert r["secondary_shadow_draws"] >= 8, f"{directory} {arm}: secondary_shadow_draws={r['secondary_shadow_draws']}"
                assert r["views"] >= 4, f"{directory} {arm}: views={r['views']}"
                expected_dispatches = 8 if arm == "compute_once" else 0
                assert r["skin_compute_dispatches"] == expected_dispatches, \
                    f"{directory} {arm}: skin_compute_dispatches={r['skin_compute_dispatches']}"
            else:
                assert r["instances"] == 2000, f"{directory} {arm}: expected 2000 herd instances"
                assert r["far"] > 0 and r["near"] + r["mid"] + r["far"] == 2000
                expected_dispatches = (r["near"] + r["mid"]) if arm == "compute_once" else 0
                assert r["skin_compute_dispatches"] == expected_dispatches, \
                    f"{directory} {arm}: herd skin_compute_dispatches={r['skin_compute_dispatches']} vs expected {expected_dispatches}"

        def p95(seq):
            return sorted(seq)[math.ceil(len(seq) * 0.95) - 1]

        skin_total = [r["skinning_pass_gpu_ns"] + r["skinned_draws_gpu_ns"] for r in rows]
        out[arm] = {
            "skinning_path": expected_path,
            "instances": int(rows[0]["instances"]),
            "views": int(statistics.median([r["views"] for r in rows])),
            "joints": int(rows[0]["joints"]),
            "near": round(statistics.mean([r["near"] for r in rows]), 1),
            "mid": round(statistics.mean([r["mid"] for r in rows]), 1),
            "far": round(statistics.mean([r["far"] for r in rows]), 1),
            "main_draws": round(statistics.mean([r["main_draws"] for r in rows]), 1),
            "secondary_draws": round(statistics.mean([r["secondary_draws"] for r in rows]), 1),
            "main_shadow_draws": round(statistics.mean([r["main_shadow_draws"] for r in rows]), 1),
            "secondary_shadow_draws": round(statistics.mean([r["secondary_shadow_draws"] for r in rows]), 1),
            "skin_compute_dispatches": round(statistics.mean([r["skin_compute_dispatches"] for r in rows]), 1),
            "skinning_pass_gpu_median_ns": statistics.median([r["skinning_pass_gpu_ns"] for r in rows]),
            "skinned_draws_gpu_median_ns": statistics.median([r["skinned_draws_gpu_ns"] for r in rows]),
            "skin_total_gpu_median_ns": statistics.median(skin_total),
            "skin_total_gpu_p95_ns": p95(skin_total),
            "frame_gpu_median_ns": statistics.median([r["frame_gpu_ns"] for r in rows]),
            "frame_gpu_p95_ns": p95([r["frame_gpu_ns"] for r in rows]),
            "frame_cpu_median_ns": statistics.median([r["frame_cpu_ns"] for r in rows]),
            "frame_cpu_p95_ns": p95([r["frame_cpu_ns"] for r in rows]),
            "timer_resolution_ns": rows[0]["timer_resolution_ns"],
        }
    assert seconds["vertex"] == seconds["compute_once"], f"{directory}: mismatched sample interval"
    return out


def check_wp4(evidence):
    root = evidence / "WP4" / "cost"
    summary = {}
    for device, token in (("mac-metal", "Metal"), ("chrome-webgpu", "BrowserWebGpu")):
        dev_summary = {}
        wins = []
        collapse = False
        for run_name in ("run1", "run2"):
            views = check_wp4_arm(root / device / run_name / "views", "views", token)
            herd = check_wp4_arm(root / device / run_name / "herd", "herd", token)
            res = max(views["vertex"]["timer_resolution_ns"], views["compute_once"]["timer_resolution_ns"])
            delta_ns = views["vertex"]["skin_total_gpu_median_ns"] - views["compute_once"]["skin_total_gpu_median_ns"]
            won = delta_ns > res
            wins.append(won)
            for take_name, take_data in (("views", views), ("herd", herd)):
                v_p95 = take_data["vertex"]["frame_gpu_p95_ns"]
                c_p95 = take_data["compute_once"]["frame_gpu_p95_ns"]
                if c_p95 > max(33_333_333.0, 2.5 * v_p95 + 2_000_000.0):
                    collapse = True
            dev_summary[run_name] = {
                "views": views,
                "herd": herd,
                "views_skin_gpu_delta_ns": delta_ns,
                "timer_resolution_ns": res,
                "compute_once_won": won,
            }
        dev_summary["both_runs_won"] = all(wins)
        dev_summary["frame_collapse"] = collapse
        dev_summary["recommended_default"] = "compute-once" if (all(wins) and not collapse) else "vertex"
        summary[device] = dev_summary
    (root / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))


def check(evidence, package):
    if package == "WP4":
        check_wp4(evidence)
        return
    if package == "WP3":
        root = evidence / package / "cost"
        figures = run(root, True, ("tiers", "near"), herd=True)
        assert figures["tiers"]["palette_bytes"] < figures["near"]["palette_bytes"]
        assert figures["tiers"]["upload_bytes"] < figures["near"]["upload_bytes"]
        print(json.dumps(figures, indent=2))
        return
    if package == "WP2":
        check_ground(evidence)
        return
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
    cli.add_argument("package", choices=["WP1", "WP2", "WP3", "WP4"])
    cli.add_argument("--binary", type=Path, default=Path("target/release/fauna-clearing"))
    cli.add_argument("--store", type=Path)
    cli.add_argument("--fauna-binary", type=Path, help="the clearing built at FAUNA's last change")
    cli.add_argument("--fauna-store", type=Path)
    cli.add_argument("--fauna-build", help="the commit the FAUNA binary was built from")
    cli.add_argument("--evidence", type=Path, default=Path(".orchestrate/evidence/ANIMATION"))
    args = cli.parse_args()
    root = args.evidence / args.package / "cost"
    if args.command == "capture" and args.package == "WP4":
        if args.store is None:
            cli.error("capture WP4 needs --store")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        for run_name in ("run1", "run2"):
            capture(root / "mac-metal" / run_name / "views", args.binary.resolve(), args.store.resolve(), head, ("vertex", "compute_once"), "skinning-views")
            capture(root / "mac-metal" / run_name / "herd", args.binary.resolve(), args.store.resolve(), head, ("vertex", "compute_once"), "skinning-herd")
        sys.exit(0)
    elif args.command == "capture" and args.package == "WP3":
        if args.store is None:
            cli.error("capture WP3 needs --store")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        capture(root, args.binary.resolve(), args.store.resolve(), head, ("tiers", "near"), "herd")
    elif args.command == "capture" and args.package == "WP2":
        if args.store is None:
            cli.error("capture WP2 needs --store")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        capture(root / "ground", args.binary.resolve(), args.store.resolve(), head, ("on", "off"), "ground")
    elif args.command == "capture":
        if None in (args.store, args.fauna_binary, args.fauna_store, args.fauna_build):
            cli.error("capture needs --store, --fauna-binary, --fauna-store and --fauna-build")
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        capture(root / "animation", args.binary.resolve(), args.store.resolve(), head)
        capture(root / "fauna", args.fauna_binary.resolve(), args.fauna_store.resolve(), args.fauna_build)
    check(args.evidence, args.package)
