#!/usr/bin/env python3
"""Measure the two TERRAIN route holds by submission, not by declared tick cadence."""

import argparse
import json
import math
import statistics
from pathlib import Path

TARGETS = ("mac-metal", "chrome-webgpu")
GUIDE = ".orchestrate/evidence/TERRAIN"
VIEWS = ("bank", "ridge")


def read(path):
    return json.loads(path.read_text())


def required(condition, reason):
    if not condition:
        raise ValueError(reason)


def holds(target, directory, view):
    runtime = read(directory / "runtime.json")
    manifest = read(directory / "manifest.json")
    required(runtime["complete"] and manifest["observer_only"],
             f"{target} {view}: requires a complete capture-off frame-cost interval")
    if target == "mac-metal":
        required(manifest["complete"] and runtime["backend"] == "Metal" and "Apple" in runtime["adapter"],
                 "expected Apple Metal device")
        device = runtime["adapter"]
        route = runtime["route"]
        preload = read(directory / "terrain-preload.json")
        frames = {row["submission_id"]: row for row in runtime["gpu"]}
        submitted = [(row["submission_id"], row["tick"], row["returned_ns"] / 1e6,
                      row["terrain"]) for row in runtime["opportunities"]
                     if row.get("terrain") and row["submitted"]]
        elapsed = lambda row: row["wall_ns"] / 1e6
        span = lambda row: row["timed_pass_span_ns"]
        load = manifest["system_load"]
        recipe = runtime["recipe"]
    else:
        required(manifest["target"] == "chrome-webgpu" and manifest["gpu"]["gpu"]["devices"],
                 "expected Chrome hardware device receipt")
        device = manifest["gpu"]["gpu"]["devices"]
        route = runtime["effective_route"]
        preload = runtime["terrain_preload"]
        frames = {row["submission"]: row for row in runtime["exit_frames"]}
        submitted = [(row["terrain"]["submission_id"], row["tick"], row["returned_ms"], row["terrain"])
                     for row in runtime["opportunities"] if row.get("terrain")]
        elapsed = lambda row: row["callback_cpu_ns"] / 1e6
        span = lambda row: row.get("gpu_span_ns")
        load = {k: manifest[k] for k in ("load_before", "load_after")}
        recipe = runtime["exit_selections"]["recipe"]
    origin = route["origin_tick"]
    middle = route["keys"][1]["tick"] / 2 if view == "bank" else route["keys"][-1]["tick"] - 30
    rows = []
    for first, second in zip(submitted, submitted[1:]):
        ident, tick, end_ms, terrain = second
        if not origin + middle - 20 <= tick <= origin + middle + 20 or ident not in frames:
            continue
        frame = frames[ident]
        rows.append(dict(submission=ident, tick=tick, interval_ms=end_ms - first[2],
                         frame_cpu_ms=elapsed(frame), gpu_span_ns=span(frame),
                         tiles_by_level=terrain["tiles_by_level"], triangles=terrain["triangles"],
                         material_samples=terrain["material_samples"],
                         shading_paths=terrain.get("shading_paths"),
                         uploaded_bytes=terrain["uploaded_bytes"],
                         staged_copy_bytes=terrain["staged_copy_bytes"],
                         lod_history_upload_bytes=terrain["lod_history_upload_bytes"],
                         root=terrain["root"]))
    return dict(view=view, rows=rows, preload=preload, recipe=recipe, load=load, device=device,
                render_extent=route["render_extent"], revision=manifest["source_revision"],
                root=route["cooked_root"])


def check(record, expected):
    required(record.get("target") in TARGETS, "unsupported forest target")
    required([v["view"] for v in record["views"]] == list(VIEWS), "bank and ridge both required")
    root = expected["root"]
    for view in record["views"]:
        required(view["root"] == root and view["preload"]["root"] == root, "pin differs from sizing")
        required(bool(view["recipe"]) and bool(view["load"]) and bool(view["device"])
                 and all(view["render_extent"]),
                 "missing recipe, load or extent")
        required(len(view["rows"]) >= 8, f"{view['view']}: too few timed frames")
        preload = view["preload"]
        sizing = expected["profiles"][preload["texture_profile"]]
        allocations = ("mesh_bytes", "material_bytes", "staging_bytes", "cpu_meshlet_ranges_bytes")
        expected_peak = sum(sizing[key] for key in allocations)
        actual_peak = sum(preload[key] for key in allocations)
        required(actual_peak == expected_peak, "preload peak has an unaccounted allocation")
        for field in allocations:
            required(preload[field] == sizing[field],
                     f"{view['view']}: {field} measured {preload[field]} != {sizing[field]} expected")
        required(preload["upload_total"] == sizing["uploaded_bytes"],
                 "preload uploaded bytes differ from sized padded copies")
        intervals = []
        for row in view["rows"]:
            required(row["root"] == root and row["triangles"] > 0 and sum(row["tiles_by_level"]) > 0,
                     "draw evidence missing")
            paths = row["shading_paths"] or {}
            required(sum(paths.values()) == sum(row["tiles_by_level"])
                     and all(paths[path] == 0 for path in paths if path not in row["material_samples"]),
                     "submitted surfaces disagree with their shading paths")
            required(row["material_samples"] == expected["material_samples"]
                     and row["staged_copy_bytes"] >= 0 and row["lod_history_upload_bytes"] >= 0
                     and row["uploaded_bytes"] == row["staged_copy_bytes"] + row["lod_history_upload_bytes"],
                     "missing material or upload count")
            required(all(math.isfinite(x) and x > 0 for x in (row["interval_ms"], row["frame_cpu_ms"])),
                     "missing whole-frame timing")
            intervals.append(row["interval_ms"])
        # A collapse tripwire, not display refresh qualification or a speed claim.
        median = statistics.median(intervals)
        p95 = sorted(intervals)[math.ceil(len(intervals) * 0.95) - 1]
        required(median <= 50 and p95 <= 100,
                 f"{view['view']} sustained collapse: median {median:.1f} ms, p95 {p95:.1f} ms")
        print(f"{record['target']} {view['view']}: {len(intervals)} paired frames, "
              f"median {median:.2f} ms, p95 {p95:.2f} ms, "
              f"{preload['mesh_bytes'] + preload['material_bytes']} resident "
              f"+ {preload['staging_bytes']} upload + {preload['cpu_meshlet_ranges_bytes']} range staging bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("verb", choices=["record", "check"])
    parser.add_argument("package", choices=["WP1", "WP2"])
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("--bank", type=Path)
    parser.add_argument("--ridge", type=Path)
    args = parser.parse_args()
    evidence = Path(GUIDE) / args.package
    expected = read(evidence / "pinned-products.json")
    output = evidence / f"{args.target}-route-cost.json"
    if args.verb == "record":
        required(args.bank and args.ridge, "both observation directories are required")
        record = dict(target=args.target, views=[holds(args.target, folder, view)
                      for folder, view in zip((args.bank, args.ridge), VIEWS, strict=True)])
        check(record, expected)
        output.write_text(json.dumps(record, indent=2) + "\n")
    else:
        record = read(output)
        required(record.get("target") == args.target, "cost record uses a different target")
        check(record, expected)


if __name__ == "__main__":
    main()
