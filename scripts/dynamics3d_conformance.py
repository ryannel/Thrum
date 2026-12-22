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
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)
CASES = ("wp3",)


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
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


def execute_native_or_sim(target, artifact, scratch, cli_cmd):
    invocation = [artifact, cli_cmd]
    if target == "mac-metal":
        return command(invocation), {}
    lifecycle = scratch / f"simulator-{cli_cmd}.jsonl"
    rows = simulator_lifecycle.run_case(invocation, record=lifecycle, independent=False)
    events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
    return rows, {"lifecycle": events, "scope": "function"}


def execute_chrome(artifact, scratch, methods):
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run(
        [binding, "--target", "web", "--out-name", "dynamics3d_run", "--out-dir", scratch, artifact],
        cwd=ROOT,
        check=True,
    )
    request = json.dumps([{"method": m, "args": []} for m in methods])
    browser_cmd = ["node", "scripts/sim2d_browser.mjs", scratch, request, "dynamics3d_run"]
    held_chrome = False
    if os.environ.get("ORCHESTRATE_SCRIPT"):
        held, _ = simulator_lifecycle.ancestor_locks()
        held_chrome = "chrome" in held
    raw = command(browser_cmd) if held_chrome else device_command("chrome", browser_cmd)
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


def retain(case):
    if case != "wp3":
        raise ValueError(f"unsupported case {case}")
    artifact = build("mac-metal", "release")
    vectors = command([artifact, "wp3-vectors"])
    digests = command([artifact, "wp3-digests"])
    if not vectors.splitlines():
        raise ValueError("wp3-vectors produced no rows")
    if len(digests.splitlines()) != 601:
        raise ValueError(f"expected 601 wp3 digest rows (600 ticks + 1 witness), got {len(digests.splitlines())}")
    FIXTURES.mkdir(parents=True, exist_ok=True)
    WP3_VECTORS.write_text(vectors)
    WP3_DIGESTS.write_text(digests)
    return {
        "source": identity(),
        "case": case,
        "profile": "release",
        "vector_rows": len(vectors.splitlines()),
        "digest_rows": len(digests.splitlines()),
        "artifact_sha256": digest_file(artifact),
        "vectors_sha256": digest_file(WP3_VECTORS),
        "digests_sha256": digest_file(WP3_DIGESTS),
    }


def run_conformance(case, target):
    if case != "wp3":
        raise ValueError(f"unsupported case {case}")
    source = identity()
    expected_vectors = WP3_VECTORS.read_text()
    expected_digests = WP3_DIGESTS.read_text()
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        scratch = Path(temp)
        for profile in profiles:
            artifact = build(target, profile)
            if target == "chrome-webgpu":
                results, details = execute_chrome(artifact, scratch, ["wp3_vectors", "wp3_digests"])
                actual_vectors, actual_digests = results[0], results[1]
            else:
                actual_vectors, details_v = execute_native_or_sim(target, artifact, scratch, "wp3-vectors")
                actual_digests, details_d = execute_native_or_sim(target, artifact, scratch, "wp3-digests")
                details = details_d or details_v
            compare_lines("compound vector", expected_vectors, actual_vectors)
            compare_lines("wp3 digest", expected_digests, actual_digests)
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
        # Control 1: mutating one retained compound vector word must fail.
        mut_vec = expected_vectors.splitlines()
        parts = mut_vec[0].split()
        parts[-1] = f"{int(parts[-1], 16) ^ 1:08x}"
        mut_vec[0] = " ".join(parts)
        try:
            compare_lines("compound vector", "\n".join(mut_vec) + "\n", expected_vectors)
        except ValueError as err:
            vec_control = str(err)
        else:
            raise ValueError("mutated retained compound vector was accepted")

        # Control 2: mutating one retained tick digest must fail.
        mut_dig = expected_digests.splitlines()
        tag, tick, word = mut_dig[99].split()
        mut_dig[99] = f"{tag} {tick} {int(word, 16) ^ 1:016x}"
        try:
            compare_lines("wp3 digest", "\n".join(mut_dig) + "\n", expected_digests)
        except ValueError as err:
            dig_control = str(err)
        else:
            raise ValueError("mutated retained wp3 digest was accepted")

        controls = {
            "mutated_vector": vec_control,
            "mutated_digest": dig_control,
        }

    return {
        "source": source,
        "case": case,
        "vectors_reference": str(WP3_VECTORS.relative_to(ROOT)),
        "vectors_sha256": digest_file(WP3_VECTORS),
        "digests_reference": str(WP3_DIGESTS.relative_to(ROOT)),
        "digests_sha256": digest_file(WP3_DIGESTS),
        "runs": runs,
        "mutation_controls": controls,
    }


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


def run_costs(case, target):
    if case != "wp3":
        raise ValueError(f"unsupported case {case}")
    source = identity()
    artifact = build(target, "release")
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        scratch = Path(temp)
        load_before = os.getloadavg()
        if target == "chrome-webgpu":
            results, details = execute_chrome(artifact, scratch, ["wp3_costs"])
            rows = results[0]
        else:
            output, details = execute_native_or_sim(target, artifact, scratch, "wp3-costs")
            rows = json.loads(output)
        load_after = os.getloadavg()
    validate_wp3_cost_rows(rows)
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
