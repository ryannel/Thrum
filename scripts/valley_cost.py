#!/usr/bin/env python3
"""Build once, record the two surveyed reaches, and verify paired timing receipts."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
import time
import uuid

import valley_replay as replay

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / ".orchestrate/evidence/RIVERS/WP18"
SOURCES = ("Cargo.lock", "Cargo.toml", "crates", "examples/water",
           "scripts/valley_cost.py", "scripts/valley_replay.py")
BUILD = ["cargo", "test", "--locked", "--release", "--offline", "-p", "water-scene",
         "--test", "proof_gpu", "--no-run", "--message-format=json"]


def source():
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT)
    rev = git("rev-parse", "HEAD").decode().strip()
    replay.require(not git("status", "--porcelain", "--untracked-files=all", "--", *SOURCES),
                   "valley recording inputs differ from the committed revision")
    tree = git("ls-tree", "-r", "-z", rev, "--", *SOURCES)
    return rev, hashlib.sha256(tree).hexdigest()


def build():
    records = subprocess.check_output(BUILD, cwd=ROOT)
    executables = [item["executable"] for item in map(json.loads, records.splitlines())
                   if item.get("target", {}).get("name") == "proof_gpu" and item.get("executable")]
    replay.require(len(executables) == 1, "expected the water proof driver")
    return Path(executables[0])


def write(path, obj):
    path.write_text(json.dumps(obj, indent=2, allow_nan=False) + "\n")


def record():
    rev, fingerprint = source()
    program = build()
    replay.require(source() == (rev, fingerprint), "changed during build")
    identifier = uuid.uuid4().hex
    target = FOLDER / identifier
    target.mkdir(parents=True)
    metadata = dict(version=1, revision=rev, inputs=fingerprint, take=identifier,
                    system=platform.platform(), build=BUILD,
                    executable_sha256=hashlib.sha256(program.read_bytes()).hexdigest(), runs=[])
    write(target / "manifest.json", metadata)
    config = {k: v for k, v in os.environ.items() if not k.startswith(("THRUM_WATER_", "THRUM_VALLEY_"))}
    config.update(THRUM_REQUIRE_GPU="1", THRUM_WATER_QUALITY="high", THRUM_RECIPE="portable",
                  THRUM_WATER_RECIPE="portable", THRUM_WATER_OUTPUT=str(target),
                  THRUM_WATER_PROOF="valley-cost")
    for route in replay.REACHES:
        for arm in replay.ARMS:
            name = f"{route}-{arm}"
            run = f"{identifier}-{name}"
            begin, load = time.time_ns(), os.getloadavg()
            print(f"{run}  load {load[0]:.1f}", flush=True)
            env = dict(config, THRUM_VALLEY_ARM=arm, THRUM_VALLEY_TAKE=run, THRUM_WATER_WALK=route)
            subprocess.run([program, "--nocapture"], cwd=ROOT / "examples/water", env=env, check=True)
            end = time.time_ns()
            original = target / (name + ".json")
            data = original.read_bytes()
            replay.check_run(json.loads(data), arm)
            (target / (name + ".json.gz")).write_bytes(gzip.compress(data, compresslevel=4))
            original.unlink()
            metadata["runs"].append(dict(name=name, start_ns=begin, end_ns=end,
                                         load=load, digest=hashlib.sha256(data).hexdigest()))
            write(target / "manifest.json", metadata)
    replay.require(source() == (rev, fingerprint), "changed during run")
    verify(target)
    write(FOLDER / "current.json", {"take": identifier})


def verify(target):
    manifest = json.loads((target / "manifest.json").read_bytes())
    replay.require(manifest["version"] == 1 and manifest["take"] == target.name and
                   manifest["inputs"] == source()[1] and manifest["build"] == BUILD,
                   "changed valley scene, comparison, or build")
    names = [f"{r}-{a}" for r in replay.REACHES for a in replay.ARMS]
    replay.require([row["name"] for row in manifest["runs"]] == names, "incomplete comparison order")
    last = -1
    workload = {r: {} for r in replay.REACHES}
    for row in manifest["runs"]:
        name = row["name"]
        data = gzip.decompress((target / (name + ".json.gz")).read_bytes())
        replay.require(hashlib.sha256(data).hexdigest() == row["digest"], f"changed take {name}")
        replay.require(last < row["start_ns"] < row["end_ns"] and
                       len(row["load"]) == 3 and replay.readings(row["load"]), f"load or order {name}")
        last = row["end_ns"]
        route, arm = name.split("-", 1)
        take = json.loads(data)
        replay.require(take["run"] == f"{target.name}-{name}" and take["reach"] == route,
                       f"substituted take {name}")
        workload[route][arm] = take
    summary = {k: replay.validate_work(v) for k, v in workload.items()}
    for name, result in summary.items():
        stats = result["all"]
        diff = stats["full_minus_arm_ms"]
        print(name, "GPU span ms", stats["span_ms"]["full"],
              "control variation", stats["control_absolute_ms"])
        for arm, cost in sorted(diff.items(), key=lambda item: -item[1]["median"]):
            print(f"  {arm:14} {cost['median']:+7.3f} ms  {cost['above_control']}/191 above control")
    print("Scene span excludes present and unmeasured work. Pass durations may overlap.")
    write(target / "summary.json", summary)
    print(target / "summary.json")


CASES = {
    "replay": ("water-scene", (
        "shore::valley::tests::valley_replay_has_identical_wet_support_and_flux_in_each_arm",
        "floating::draw::landscape::mesh::stand::tests::clustered_trees_retain_every_caster_and_its_rotated_crown",
    )),
    "chart-support": ("thrum-water", (
        "prepare::support::chart::tests::every_owned_hit_keeps_both_triangles_at_all_gauges",
        "prepare::support::chart::tests::uncertain_reach_and_joins_keep_the_rectangle",
    )),
}


def guard_cases(subject):
    package, names = CASES[subject]
    result = subprocess.run(["cargo", "test", "--offline", "--locked", "-p", package, "--lib",
                             "--", "--exact", "--format", "pretty", *names],
                            cwd=ROOT, text=True, stdout=subprocess.PIPE, check=True)
    print(result.stdout)
    for name in names:
        replay.require(f"test {name} ... ok" in result.stdout.splitlines(), f"missing CPU guard {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="action", required=True)
    guard = modes.add_parser("guard")
    guard.add_argument("subject", choices=CASES)
    modes.add_parser("record")
    check = modes.add_parser("verify")
    check.add_argument("package", nargs=3, metavar="TARGET")
    args = parser.parse_args()
    if args.action == "guard":
        guard_cases(args.subject)
        if args.subject == "replay":
            subprocess.run([sys.executable, "-m", "unittest", "test_water_cost.ValleyReplay"],
                           cwd=ROOT / "scripts", check=True)
    elif args.action == "record":
        record()
    else:
        replay.require(args.package == ["RIVERS", "WP18", "mac-metal"], "unknown valley comparison")
        identifier = json.loads((FOLDER / "current.json").read_bytes())["take"]
        replay.require(uuid.UUID(hex=identifier).hex == identifier, "invalid take key")
        verify(FOLDER / identifier)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"valley comparison failed: {error}") from error
