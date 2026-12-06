#!/usr/bin/env python3
"""Run 3D collision vectors, the reference walk and collision costs on their targets."""

import argparse
import hashlib
import itertools
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

from sim2d_conformance import ROOT, command, device_command, identity, load_cost_record
import simulator_lifecycle

SCRATCH = ROOT / "tmp/sim3d"
FIXTURES = ROOT / "examples/sim3d-run/tests/fixtures"
INPUTS = FIXTURES / "pair-inputs.txt"
RETAINED = FIXTURES / "pair-vectors.txt"
INDEX_INPUTS = FIXTURES / "index-inputs.txt"
INDEX_RETAINED = FIXTURES / "index-vectors.txt"
FIXED_INPUTS = FIXTURES / "fixed-inputs.txt"
FIXED_RETAINED = FIXTURES / "fixed-vectors.txt"
MOVE_RETAINED = FIXTURES / "move-vectors.txt"
WALK_RETAINED = FIXTURES / "walk-digests.txt"
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES, "linux-host")


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
    return env


def render_inputs(test):
    log = subprocess.check_output(
        [*CARGO, "test", "--locked", "--offline", "-p", "thrum-sim3d", "--test", "it",
         f"conformance::{test}", "--", "--exact", "--nocapture"],
        cwd=ROOT, text=True, env=cargo_environment())
    rows = [line.removeprefix("input ") for line in log.splitlines() if line.startswith("input ")]
    if not rows or len({row.split(" ", 1)[0] for row in rows}) != len(rows):
        raise ValueError(f"{test} input IDs must be nonempty and unique")
    return "\n".join(rows) + "\n"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(target, profile, *, costs=False):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "sim3d-run"]
    if costs:
        args.extend(("--example", "sim3d-costs"))
    if profile == "release":
        args.append("--release")
    triple = TRIPLES.get(target)
    if target == "chrome-webgpu" and not costs:
        args.append("--lib")
    if triple:
        args += ["--target", triple]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    target_directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
    directory = target_directory / (triple or "") / profile
    if costs:
        return directory / "examples" / ("sim3d-costs.wasm" if triple else "sim3d-costs")
    return directory / ("sim3d_run.wasm" if target == "chrome-webgpu" else "sim3d-run")


def execute(target, artifact, scratch, method="vectors", *args):
    invocation = [artifact, method, *args] if method != "browser_costs" else [artifact, scratch]
    if target in {"mac-metal", "linux-host"}:
        return command(invocation), {}
    if target == "ios-sim":
        lifecycle = scratch / "simulator.jsonl"
        rows = simulator_lifecycle.run_case(invocation, record=lifecycle)
        events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
        return rows, {"lifecycle": events, "scope": "function"}
    # The reused browser driver makes its profile directory under tmp/sim2d.
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run([binding, "--target", "web", "--out-name", "sim3d_run", "--out-dir", scratch, artifact], cwd=ROOT, check=True)
    request = json.dumps({"method": method, "args": args})
    result = json.loads(device_command(
        "chrome", ["node", "scripts/sim2d_browser.mjs", scratch, request, "sim3d_run"]))
    return result["result"], {"user_agent": result["userAgent"],
                              "cross_origin_isolated": result["crossOriginIsolated"],
                              "wasm_bindgen": command([binding, "--version"]).strip(),
                              "served_wasm_sha256": digest(scratch / "sim3d_run_bg.wasm")}


def compare(expected, actual):
    for number, (want, got) in enumerate(
            itertools.zip_longest(expected.splitlines(), actual.splitlines()), start=1):
        if want != got:
            vector = (want or got or "<empty>").split(" ", 1)[0]
            words = itertools.zip_longest((want or "").split(), (got or "").split())
            word, (retained, actual) = next(
                ((position, pair) for position, pair in enumerate(words, start=1)
                 if pair[0] != pair[1]),
                (0, (want, got)),
            )
            raise ValueError(
                f"vector {vector} differs at row {number}, word {word}: "
                f"retained {retained!r}, got {actual!r}")


def retain():
    INPUTS.write_text(render_inputs("hand_worked_inputs"))
    INDEX_INPUTS.write_text(render_inputs("index_inputs"))
    artifact = build("mac-metal", "release")
    retained = command([artifact])
    rows = retained.splitlines(keepends=True)
    split = next((i for i, row in enumerate(rows) if row.startswith("index/")), len(rows))
    fixed_start = next((i for i, row in enumerate(rows) if row.startswith("fixed/")), len(rows))
    move_start = next((i for i, row in enumerate(rows) if row.startswith("move/")), len(rows))
    if not 0 < split < fixed_start < move_start < len(rows):
        raise ValueError("Mac release must return pair, index, fixed and move vectors in family order")
    RETAINED.write_text("".join(rows[:split]))
    INDEX_RETAINED.write_text("".join(rows[split:fixed_start]))
    FIXED_RETAINED.write_text("".join(rows[fixed_start:move_start]))
    MOVE_RETAINED.write_text("".join(rows[move_start:]))
    return {"source": identity(), "inputs_sha256": digest(INPUTS),
            "index_inputs_sha256": digest(INDEX_INPUTS), "artifact_sha256": digest(artifact),
            "reference_sha256": digest(RETAINED), "index_reference_sha256": digest(INDEX_RETAINED),
            "fixed_inputs_sha256": digest(FIXED_INPUTS), "fixed_reference_sha256": digest(FIXED_RETAINED),
            "vectors": len(rows), "index_vectors": fixed_start - split,
            "fixed_vectors": move_start - fixed_start, "move_vectors": len(rows) - move_start,
            "move_reference_sha256": digest(MOVE_RETAINED)}


def family_size(output, family):
    return sum(row.startswith(f"{family}/") for row in output.splitlines())


def require_output_family(output, family, label):
    if family and family_size(output, family) == 0:
        raise ValueError(f"{label} output is missing the {family} vector family")


def vectors(target, reference, required_family):
    source = identity()
    expected = (reference.read_text() + INDEX_RETAINED.read_text()
                + FIXED_RETAINED.read_text() + MOVE_RETAINED.read_text())
    require_output_family(expected, required_family, "retained")
    if target == "mac-metal":
        compare(INPUTS.read_text(), render_inputs("hand_worked_inputs"))
        compare(INDEX_INPUTS.read_text(), render_inputs("index_inputs"))
    profiles = ["release", "debug"] if target == "mac-metal" else ["release"]
    report = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            actual, details = execute(target, artifact, Path(temp))
            require_output_family(actual, required_family, f"{target} {profile}")
            compare(expected, actual)
            report.append({"target": target, "profile": profile, "result": "pass",
                           "vector_count": len(actual.splitlines()), "fixed_vector_count": family_size(actual, "fixed"),
                           "move_vector_count": family_size(actual, "move"), "artifact_sha256": digest(artifact),
                           "actual_sha256": hashlib.sha256(actual.encode()).hexdigest(), **details})
    return {"source": source, "inputs_sha256": digest(INPUTS),
            "index_inputs_sha256": digest(INDEX_INPUTS), "reference_sha256": digest(reference),
            "index_reference_sha256": digest(INDEX_RETAINED),
            "fixed_inputs_sha256": digest(FIXED_INPUTS), "fixed_reference_sha256": digest(FIXED_RETAINED),
            "move_reference_sha256": digest(MOVE_RETAINED), "required_family": required_family, "runs": report}


def walk_report(target, artifact, scratch, mode):
    args = ((mode == "straight", mode == "parallel") if target == "chrome-webgpu"
            else (() if mode == "rewind" else (mode,)))
    output, details = execute(target, artifact, scratch, "walk", *args)
    return (output if target == "chrome-webgpu" else json.loads(output)), details


def validate_walk(report, mode):
    shape_witnesses = {"climb", "wall_stop", "wall_slide", "steep_refusal", "downhill_snap"}
    shapes = report["movement"]
    if set(shapes) != {"sphere", "capsule", "cuboid"} or any(
            set(witnesses) != shape_witnesses or min(witnesses.values()) <= 0
            for witnesses in shapes.values()):
        raise ValueError(f"{mode}: missing walk movement witness: {shapes}")
    for name in ("terrain_ray", "mesh_ray", "gate_added", "gate_removed"):
        if report[name] <= 0:
            raise ValueError(f"{mode}: missing walk witness {name}")
    if (report["changed_rewinds"] > 0) != (mode != "straight"):
        raise ValueError(f"{mode}: unexpected changed rewind count {report['changed_rewinds']}")
    if (report["parallel_jobs"] > 0) != (mode == "parallel"):
        raise ValueError(f"{mode}: unexpected parallel job count {report['parallel_jobs']}")


def walk_rows(report):
    return [f"{tick} {word}" for tick, word in enumerate(report["timeline"], 1)]


def compare_walk(expected, report):
    for tick, (want, got) in enumerate(itertools.zip_longest(expected, walk_rows(report)), 1):
        if want != got:
            raise ValueError(f"walk tick {tick}: retained {want!r}, got {got!r}")


def retain_walk():
    artifact = build("mac-metal", "release")
    report, _ = walk_report("mac-metal", artifact, None, "straight")
    validate_walk(report, "straight")
    WALK_RETAINED.write_text("\n".join(walk_rows(report)) + "\n")
    return {"source": identity(), "profile": "release", "mode": "straight",
            "artifact_sha256": digest(artifact), "reference_sha256": digest(WALK_RETAINED),
            "observations": report}


def walk(target, reference):
    source = identity()
    expected = reference.read_text().splitlines()
    runs = []
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    modes = ("straight", "rewind", "parallel") if target == "mac-metal" else ("rewind",)
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            for mode in modes:
                report, details = walk_report(target, artifact, Path(temp), mode)
                compare_walk(expected, report)
                validate_walk(report, mode)
                runs.append({"target": target, "profile": profile, "mode": mode, "result": "pass",
                             "artifact_sha256": digest(artifact), **report, **details})
    if target == "mac-metal":
        # Exercise the same comparator with a changed word, while retaining the original file.
        changed = expected.copy()
        tick, word = changed[7].split()
        changed[7] = f"{tick} {int(word, 16) ^ 1:016x}"
        try:
            compare_walk(changed, runs[0])
        except ValueError as error:
            if not str(error).startswith("walk tick 8:"):
                raise
            control = str(error)
        else:
            raise ValueError("changed walk digest was accepted")
    else:
        control = None
    return {"source": source, "reference_sha256": digest(reference), "runs": runs,
            "changed_digest_control": control}


COLLIDER_COUNTS = (2_000, 5_000, 10_000)
INDEX_KINDS = ("index_build", "overlap", "nearest", "ray", "sweep")
MESH_TRIANGLES = {"rock": 224, "hill": 8_192, "terrain": 61_664}
MESH_PATHS = ("examples/starter/assets/meshes/rock", "examples/mirror/assets/meshes/hill",
              "examples/v1-game/assets/showcase/terrain")
GROUNDS = (*MESH_TRIANGLES, "heightfield")
REPEATS = (1, 2)
NO_SIM2D = {
    "nearest": "No isolated nearest-k benchmark in the retained SIM-2D records.",
    "ray": "No ray in the retained SIM-2D records.",
    "sweep": "No sweep in the retained SIM-2D records.",
    "mesh_piece": "No mesh-piece build in the retained SIM-2D records.",
    "heightfield_piece": "No heightfield-piece build in the retained SIM-2D records.",
    "moves": "No kinematic move in the retained SIM-2D records.",
    "level": "No fixed-level assembly in the retained SIM-2D records.",
}


def cost_key(row):
    return row["kind"], row.get("colliders", row.get("ground"))


def count(row, field, minimum=0):
    value = row[field]
    if type(value) is not int or value < minimum:
        raise ValueError(f"{cost_key(row)}: invalid {field}: {value!r}")


def validate_cost_rows(rows, *, previous=False):
    expected = ({(kind, size) for kind in INDEX_KINDS for size in COLLIDER_COUNTS}
                | {("mesh_piece", ground) for ground in MESH_TRIANGLES}
                | {("moves", ground) for ground in GROUNDS}
                | {("heightfield_piece", "heightfield"), ("level", None)})
    keys = {cost_key(row) for row in rows}
    if keys != expected or len(rows) != len(expected):
        raise ValueError(f"cost row mismatch: missing {expected - keys}, unexpected {keys - expected}, "
                         f"got {len(rows)} rows for {len(keys)} workloads")
    for row in rows:
        kind, workload = cost_key(row)
        if not math.isfinite(row["ms"]) or row["ms"] < 0:
            raise ValueError(f"{cost_key(row)}: invalid measured time")
        if kind in INDEX_KINDS or kind == "moves":
            count(row, "allocations")
        if kind in INDEX_KINDS[1:]:
            count(row, "boxes_examined", 1)
            count(row, "pair_tests", 1)
            if row["queries"] != 2_000:
                raise ValueError(f"{cost_key(row)}: expected 2,000 queries")
        elif kind == "moves":
            count(row, "pair_tests", 2_000)
            if (row["moves"], row["floor_support"]) != (2_000, 2_000):
                raise ValueError(f"{cost_key(row)}: final floor support must be 2,000 / 2,000: {row}")
        elif kind == "mesh_piece":
            if row["triangles"] != MESH_TRIANGLES[workload]:
                raise ValueError(f"{cost_key(row)}: wrong triangle count")
            if not previous or "vertices" in row:
                count(row, "vertices", 1)
        elif kind == "heightfield_piece" and row["samples_per_side"] != 65:
            raise ValueError("cost heightfield must have 65 samples per side")
        elif kind == "level" and row["pieces"] != 257:
            raise ValueError("cost level must have 257 pieces")


def sim2d_costs(target):
    path = ROOT / f"tests/fixtures/sim-2d/costs-{target}.json"
    record = load_cost_record(path)
    if record["target"] != target:
        raise ValueError(f"{path}: expected target {target}")
    runs = record["runs"]
    repeats = [run.get("repeat") for run in runs]
    if any(type(repeat) is not int for repeat in repeats) or sorted(repeats) != list(REPEATS):
        raise ValueError(f"{path}: expected SIM-2D repeats 1 and 2 exactly once, got {repeats}")
    fields = ("index_median_ms", "tick_median_ms", "neighbours_per_tick", "tick_ms_per_neighbour")
    by_size = {size: [] for size in COLLIDER_COUNTS}
    for run in sorted(runs, key=lambda run: run["repeat"]):
        rows = [row for row in run["rows"] if row["trace"] == "crowd" and not row["parallel"]]
        if len(rows) != len(COLLIDER_COUNTS) or {row["bodies"] for row in rows} != set(COLLIDER_COUNTS):
            raise ValueError(f"{path}: expected one serial Crowd row per collider count in each run")
        for row in rows:
            figures = {field: row[field] for field in fields}
            if any(type(value) not in (int, float) or not math.isfinite(value) or value <= 0
                   for value in figures.values()):
                raise ValueError(f"{path}: invalid SIM-2D cost figures: {figures}")
            by_size[row["bodies"]].append({"repeat": run["repeat"], "load": run["load"], **figures})
    metadata = {name: record[name] for name in ("commit", "utc", "load", "machine")}
    return {**metadata, "path": str(path.relative_to(ROOT)), "sha256": digest(path)}, by_size


def add_comparison(row, sim2d):
    kind, size = cost_key(row)
    if kind == "index_build":
        row["sim2d"] = {
            "figures": [{"repeat": r["repeat"], "load": r["load"], "index_median_ms": r["index_median_ms"]}
                        for r in sim2d[size]],
            "scope": "One hashed grid build over circles on a plane beside one tree build over mixed 3D shapes.",
        }
    elif kind == "overlap":
        row["ms_per_pair_test"] = row["ms"] / row["pair_tests"]
        row["sim2d"] = {
            "figures": [{key: value for key, value in r.items() if key != "index_median_ms"}
                        for r in sim2d[size]],
            "scope": "2D times the whole Crowd rules tick with every body asking. "
                     "3D times overlap queries alone with 2,000 asking.",
        }
    else:
        row["sim2d"] = {"scope": NO_SIM2D[kind]}


def add_tripwires(row, same_size, smaller):
    row["tripwires"] = {}
    flags = row["tripwires"]
    if row.get("allocations", 0) > 0:
        flags["warmed_allocations"] = row["allocations"]
    if row["kind"] == "moves" and row["ms"] > 16.7:
        flags["60_hz_move_period"] = {"period_ms": 16.7, "ms": row["ms"]}
    counters = ("boxes_examined", "pair_tests")
    kind = row["kind"]
    work_fields = ("colliders",) if kind == "index_build" else counters
    if kind == "mesh_piece":
        work_fields = ("vertices", "triangles")
    if (same_size and same_size["ms"] > 0
            and all(row.get(name) == same_size[name] for name in work_fields if name in same_size)):
        ratio = row["ms"] / same_size["ms"]
        row["same_work_time_ratio"] = ratio
        if ratio > 1.25:
            flags["25_percent_slower"] = ratio
    if smaller and smaller["ms"] > 0:
        time_ratio = row["ms"] / smaller["ms"]
        growth = {field: row[field] / smaller[field] for field in work_fields}
        workload_field = "ground" if kind == "mesh_piece" else "colliders"
        row["growth_from_smaller_workload"] = {workload_field: smaller[workload_field],
                                               "time_ratio": time_ratio, **growth}
        if time_ratio > max(growth.values()):
            flags["time_outgrew_work"] = time_ratio


def report_cost_rows(rows, sim2d, prior):
    predecessors = {
        (kind, larger): (kind, smaller)
        for kind in (*INDEX_KINDS, "mesh_piece")
        for smaller, larger in itertools.pairwise(MESH_TRIANGLES if kind == "mesh_piece" else COLLIDER_COUNTS)
    }
    current = {cost_key(row): row for row in rows}
    for key, row in current.items():
        add_comparison(row, sim2d)
        add_tripwires(row, prior.get(key), current.get(predecessors.get(key)))
    return current


def costs(target, previous):
    sim2d_source, sim2d = sim2d_costs(target)
    prior = {}
    if previous:
        record = load_cost_record(previous)
        if record["target"] != target:
            raise ValueError(f"{previous}: cost baseline must be from {target}")
        validate_cost_rows(record["runs"][-1]["rows"], previous=True)
        prior = {cost_key(row): row for row in record["runs"][-1]["rows"]}
    source = identity()
    asset_paths = [ROOT / (mesh + suffix) for mesh in MESH_PATHS for suffix in (".gltf", ".bin")]
    assets = {}
    artifact = build(target, "release", costs=True)
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        scratch = Path(temp)
        for path in asset_paths:
            content = path.read_bytes()
            assets[str(path.relative_to(ROOT))] = hashlib.sha256(content).hexdigest()
            if target == "chrome-webgpu":
                content = content.decode("latin-1").encode("utf-8")
            (scratch / path.name).write_bytes(content)
        for repeat in REPEATS:
            load_before = os.getloadavg()
            output, details = execute(target, artifact, scratch, "browser_costs")
            load_after = os.getloadavg()
            rows = output if target == "chrome-webgpu" else json.loads(output)
            validate_cost_rows(rows)
            prior = report_cost_rows(rows, sim2d, prior)
            runs.append({"repeat": repeat, "profile": "release", "load_before": load_before,
                         "load_after": load_after, "rows": rows, **details})
    return {"source": source, "target": target, "load_scope": "taken under load", "assets": assets,
            "artifact_sha256": digest(artifact), "sim2d_source": sim2d_source,
            "previous": str(previous) if previous else None, "runs": runs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("retain", help="regenerate the hand-worked packets and Mac release vectors")
    run = commands.add_parser("vectors", help="compare an actual target with the retained vectors")
    run.add_argument("--target", required=True, choices=TARGETS)
    run.add_argument("--reference", default=RETAINED, type=Path)
    run.add_argument("--require-family", choices=("fixed", "move"))
    commands.add_parser("retain-walk", help="retain a straight, corrected Mac release walk")
    walk_parser = commands.add_parser("walk", help="compare the recorded walk with retained digests")
    walk_parser.add_argument("--target", required=True, choices=TARGETS)
    walk_parser.add_argument("--reference", default=WALK_RETAINED, type=Path)
    cost_parser = commands.add_parser("costs", help="record two release cost runs")
    cost_parser.add_argument("--target", required=True, choices=TARGETS[:2])
    cost_parser.add_argument("--previous", type=Path, help="compare with a prior same-target cost record")
    args = parser.parse_args()
    if getattr(args, "target", None) == "linux-host" and sys.platform != "linux":
        parser.error("linux-host must run on Linux")
    try:
        if args.command == "retain":
            report = retain()
        elif args.command == "vectors":
            report = vectors(args.target, args.reference, args.require_family)
        elif args.command == "retain-walk":
            report = retain_walk()
        elif args.command == "walk":
            report = walk(args.target, args.reference)
        else:
            report = costs(args.target, args.previous)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    if getattr(args, "target", None) == "linux-host":
        report.update(platform=sys.platform, architecture=platform.machine())
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
