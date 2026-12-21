#!/usr/bin/env python3
"""Run DEFORMABLES conformance digests and tick-cost baselines on Mac, Chrome and iPhone simulator."""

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

SCRATCH = ROOT / "tmp/deformables"
RETAINED = ROOT / "tests/fixtures/deformables/wp1-digests.txt"
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
    return env


def digest_file(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(target, profile):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "deformables-run"]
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
    return directory / ("deformables_run.wasm" if target == "chrome-webgpu" else "deformables-run")


def execute(target, artifact, scratch, method):
    invocation = [artifact, method]
    if target == "mac-metal":
        return command(invocation), {}
    if target == "ios-sim":
        lifecycle = scratch / "simulator.jsonl"
        rows = simulator_lifecycle.run_case(invocation, record=lifecycle, independent=False)
        events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
        return rows, {"lifecycle": events, "scope": "function"}
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run(
        [binding, "--target", "web", "--out-name", "deformables_run", "--out-dir", scratch, artifact],
        cwd=ROOT,
        check=True,
    )
    request = json.dumps({"method": method, "args": []})
    browser_cmd = ["node", "scripts/sim2d_browser.mjs", scratch, request, "deformables_run"]
    held_chrome = False
    if os.environ.get("ORCHESTRATE_SCRIPT"):
        held, _ = simulator_lifecycle.ancestor_locks()
        held_chrome = "chrome" in held
    raw = command(browser_cmd) if held_chrome else device_command("chrome", browser_cmd)
    result = json.loads(raw)
    return result["result"], {
        "user_agent": result["userAgent"],
        "cross_origin_isolated": result["crossOriginIsolated"],
        "wasm_bindgen": command([binding, "--version"]).strip(),
        "served_wasm_sha256": digest_file(scratch / "deformables_run_bg.wasm"),
    }


def compare_digests(expected, actual):
    expected_lines = expected.splitlines()
    actual_lines = actual.splitlines()
    if len(expected_lines) != 1800:
        raise ValueError(f"expected 1800 retained digest rows, found {len(expected_lines)}")
    for number, (want, got) in enumerate(itertools.zip_longest(expected_lines, actual_lines), start=1):
        if want != got:
            raise ValueError(f"digest mismatch at row {number}: retained {want!r}, got {got!r}")


def retain():
    artifact = build("mac-metal", "release")
    output = command([artifact, "run"])
    rows = output.splitlines()
    if len(rows) != 1800:
        raise ValueError(f"expected 1800 digest rows (3 fixtures x 600 ticks), got {len(rows)}")
    RETAINED.parent.mkdir(parents=True, exist_ok=True)
    RETAINED.write_text(output)
    return {
        "source": identity(),
        "profile": "release",
        "rows": len(rows),
        "artifact_sha256": digest_file(artifact),
        "reference_sha256": digest_file(RETAINED),
    }


def run_conformance(target, reference):
    source = identity()
    expected = reference.read_text()
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            actual, details = execute(target, artifact, Path(temp), "run")
            compare_digests(expected, actual)
            runs.append({
                "target": target,
                "profile": profile,
                "result": "pass",
                "rows": len(actual.splitlines()),
                "artifact_sha256": digest_file(artifact),
                "actual_sha256": hashlib.sha256(actual.encode()).hexdigest(),
                **details,
            })
    control = None
    if target == "mac-metal":
        mutated = expected.splitlines()
        fixture, tick, word = mutated[99].split()
        mutated[99] = f"{fixture} {tick} {int(word, 16) ^ 1:016x}"
        try:
            compare_digests("\n".join(mutated) + "\n", expected)
        except ValueError as error:
            if "row 100:" not in str(error):
                raise
            control = str(error)
        else:
            raise ValueError("mutated retained digest was accepted")
    return {
        "source": source,
        "reference": str(reference.relative_to(ROOT)),
        "reference_sha256": digest_file(reference),
        "runs": runs,
        "changed_digest_control": control,
    }


def validate_cost_rows(rows):
    expected_keys = {
        (fixture, size)
        for fixture in ("strand", "patch", "block")
        for size in (1000, 10000)
    }
    found_keys = set()
    for row in rows:
        key = (row["fixture"], row["target_particles"])
        found_keys.add(key)
        for field in ("particles", "constraints", "substeps", "particles_visited", "constraints_visited", "contacts_visited"):
            val = row[field]
            if type(val) is not int or val < 0:
                raise ValueError(f"{key}: invalid {field}: {val!r}")
        if not math.isfinite(row["tick_ms"]) or row["tick_ms"] < 0:
            raise ValueError(f"{key}: invalid tick_ms: {row['tick_ms']!r}")
    if found_keys != expected_keys or len(rows) != len(expected_keys):
        raise ValueError(f"cost row mismatch: missing {expected_keys - found_keys}, unexpected {found_keys - expected_keys}")


def run_costs(target):
    source = identity()
    artifact = build(target, "release")
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        load_before = os.getloadavg()
        output, details = execute(target, artifact, Path(temp), "costs")
        load_after = os.getloadavg()
    rows = output if target == "chrome-webgpu" else json.loads(output)
    validate_cost_rows(rows)
    for row in rows:
        row["mac_load_before"] = load_before
        row["mac_load_after"] = load_after
    return {
        "source": source,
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
    commands.add_parser("retain", help="retain Mac release digests for the WP1 fixtures")
    run_cmd = commands.add_parser("run", help="compare a target against retained WP1 digests")
    run_cmd.add_argument("--target", required=True, choices=TARGETS)
    run_cmd.add_argument("--reference", default=RETAINED, type=Path)
    cost_cmd = commands.add_parser("costs", help="measure tick costs at 1,000 and 10,000 particles")
    cost_cmd.add_argument("--target", required=True, choices=TARGETS[:2])
    args = parser.parse_args()
    try:
        if args.command == "retain":
            report = retain()
        elif args.command == "run":
            report = run_conformance(args.target, args.reference)
        else:
            report = run_costs(args.target)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
