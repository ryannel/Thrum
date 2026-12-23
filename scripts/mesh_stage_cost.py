#!/usr/bin/env python3
"""Record paired Apple tile valley costs under load, with capture disabled."""

import argparse
import gzip
import json
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile

from mesh_stage_proof import ROOT, cook_valley
from t2_load import LoadRecord

RETAINED_DIR = ROOT / ".orchestrate/evidence/MESH-SHADING/WP3"
RETAINED_RECORD = RETAINED_DIR / "opt-in-record.json"
RETAINED_README = RETAINED_DIR / "README.md"
OPT_IN_LAUNCH_LINE = (
    "THRUM_ASSET_STORE=<store> THRUM_SCENE=valley THRUM_MESH_STAGES=on "
    "cargo run --release --locked -p v1-game"
)


def os_machine_facts():
    chip = subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"], text=True).strip()
    mem_bytes = int(subprocess.check_output(["sysctl", "-n", "hw.memsize"], text=True).strip())
    os_name = subprocess.check_output(["sw_vers", "-productName"], text=True).strip()
    os_ver = subprocess.check_output(["sw_vers", "-productVersion"], text=True).strip()
    os_build = subprocess.check_output(["sw_vers", "-buildVersion"], text=True).strip()
    displays = subprocess.check_output(
        ["system_profiler", "SPDisplaysDataType", "-json"], encoding="utf-8", errors="replace"
    )
    gpu_cores = None
    for entry in json.loads(displays).get("SPDisplaysDataType", []):
        cores = entry.get("sppci_cores")
        if cores is not None:
            gpu_cores = int(str(cores).strip())
            break
    if not gpu_cores:
        raise RuntimeError("could not read GPU core count from system_profiler")
    return {
        "chip": chip,
        "gpu_core_count": gpu_cores,
        "memory_bytes": mem_bytes,
        "memory_gib": round(mem_bytes / (1024 ** 3), 2),
        "os_version": f"{os_name} {os_ver} ({os_build})",
    }


def summarize_triangle_shares(accounting):
    """Aggregate triangle counts per pass for terrain vs other cooked meshes."""
    passes = {}
    def add_group(pass_name, mesh_name, row):
        bucket = "terrain" if "terrain" in mesh_name.lower() else "other_cooked"
        entry = passes.setdefault(pass_name, {
            "terrain": {"kept": 0, "frustum_rejected": 0, "cone_rejected": 0, "total": 0},
            "other_cooked": {"kept": 0, "frustum_rejected": 0, "cone_rejected": 0, "total": 0},
        })[bucket]
        kept = row["kept"][1]
        frustum = row["frustum_rejected"][1]
        cone = row["cone_rejected"][1]
        entry["kept"] += kept
        entry["frustum_rejected"] += frustum
        entry["cone_rejected"] += cone
        entry["total"] += kept + frustum + cone

    for frame in accounting["frames"]:
        for row in frame["forward_both"]:
            add_group("synthetic forward opaque", row["mesh"], row)
        for shadow in frame["shadows"]:
            for row in shadow["mesh_stages"]:
                add_group(shadow["pass"], row["mesh"], row)

    summary = {}
    for pass_name, groups in passes.items():
        summary[pass_name] = {}
        for group, counts in groups.items():
            total = counts["total"]
            summary[pass_name][group] = {
                **counts,
                "frustum_share": (counts["frustum_rejected"] / total) if total else 0.0,
                "cone_share": (counts["cone_rejected"] / total) if total else 0.0,
                "kept_share": (counts["kept"] / total) if total else 0.0,
            }
    return summary


def median(rows, field):
    return statistics.median(row[field] for row in rows)


def summarize(frames):
    return {
        "timed_pass_span_ns": median(frames, "timed_pass_span_ns"),
        "frame_cpu_ns": median(frames, "frame_cpu_ns"),
        "upload_cpu_ns": median(frames, "upload_cpu_ns"),
        "encode_cpu_ns": median(frames, "encode_cpu_ns"),
        "view_update_cpu_ns": median(frames, "view_update_cpu_ns"),
        "passes_ns": {
            name: statistics.median(row["passes_ns"][name] for row in frames)
            if frames[0]["passes_ns"][name] is not None else None
            for name in frames[0]["passes_ns"]
        },
        "mesh_buffer_bytes": frames[0]["mesh_buffer_bytes"],
        "mesh_stage_bytes": frames[0]["mesh_stage_bytes"],
        "resident_draw_buffer_bytes": frames[0]["resident_draw_buffer_bytes"],
        "resident_draw_resource_bytes": frames[0]["resident_draw_resource_bytes"],
        "forward_draws": frames[0]["forward_draws"],
        "draws_per_sun_map": frames[0]["draws_per_sun_map"],
    }


def run(command, root, env, arm, width, repeat):
    folder = root / f"{width}-{arm}-{repeat}"
    folder.mkdir()
    load = LoadRecord(folder)
    try:
        subprocess.run(command, cwd=ROOT, check=True, env=dict(
            env, THRUM_MESH_STAGE_PROOF_DIR=str(folder), THRUM_MESH_COST_ARM=arm,
            THRUM_MESH_COST_WIDTH=str(width),
        ))
    finally:
        witness = load.finish()
    data = json.loads((folder / "route.json").read_text())
    if len(data["frames"]) != 361 or data["extent"] != [width, width * 9 // 16]:
        raise ValueError("incomplete valley route samples")
    if data["path"] != ("Indirect" if arm == "indexed" else "MeshStages") or data["recipe"] != "AppleTile":
        raise ValueError("measured wrong cooked path or recipe")
    data.update(load=witness, load_samples=(folder / "system-iostat.txt").read_text(),
                repeat=repeat)
    if arm != "counts":
        for frame in data["frames"]:
            verify_residency(frame, arm)
        data["summary"] = summarize(data["frames"])
    return data


def verify_residency(frame, arm):
    sizes = frame["draw_resource_breakdown"]
    buffers = frame["mesh_buffer_bytes"] + sum(
        size for resource, size in sizes.items() if resource != "sampled_textures"
    )
    if buffers != frame["resident_draw_buffer_bytes"]:
        raise ValueError("inconsistent cooked draw buffer residency")
    if buffers + sizes["sampled_textures"] != frame["resident_draw_resource_bytes"]:
        raise ValueError("inconsistent cooked draw resource residency")
    if min(sizes["instances"], sizes["materials"], sizes["sampled_textures"]) <= 0:
        raise ValueError("missing shared cooked draw resources")
    indexed_cull = sizes["indirect_arguments"] > 0 and sizes["cull_uniforms"] > 0
    if arm == "indexed":
        if not indexed_cull or sizes["visibility"] <= 0 or frame["mesh_stage_bytes"] != 0:
            raise ValueError("missing indexed draw residency")
    elif sizes["indirect_arguments"] or sizes["cull_uniforms"] or frame["mesh_stage_bytes"] <= 0:
        raise ValueError("unexpected mesh-stage draw residency")


def compare(runs):
    indexed, mesh = [[row for row in runs if row["arm"] == arm] for arm in ("indexed", "mesh")]
    evidence = {}
    for key in ("timed_pass_span_ns", "frame_cpu_ns"):
        a, b = [[row["summary"][key] for row in arm] for arm in (indexed, mesh)]
        delta = statistics.mean(b) - statistics.mean(a)
        spread = max(abs(a[1] - a[0]), abs(b[1] - b[0]))
        ratio = delta / statistics.mean(a)
        evidence[key] = dict(delta_ns=delta, spread_ns=spread, fraction=ratio,
                             separated=abs(delta) > spread, regression_tripwire=ratio >= 0.25)
    return evidence


def check_retained_record(record_path=RETAINED_RECORD, readme_path=RETAINED_README):
    if not record_path.is_file():
        raise AssertionError(f"missing retained opt-in record: {record_path}")
    if not readme_path.is_file():
        raise AssertionError(f"missing retained opt-in report: {readme_path}")
    record = json.loads(record_path.read_text(encoding="utf-8"))
    readme = readme_path.read_text(encoding="utf-8")

    machine = record.get("machine") or {}
    for field in ("chip", "gpu_core_count", "memory_gib", "os_version"):
        if not machine.get(field):
            raise AssertionError(f"missing OS machine fact {field}")
    if not record.get("registry_digest") or not record.get("commit") or not record.get("launch_line"):
        raise AssertionError("missing registry_digest, commit or launch_line")
    if "THRUM_MESH_STAGES=on" not in record["launch_line"] or "THRUM_RECIPE" in record["launch_line"]:
        raise AssertionError(f"launch_line must turn path on with no recipe named: {record['launch_line']}")
    if not record.get("recipe_note") or "Apple tile" not in record["recipe_note"]:
        raise AssertionError("record must state that the opt-in also moves un-named launches to Apple tile")

    outside = record.get("outside_timed_pass_span") or {}
    for key in ("both", "indexed", "mesh"):
        if not outside.get(key):
            raise AssertionError(f"missing outside_timed_pass_span[{key}]")

    extents = record.get("extents") or []
    widths = [entry["width"] for entry in extents]
    if widths != [1280, 1920]:
        raise AssertionError(f"expected extents [1280, 1920], got {widths}")

    expected_order = [("indexed", 0), ("mesh", 0), ("mesh", 1), ("indexed", 1)]
    tripped = []
    for entry in extents:
        width = entry["width"]
        timings = entry.get("timings") or []
        actual_order = [(row["arm"], row["repeat"]) for row in timings]
        if actual_order != expected_order:
            raise AssertionError(f"{width}: expected interleaved order {expected_order}, got {actual_order}")
        for row in timings:
            expected_path = "Indirect" if row["arm"] == "indexed" else "MeshStages"
            if row["recipe"] != "AppleTile" or row["path"] != expected_path:
                raise AssertionError(f"{width} {row['arm']}: wrong recipe/path {row['recipe']}/{row['path']}")
            if row.get("frame_count", 0) != 361:
                raise AssertionError(f"{width} {row['arm']}: expected 361 frames, got {row.get('frame_count')}")
            if not row.get("load"):
                raise AssertionError(f"{width} {row['arm']}: missing machine load witness")
            summary = row["summary"]
            for field in ("timed_pass_span_ns", "frame_cpu_ns", "passes_ns",
                          "forward_draws", "draws_per_sun_map",
                          "mesh_buffer_bytes", "mesh_stage_bytes",
                          "resident_draw_buffer_bytes", "resident_draw_resource_bytes"):
                if field not in summary:
                    raise AssertionError(f"{width} {row['arm']}: missing summary.{field}")
            if row["arm"] == "indexed" and summary["passes_ns"].get("contribution compute") is None:
                raise AssertionError(f"{width} indexed: missing contribution compute pass timing")
            if row["arm"] == "mesh" and summary["passes_ns"].get("contribution compute") is not None:
                raise AssertionError(f"{width} mesh: unexpected contribution compute pass timing")
        recomputed = compare(timings)
        recorded = entry["comparison"]
        for metric in ("timed_pass_span_ns", "frame_cpu_ns"):
            for key in ("delta_ns", "spread_ns", "separated", "regression_tripwire"):
                if recorded[metric][key] != recomputed[metric][key]:
                    raise AssertionError(f"{width} {metric}.{key} mismatch: {recorded[metric][key]} != {recomputed[metric][key]}")
            if recorded[metric]["regression_tripwire"]:
                tripped.append((width, metric))
        shares = entry.get("triangle_shares") or {}
        if "synthetic forward opaque" not in shares:
            raise AssertionError(f"{width}: missing triangle_shares for forward pass")
        for group in ("terrain", "other_cooked"):
            if shares["synthetic forward opaque"][group]["total"] <= 0:
                raise AssertionError(f"{width}: missing triangle count for {group}")

    lower = readme.lower()
    if "timed-pass span" not in lower:
        raise AssertionError("README must call the GPU figure the timed-pass span")
    if re.search(r"whole[- ]frame'?s? gpu time", lower):
        if "not the whole frame's gpu time" not in lower and "not whole-frame gpu time" not in lower:
            raise AssertionError("README must not call the timed-pass span the whole frame's GPU time")
    if "apple tile" not in lower or "does not measure" not in lower:
        raise AssertionError("README must state that the opt-in moves no-recipe launches to Apple tile, which the pair does not measure")
    if any(not entry["comparison"][m]["separated"] for entry in extents for m in ("timed_pass_span_ns", "frame_cpu_ns")):
        if "no difference" not in lower:
            raise AssertionError("README must state that the pair shows no difference where spread exceeds delta")
    if tripped and "tripwire" not in lower:
        raise AssertionError(f"README must investigate tripped tripwires: {tripped}")
    if "entities" not in lower or "assumption" not in lower:
        raise AssertionError("README must include the WP3.4 entity estimate with stated assumptions")
    print(json.dumps({
        "status": "ok",
        "record": str(record_path.relative_to(ROOT)),
        "commit": record["commit"],
        "machine": machine,
        "registry_digest": record["registry_digest"],
        "extents": [
            {"width": e["width"], "comparison": e["comparison"]}
            for e in extents
        ],
        "tripped": tripped,
    }), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["valley", "check"])
    parser.add_argument("--output", type=Path)
    parser.add_argument("--retain", action="store_true",
                        help="Also write the compact opt-in record to .orchestrate/evidence/MESH-SHADING/WP3/opt-in-record.json")
    args = parser.parse_args()
    if args.action == "check":
        check_retained_record()
        return
    if os.uname().sysname != "Darwin":
        parser.error("Metal hardware is required")
    parent = ROOT / "tmp/mesh-shading-WP3"
    parent.mkdir(parents=True, exist_ok=True)
    root = args.output.resolve() if args.output else Path(tempfile.mkdtemp(prefix="cost-", dir=parent))
    root.mkdir(parents=True, exist_ok=True)
    print(f"cost evidence {root}", flush=True)
    store = root / "store"
    cook_valley(store)
    env = dict(os.environ, THRUM_REQUIRE_GPU="1", THRUM_SCENE="valley", THRUM_STARS="off",
               THRUM_RECONSTRUCTION="off", THRUM_ROUTE_OVERLAY="off",
               THRUM_MESH_STAGE_VALLEY_STORE=str(store))
    command = [
        "cargo", "test", "--release", "--locked", "--offline", "-p", "v1-game",
        "--features", "draw-probe", "--test", "it",
        "mesh_stage_gpu::valley::cost::route_cost", "--", "--exact", "--ignored", "--nocapture",
    ]
    subprocess.run(command[:command.index("mesh_stage_gpu::valley::cost::route_cost")] + ["--no-run"],
                   cwd=ROOT, env=env, check=True)
    machine = os_machine_facts()
    record = {
        "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "target": "mac-metal",
        "machine": machine,
        "launch_line": OPT_IN_LAUNCH_LINE,
        "recipe_note": (
            "With no recipe named, THRUM_MESH_STAGES=on also moves the launch from Portable to Apple tile. "
            "The pair holds the recipe fixed at Apple tile (comparing THRUM_MESH_STAGES=on with no recipe named "
            "against THRUM_RECIPE=apple-tile without THRUM_MESH_STAGES) so the two arms differ in the cooked path "
            "alone; the pair does not measure the recipe change."
        ),
        "mode": "release; 60 Hz fixed world route with capture off; every route tick submitted",
        "frame_cpu_scope": "Game frame upload plus encode through queue submission. Query readback and replay are excluded.",
        "residency_scope": "Logical buffer sizes and unpadded sampled texture bytes for the active cooked draw set "
                           "and its draw state, including the visible counter and readback if allocated. "
                           "Excludes the staging ring, renderer-owned resources (including the borrowed view uniform), "
                           "and driver padding and opaque allocations.",
        "timed_pass_span_scope": "First timed pass begin to surface consumer end, including inter-pass time. "
                                 "This is a timed-pass interval and not the whole frame's GPU time.",
        "outside_timed_pass_span": {
            "both": "Queued view, instance, light and Sun map uniform writes before the first pass.",
            "indexed": "Per-placement indexed cull uniform writes.",
            "mesh": "Placement stage uniform writes when its history flag changes.",
        },
        "counts_scope": "Separate fixed route replay with exact recorded view and caster matrices. "
                        "CPU classifies cooked meshlets and sums their triangles by placement and first rejection reason. "
                        "Each pair gives meshlets and triangles. Forward compute and object culls share the rule; "
                        "indexed casters submit whole meshes. Counts and their readback are outside the timing runs.",
        "extents": [],
    }
    compact_extents = []
    registry_digest = None
    for width in (1280, 1920):
        rows = [run(command, root, env, arm, width, repeat)
                for repeat, order in enumerate((("indexed", "mesh"), ("mesh", "indexed")))
                for arm in order]
        counts = run(command, root, env, "counts", width, 0)
        comparison = compare(rows)
        shares = summarize_triangle_shares(counts)
        for row in rows:
            if row["arm"] == "mesh" and registry_digest is None:
                registry_digest = row["registry_digest"]
        print(json.dumps({"width": width, "runs": [dict(arm=row["arm"], **row["summary"]) for row in rows],
                          "comparison": comparison}), flush=True)
        record["extents"].append(dict(width=width, timings=rows, accounting=counts,
                                      triangle_shares=shares, comparison=comparison))
        compact_extents.append({
            "width": width,
            "extent": [width, width * 9 // 16],
            "timings": [
                {
                    "arm": row["arm"],
                    "repeat": row["repeat"],
                    "recipe": row["recipe"],
                    "path": row["path"],
                    "hardware": row.get("hardware", []),
                    "adapter": row["adapter"],
                    "registry_digest": row["registry_digest"],
                    "frame_count": len(row["frames"]),
                    "load": row["load"],
                    "summary": row["summary"],
                }
                for row in rows
            ],
            "comparison": comparison,
            "triangle_shares": shares,
        })
    record["registry_digest"] = registry_digest
    with gzip.open(root / "valley-cost.json.gz", "wt", encoding="utf-8") as stream:
        json.dump(record, stream, separators=(",", ":"))
    if args.retain:
        RETAINED_DIR.mkdir(parents=True, exist_ok=True)
        compact = {k: v for k, v in record.items() if k != "extents"}
        compact["extents"] = compact_extents
        RETAINED_RECORD.write_text(json.dumps(compact, indent=2) + "\n", encoding="utf-8")
        print(f"retained {RETAINED_RECORD}", flush=True)


if __name__ == "__main__":
    main()
