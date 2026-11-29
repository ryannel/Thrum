#!/usr/bin/env python3
"""Retain the Mac release collision vectors and compare the three target builds."""

import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from sim2d_conformance import ROOT, command, device_command, identity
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
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)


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


def build(target, profile):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "sim3d-run"]
    if profile == "release":
        args.append("--release")
    triple = TRIPLES.get(target)
    if triple:
        args += ["--target", triple]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    target_directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
    directory = target_directory / (triple or "") / profile
    return directory / ("sim3d_run.wasm" if target == "chrome-webgpu" else "sim3d-run")


def execute(target, artifact, scratch):
    if target == "mac-metal":
        return command([artifact]), {}
    if target == "ios-sim":
        lifecycle = scratch / "simulator.jsonl"
        rows = simulator_lifecycle.run_case([artifact], record=lifecycle)
        events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
        return rows, {"lifecycle": events, "scope": "function"}
    # The reused browser driver makes its profile directory under tmp/sim2d.
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run([binding, "--target", "web", "--out-dir", scratch, artifact], cwd=ROOT, check=True)
    request = json.dumps({"method": "vectors", "args": []})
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("retain", help="regenerate the hand-worked packets and Mac release vectors")
    run = commands.add_parser("vectors", help="compare an actual target with the retained vectors")
    run.add_argument("--target", required=True, choices=TARGETS)
    run.add_argument("--reference", default=RETAINED, type=Path)
    run.add_argument("--require-family", choices=("fixed", "move"))
    args = parser.parse_args()
    try:
        report = retain() if args.command == "retain" else vectors(args.target, args.reference, args.require_family)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
