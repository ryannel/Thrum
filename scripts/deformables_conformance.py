#!/usr/bin/env python3
"""Wear the recorded cloak on the Mac, in Chrome and on the iPhone simulator: one digest, and its cost."""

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
from rust_compiler import CHANNEL

SCRATCH = ROOT / "tmp/deformables"
FIXTURES = ROOT / "examples/deformables-run/tests/fixtures"
RECORDING = FIXTURES / "cloak.bin"
RETAINED = FIXTURES / "cloak-digests.txt"
# The skeleton and gaits of the person who wears it, whose pose is timed. Made anew by every record.
PERSON = SCRATCH / "person.bin"
# Two nets, each through this many ticks.
ROWS = 2 * 240
CARGO = ["rustup", "run", CHANNEL, "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", CHANNEL, "rustc"]).strip())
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


def execute(target, artifact, folder, method):
    if target != "chrome-webgpu":
        invocation = [artifact, method, *([PERSON] if method == "costs" else [])]
        if target == "mac-metal":
            return command(invocation), {}
        return simulator_lifecycle.run_program(invocation), {"scope": "function"}
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run(
        [binding, "--target", "web", "--out-name", "deformables_run", "--out-dir", folder, artifact],
        cwd=ROOT,
        check=True,
    )
    if method == "costs":
        request = {"method": "timed", "args": [PERSON.read_bytes().hex()]}
    else:
        request = {"method": method, "args": []}
    browser = ["node", "scripts/sim2d_browser.mjs", folder, json.dumps(request), "deformables_run"]
    result = json.loads(device_command("chrome", browser))
    return result["result"], {
        "user_agent": result["userAgent"],
        "cross_origin_isolated": result["crossOriginIsolated"],
        "wasm_bindgen": command([binding, "--version"]).strip(),
        "served_wasm_sha256": digest_file(folder / "deformables_run_bg.wasm"),
    }


def compare_digests(expected, actual):
    expected_lines = expected.splitlines()
    if len(expected_lines) != ROWS:
        raise ValueError(f"expected {ROWS} retained digest rows, found {len(expected_lines)}")
    pairs = itertools.zip_longest(expected_lines, actual.splitlines())
    for number, (want, got) in enumerate(pairs, start=1):
        if want != got:
            raise ValueError(f"digest mismatch at row {number}: retained {want!r}, got {got!r}")


def scratch():
    SCRATCH.mkdir(parents=True, exist_ok=True)
    return SCRATCH


def write_recording(recording):
    scratch()
    names = {"THRUM_CLOAK_RECORDING": str(recording), "THRUM_CLOAK_PERSON": str(PERSON)}
    subprocess.run(
        [*CARGO, "test", "--locked", "--offline", "-p", "thrum-animation", "--test", "it", "--",
         "--ignored", "--exact", "cloak::record"],
        cwd=ROOT,
        env=cargo_environment() | names,
        check=True,
    )


def record():
    """Record the cloak and its wearer anew, for when either or the nets' format has changed."""
    write_recording(RECORDING)
    return {"source": identity(), "recording": digest_file(RECORDING), "bytes": RECORDING.stat().st_size}


def retain():
    artifact = build("mac-metal", "release")
    output = command([artifact, "run"])
    compare_digests(output, output)
    RETAINED.write_text(output)
    return {
        "source": identity(),
        "profile": "release",
        "rows": ROWS,
        "artifact_sha256": digest_file(artifact),
        "reference_sha256": digest_file(RETAINED),
    }


def run_conformance(target, reference):
    source = identity()
    expected = reference.read_text()
    runs = []
    with tempfile.TemporaryDirectory(dir=scratch()) as temp:
        for profile in ("release", "debug") if target == "mac-metal" else ("release",):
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
    return {
        "source": source,
        "reference": str(reference.relative_to(ROOT)),
        "reference_sha256": digest_file(reference),
        "runs": runs,
        "changed_digest_control": changed_control(expected),
    }


def changed_control(expected):
    """A digest that differs in one bit is refused."""
    rows = expected.splitlines()
    net, tick, word = rows[99].split()
    rows[99] = f"{net} {tick} {int(word, 16) ^ 1:016x}"
    try:
        compare_digests(expected, "\n".join(rows) + "\n")
    except ValueError as error:
        if "row 100:" in str(error):
            return str(error)
        raise
    raise ValueError("a changed digest was accepted")


def run_costs(target):
    source = identity()
    with tempfile.TemporaryDirectory(dir=scratch()) as temp:
        # The person comes from the same test that records, which leaves the retained recording alone.
        write_recording(Path(temp) / "cloak.bin")
        artifact = build(target, "release")
        load_before = os.getloadavg()
        output, details = execute(target, artifact, Path(temp), "costs")
        load_after = os.getloadavg()
    rows = output if target == "chrome-webgpu" else json.loads(output)
    if [row["what"] for row in rows] != ["coarse net", "full net", "pose at the tick"]:
        raise ValueError(f"unexpected cost rows: {rows}")
    return {
        "source": source,
        "target": target,
        "mac_load_before": load_before,
        "mac_load_after": load_after,
        "artifact_sha256": digest_file(artifact),
        "rows": rows,
        **details,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("record", help="record the template's cloak and its wearer anew")
    commands.add_parser("retain", help="retain the Mac's release digests of the recording")
    run_cmd = commands.add_parser("run", help="compare a target against the retained digests")
    run_cmd.add_argument("--target", required=True, choices=TARGETS)
    run_cmd.add_argument("--reference", default=RETAINED, type=Path)
    cost_cmd = commands.add_parser("costs", help="time both nets, their frames and the pose at the tick")
    cost_cmd.add_argument("--target", required=True, choices=TARGETS[:2])
    args = parser.parse_args()
    try:
        if args.command == "record":
            report = record()
        elif args.command == "retain":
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
