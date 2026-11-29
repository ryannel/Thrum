#!/usr/bin/env python3
"""Record which Cargo packages rebuild on successive rules profile runs."""
from collections import Counter
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
SUITE_BUILDS = ROOT / "target/game-rules-tests"
SUITE_PACKAGES = {"arena-rules", "checked-game-rules", "external-game", "arena_rules",
                  "slow-declaration-game"}
PROFILE_PACKAGES = {"checked-game-rules", "crowd-sdk", "profile-control"}


def fingerprints(roots):
    """Read Cargo's last actual invocation marker for each unit."""
    markers = {}
    for root in roots:
        for path in root.rglob("invoked.timestamp"):
            if path.parent.name == "fingerprint":
                package = path.parents[2].name
            elif path.parent.parent.name == ".fingerprint":
                # Older Cargo stores a package name and unit hash together.
                package = re.sub(r"-[0-9a-f]{16}$", "", path.parent.name)
            else:
                # Running an existing build script is not compiling it.
                continue
            markers[path] = (package, path.stat().st_mtime_ns)
    return markers


def measure(args, roots):
    before = fingerprints(roots)
    started = time.monotonic()
    with tempfile.TemporaryFile(mode="w+") as output:
        with subprocess.Popen([sys.executable, *args], cwd=ROOT, stdout=output,
                              stderr=subprocess.STDOUT) as child:
            load = [os.getloadavg()]
            while child.poll() is None:
                time.sleep(0.25)
                load.append(os.getloadavg())
        elapsed = round(time.monotonic() - started, 2)
        if child.returncode:
            output.seek(0)
            raise RuntimeError(f"{args} exited {child.returncode}\n{output.read()}")
    compiled = Counter(value[0] for path, value in fingerprints(roots).items()
                       if before.get(path) != value)
    return {
        "seconds": elapsed,
        "compiled_packages": dict(sorted(compiled.items())),
        "load_average": {
            "start_1m_5m_15m": load[0],
            "end_1m_5m_15m": load[-1],
            "range_1m": [min(row[0] for row in load), max(row[0] for row in load)],
        },
    }


def main():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version", "1", "--no-deps"],
        cwd=ROOT, text=True))
    profile_builds = {Path(metadata[key]) for key in ("target_directory", "build_directory")}
    record = {
        "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "target": "mac-metal",
        "machine": platform.machine(),
        "logical_cpus": os.cpu_count(),
        "cargo": subprocess.check_output(["cargo", "--version"], cwd=ROOT, text=True).strip(),
        "stable_cargo": subprocess.check_output(
            ["rustup", "run", "stable", "cargo", "--version"], cwd=ROOT, text=True).strip(),
        "method": ("Changed Cargo invocation markers by package and unit. Units rebuilt multiple "
                   "times count once. The temporary declaration executable is linked directly by rustc."),
        "commands": [],
    }
    checks = [
        (["scripts/test_game_rules.py"], {SUITE_BUILDS}, SUITE_PACKAGES, "external-game"),
        (["scripts/sim2d_profile.py", "check"], profile_builds, PROFILE_PACKAGES, "checked-game-rules"),
    ]
    for args, roots, allowed, required in checks:
        runs = [measure(args, roots), measure(args, roots)]
        warm = set(runs[1]["compiled_packages"])
        record["commands"].append({
            "command": ["python3", *args],
            "runs": runs,
            "unexpected_warm_packages": sorted(warm - allowed),
            "missing_warm_fixture": required not in warm,
        })
    print(json.dumps(record, indent=2))
    return int(any(row["unexpected_warm_packages"] or row["missing_warm_fixture"]
                   for row in record["commands"]))


if __name__ == "__main__":
    sys.exit(main())
