#!/usr/bin/env python3
"""Run DYNAMICS-3D conformance vectors, 600-tick digests and step-cost baselines on Mac, Chrome and iPhone simulator."""

import argparse
import hashlib
import itertools
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from sim2d_conformance import ROOT, command, device_command, identity
import simulator_lifecycle

SCRATCH = ROOT / "tmp/dynamics3d"
FIXTURES = ROOT / "tests/fixtures/dynamics-3d"
WP3_VECTORS = FIXTURES / "compound-vectors.txt"
WP3_DIGESTS = FIXTURES / "wp3-digests.txt"
WP4_VECTORS = FIXTURES / "manifold-vectors.txt"
WP4_DIGESTS = FIXTURES / "wp4-digests.txt"
WP5_DIGESTS = FIXTURES / "wp5-digests.txt"
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)
# The worlds of examples/dynamics3d-run/src/scenes.rs. Each checks its own saves and rewind.
SCENES = ("land", "room", "door", "chains", "crane")
CASES = ("wp3", "wp4", "wp5", *SCENES)
WP5_WITNESS_KEYS = ("slept", "woke", "most_asleep", "quiet_stack_ticks", "restores")
WP4_WITNESS_KEYS = (
    "box_contacts",
    "capsule_contacts",
    "slope_contacts",
    "terrain_contacts",
    "sensor_begins",
    "sensor_ends",
    "pressed_events",
    "changed_rewinds",
)


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
    # An incremental build inlines nothing across crates, which triples the cost of a tick.
    env["CARGO_INCREMENTAL"] = "0"
    return env


def digest_file(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(target, profile):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "dynamics3d-run"]
    if profile == "release":
        args.append("--release")
    triple = TRIPLES.get(target)
    if target == "chrome-webgpu":
        args.append("--lib")
    if triple:
        args += ["--target", triple]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    target_directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
    directory = target_directory / (triple or "") / profile
    return directory / ("dynamics3d_run.wasm" if target == "chrome-webgpu" else "dynamics3d-run")


def request(case, what):
    """How the runner is asked for a case's vectors, digests or costs: its arguments, and in Chrome its call."""
    if case in SCENES:
        return [what, case], {"method": f"scene_{what}", "args": [case]}
    return [f"{case}-{what}"], {"method": f"{case}_{what}", "args": []}


def execute_native_or_sim(target, artifact, scratch, arguments):
    invocation = [artifact, *arguments]
    if target == "mac-metal":
        return command(invocation), {}
    lifecycle = scratch / f"simulator-{'-'.join(arguments)}.jsonl"
    rows = simulator_lifecycle.run_case(invocation, record=lifecycle, independent=False)
    events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
    return rows, {"lifecycle": events, "scope": "function"}


def execute_chrome(artifact, scratch, calls):
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run(
        [binding, "--target", "web", "--out-name", "dynamics3d_run", "--out-dir", scratch, artifact],
        cwd=ROOT,
        check=True,
    )
    browser_cmd = ["node", "scripts/sim2d_browser.mjs", scratch, json.dumps(calls), "dynamics3d_run"]
    raw = device_command("chrome", browser_cmd)
    result = json.loads(raw)
    details = {
        "user_agent": result["userAgent"],
        "cross_origin_isolated": result["crossOriginIsolated"],
        "wasm_bindgen": command([binding, "--version"]).strip(),
        "served_wasm_sha256": digest_file(scratch / "dynamics3d_run_bg.wasm"),
    }
    return result["result"], details


def compare_lines(kind, expected, actual):
    expected_lines = expected.splitlines()
    actual_lines = actual.splitlines()
    if not expected_lines:
        raise ValueError(f"retained {kind} file is empty")
    for number, (want, got) in enumerate(itertools.zip_longest(expected_lines, actual_lines), start=1):
        if want != got:
            words = itertools.zip_longest((want or "").split(), (got or "").split())
            word, (ret_w, act_w) = next(
                ((pos, pair) for pos, pair in enumerate(words, start=1) if pair[0] != pair[1]),
                (0, (want, got)),
            )
            raise ValueError(
                f"{kind} mismatch at row {number}, word {word}: retained {ret_w!r}, got {act_w!r}"
            )


def parse_witness(case, digests_text):
    """Read the counts that show a scene reached what it is for. The others have none."""
    keys = {"wp4": WP4_WITNESS_KEYS, "wp5": WP5_WITNESS_KEYS}.get(case)
    if keys is None:
        return None
    lines = digests_text.splitlines()
    if len(lines) != 601 or not lines[-1].startswith(f"{case}_witness "):
        raise ValueError(f"expected 601 {case} digest rows ending in {case}_witness, got {len(lines)}")
    fields = {}
    for token in lines[-1].split()[1:]:
        key, val = token.split("=", 1)
        fields[key] = val
    counts = {}
    for key in keys:
        if key not in fields:
            raise ValueError(f"{case}_witness missing required key {key}")
        num = int(fields[key])
        if num <= 0:
            raise ValueError(f"{case}_witness {key} must be positive, got {num}")
        counts[key] = num
    return counts


def case_paths(case):
    if case == "wp3":
        return WP3_VECTORS, WP3_DIGESTS, "compound vector", "wp3 digest"
    if case == "wp4":
        return WP4_VECTORS, WP4_DIGESTS, "manifold vector", "wp4 digest"
    if case == "wp5":
        return None, WP5_DIGESTS, None, "wp5 digest"
    if case in SCENES:
        return None, FIXTURES / f"{case}-digests.txt", None, f"{case} digest"
    raise ValueError(f"unsupported case {case}")


def retain(case):
    vec_path, dig_path, _, _ = case_paths(case)
    artifact = build("mac-metal", "release")
    vectors = command([artifact, *request(case, "vectors")[0]]) if vec_path else ""
    digests = command([artifact, *request(case, "digests")[0]])
    if vec_path and not vectors.splitlines():
        raise ValueError(f"{case}-vectors produced no rows")
    if len(digests.splitlines()) != 601:
        raise ValueError(f"expected 601 {case} digest rows (600 ticks + 1 witness), got {len(digests.splitlines())}")
    witness = parse_witness(case, digests)
    FIXTURES.mkdir(parents=True, exist_ok=True)
    if vec_path:
        vec_path.write_text(vectors)
    dig_path.write_text(digests)
    report = {
        "source": identity(),
        "case": case,
        "profile": "release",
        "vector_rows": len(vectors.splitlines()),
        "digest_rows": len(digests.splitlines()),
        "artifact_sha256": digest_file(artifact),
        "vectors_sha256": digest_file(vec_path) if vec_path else None,
        "digests_sha256": digest_file(dig_path),
    }
    if witness is not None:
        report["witness_counts"] = witness
    return report


def run_conformance(case, target):
    vec_path, dig_path, vec_kind, dig_kind = case_paths(case)
    source = identity()
    expected_vectors = vec_path.read_text() if vec_path else ""
    expected_digests = dig_path.read_text()
    witness_counts = parse_witness(case, expected_digests)
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        scratch = Path(temp)
        for profile in profiles:
            artifact = build(target, profile)
            if target == "chrome-webgpu":
                wanted = ("vectors", "digests") if vec_path else ("digests",)
                results, details = execute_chrome(artifact, scratch, [request(case, what)[1] for what in wanted])
                actual_vectors, actual_digests = results[0] if vec_path else "", results[-1]
            else:
                actual_vectors, details_v = "", {}
                if vec_path:
                    actual_vectors, details_v = execute_native_or_sim(
                        target, artifact, scratch, request(case, "vectors")[0]
                    )
                asked = request(case, "digests")[0]
                actual_digests, details_d = execute_native_or_sim(target, artifact, scratch, asked)
                details = details_d or details_v
            if vec_path:
                compare_lines(vec_kind, expected_vectors, actual_vectors)
            compare_lines(dig_kind, expected_digests, actual_digests)
            parse_witness(case, actual_digests)
            runs.append({
                "target": target,
                "profile": profile,
                "result": "pass",
                "vector_rows": len(actual_vectors.splitlines()),
                "digest_rows": len(actual_digests.splitlines()),
                "artifact_sha256": digest_file(artifact),
                "vectors_sha256": hashlib.sha256(actual_vectors.encode()).hexdigest(),
                "digests_sha256": hashlib.sha256(actual_digests.encode()).hexdigest(),
                **details,
            })

    controls = None
    if target == "mac-metal":
        controls = {}
        if vec_path:
            # Control 1: mutating one retained vector word must fail.
            mut_vec = expected_vectors.splitlines()
            parts = mut_vec[0].split()
            parts[-1] = f"{int(parts[-1], 16) ^ 1:08x}"
            mut_vec[0] = " ".join(parts)
            try:
                compare_lines(vec_kind, "\n".join(mut_vec) + "\n", expected_vectors)
            except ValueError as err:
                controls["mutated_vector"] = str(err)
            else:
                raise ValueError(f"mutated retained {vec_kind} was accepted")

        # Control 2: mutating one retained tick world digest must fail.
        mut_dig = expected_digests.splitlines()
        row_parts = mut_dig[99].split()
        row_parts[2] = f"{int(row_parts[2], 16) ^ 1:016x}"
        mut_dig[99] = " ".join(row_parts)
        try:
            compare_lines(dig_kind, "\n".join(mut_dig) + "\n", expected_digests)
        except ValueError as err:
            controls["mutated_digest"] = str(err)
        else:
            raise ValueError(f"mutated retained {dig_kind} was accepted")

        if case != "wp3":
            # Control 3: mutating one retained event digest must fail.
            mut_ev = expected_digests.splitlines()
            ev_parts = mut_ev[99].split()
            ev_parts[3] = f"{int(ev_parts[3], 16) ^ 1:016x}"
            mut_ev[99] = " ".join(ev_parts)
            try:
                compare_lines(dig_kind, "\n".join(mut_ev) + "\n", expected_digests)
            except ValueError as err:
                controls["mutated_event_digest"] = str(err)
            else:
                raise ValueError(f"mutated retained {case} event digest was accepted")

    report = {
        "source": source,
        "case": case,
        "vectors_reference": str(vec_path.relative_to(ROOT)) if vec_path else None,
        "vectors_sha256": digest_file(vec_path) if vec_path else None,
        "digests_reference": str(dig_path.relative_to(ROOT)),
        "digests_sha256": digest_file(dig_path),
        "runs": runs,
        "mutation_controls": controls,
    }
    if witness_counts is not None:
        report["witness_counts"] = witness_counts
    return report


def validate_wp3_cost_rows(rows):
    expected = {
        "empty": 0,
        "mixed_100": 100,
        "mixed_1000": 1000,
    }
    found = {}
    for row in rows:
        name = row["scenario"]
        found[name] = row["bodies"]
        for field in ("bodies", "awake", "indexed_parts", "candidate_pairs", "solved_points", "substeps", "timed_ticks"):
            val = row[field]
            if type(val) is not int or val < 0:
                raise ValueError(f"{name}: invalid {field}: {val!r}")
        if row["substeps"] != 4:
            raise ValueError(f"{name}: expected default 4 substeps, got {row['substeps']!r}")
        if row["awake"] != row["bodies"]:
            raise ValueError(f"{name}: awake ({row['awake']}) != bodies ({row['bodies']})")
        if row["bodies"] > 0 and row["indexed_parts"] <= row["bodies"]:
            raise ValueError(f"{name}: expected compound shapes so indexed_parts ({row['indexed_parts']}) > bodies ({row['bodies']})")
        if not math.isfinite(row["tick_ms"]) or row["tick_ms"] < 0:
            raise ValueError(f"{name}: invalid tick_ms: {row['tick_ms']!r}")
    if found != expected or len(rows) != len(expected):
        raise ValueError(f"cost row mismatch: expected {expected}, found {found}")


def validate_wp4_cost_rows(rows):
    expected = {
        "active_100": 100,
        "active_1000": 1000,
    }
    found = {}
    for row in rows:
        name = row["scenario"]
        found[name] = row["bodies"]
        for field in (
            "bodies",
            "awake",
            "candidate_pairs",
            "manifold_tests",
            "active_constraints",
            "solved_points",
            "events_emitted",
            "substeps",
            "timed_ticks",
        ):
            val = row[field]
            if type(val) is not int or val < 0:
                raise ValueError(f"{name}: invalid {field}: {val!r}")
        if row["substeps"] != 4:
            raise ValueError(f"{name}: expected default 4 substeps, got {row['substeps']!r}")
        if row["awake"] != row["bodies"]:
            raise ValueError(f"{name}: awake ({row['awake']}) != bodies ({row['bodies']})")
        for pos_field in ("candidate_pairs", "manifold_tests", "active_constraints", "solved_points"):
            if row[pos_field] <= 0:
                raise ValueError(f"{name}: expected positive {pos_field}, got {row[pos_field]}")
        if not math.isfinite(row["tick_ms"]) or row["tick_ms"] < 0:
            raise ValueError(f"{name}: invalid tick_ms: {row['tick_ms']!r}")
    if found != expected or len(rows) != len(expected):
        raise ValueError(f"cost row mismatch: expected {expected}, found {found}")


def validate_wp5_cost_rows(rows):
    expected = {"awake_box", "asleep_box", "awake_terrain", "asleep_terrain"}
    if {row["scenario"] for row in rows} != expected or len(rows) != len(expected):
        raise ValueError(f"cost row mismatch: expected {expected}, found {rows}")
    for row in rows:
        name = row["scenario"]
        if row["bodies"] != 1000 or row["awake"] + row["asleep"] != 1000:
            raise ValueError(f"{name}: {row['awake']} awake and {row['asleep']} asleep of {row['bodies']}")
        if name.startswith("awake") and row["awake"] != 1000:
            raise ValueError(f"{name}: only {row['awake']} awake")
        if name.startswith("asleep") and row["asleep"] < 950:
            raise ValueError(f"{name}: only {row['asleep']} asleep")
        if not 0 <= row["fastest_ms"] <= row["median_ms"] < math.inf:
            raise ValueError(f"{name}: invalid times")


def run_costs(case, target):
    if case not in CASES:
        raise ValueError(f"unsupported case {case}")
    source = identity()
    artifact = build(target, "release")
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        scratch = Path(temp)
        load_before = os.getloadavg()
        if target == "chrome-webgpu":
            results, details = execute_chrome(artifact, scratch, [request(case, "costs")[1]])
            rows = results[0]
        else:
            output, details = execute_native_or_sim(target, artifact, scratch, request(case, "costs")[0])
            rows = json.loads(output)
        load_after = os.getloadavg()
    if case == "wp3":
        validate_wp3_cost_rows(rows)
    elif case == "wp4":
        validate_wp4_cost_rows(rows)
    elif case == "wp5":
        validate_wp5_cost_rows(rows)
    for row in rows:
        row["mac_load_before"] = load_before
        row["mac_load_after"] = load_after
    return {
        "source": source,
        "case": case,
        "target": target,
        "load_scope": "taken under load",
        "mac_load_before": load_before,
        "mac_load_after": load_after,
        "artifact_sha256": digest_file(artifact),
        "rows": rows,
        **details,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    retain_cmd = commands.add_parser("retain", help="retain Mac release vectors and digests")
    retain_cmd.add_argument("--case", default="wp3", choices=CASES)
    run_cmd = commands.add_parser("run", help="compare a target against retained vectors and digests")
    run_cmd.add_argument("--case", default="wp3", choices=CASES)
    run_cmd.add_argument("--target", required=True, choices=TARGETS)
    cost_cmd = commands.add_parser("costs", help="measure warmed step-loop costs")
    cost_cmd.add_argument("--case", default="wp3", choices=CASES)
    cost_cmd.add_argument("--target", required=True, choices=TARGETS[:2])
    args = parser.parse_args()
    try:
        if args.command == "retain":
            report = retain(args.case)
        elif args.command == "run":
            report = run_conformance(args.case, args.target)
        else:
            report = run_costs(args.case, args.target)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
