#!/usr/bin/env python3
"""Build once, record the two surveyed reaches, and verify paired timing receipts."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile
import time
import uuid

import valley_depth
import valley_replay as replay
import valley_fragments as fragments

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / ".orchestrate/evidence/RIVERS/WP18"
SOURCES = ("Cargo.lock", "Cargo.toml", "crates", "examples/water",
           "scripts/valley_cost.py", "scripts/valley_replay.py", "scripts/valley_fragments.py",
           "scripts/valley_depth.py")
# What the two arms draw and how a pose is recorded. The engine under them may move on.
SCENE = ("examples/water/src/shore/valley.rs", "examples/water/src/shore/valley",
         "examples/water/tests/valley_cost.rs", "examples/water/tests/valley_cost")
BUILD = ["cargo", "test", "--locked", "--release", "--offline", "-p", "water-scene",
         "--test", "proof_gpu", "--no-run", "--message-format=json"]


def git(*args, root=None):
    return subprocess.check_output(["git", *args], cwd=root or ROOT)


def digest(rev, root=None):
    return hashlib.sha256(git("ls-tree", "-r", "-z", rev, "--", *SOURCES, root=root)).hexdigest()


def source():
    rev = git("rev-parse", "HEAD").decode().strip()
    replay.require(not git("status", "--porcelain", "--untracked-files=all", "--", *SOURCES),
                   "valley recording inputs differ from the committed revision")
    return rev, digest(rev)


def check_revision(manifest, root=None):
    """Bind a record to the merged commit it ran on, and return the inputs changed since.

    Other modules merge engine changes all day. They date a timing, which the report says, but
    only a changed scene or recorder makes it a record of something else.
    """
    rev = manifest["revision"]
    replay.require(re.fullmatch("[0-9a-f]{40}", rev) and subprocess.run(
        ["git", "merge-base", "--is-ancestor", rev, "HEAD"], cwd=root or ROOT,
        stderr=subprocess.DEVNULL).returncode == 0, "recorded on a commit outside this history")
    replay.require(digest(rev, root) == manifest["inputs"], "inputs differ from the recorded commit")
    replay.require(not git("diff", "--name-only", rev, "--", *SCENE, root=root),
                   "the valley scene or its recorder changed since the record")
    return git("diff", "--name-only", rev, "--", *SOURCES, root=root).decode().splitlines()


def build(target="proof_gpu"):
    command = [target if item == "proof_gpu" else item for item in BUILD]
    records = subprocess.check_output(command, cwd=ROOT)
    executables = [item["executable"] for item in map(json.loads, records.splitlines())
                   if item.get("target", {}).get("name") == target and item.get("executable")]
    replay.require(len(executables) == 1, "expected the water proof driver")
    return Path(executables[0])


def write(path, obj):
    path.write_text(json.dumps(obj, indent=2, allow_nan=False) + "\n")


def series(counting):
    return fragments.ARMS if counting else replay.ARMS


def current(pointer):
    key = json.loads((FOLDER / pointer).read_bytes())["take"]
    replay.require(uuid.UUID(hex=key).hex == key, "invalid take key")
    return FOLDER / key


def environment(output):
    config = {k: v for k, v in os.environ.items() if not k.startswith(("THRUM_WATER_", "THRUM_VALLEY_"))}
    return dict(config, THRUM_REQUIRE_GPU="1", THRUM_WATER_QUALITY="high", THRUM_RECIPE="portable",
                THRUM_WATER_RECIPE="portable", THRUM_WATER_OUTPUT=str(output), THRUM_WATER_PROOF="valley-cost")


def launch(program, config, route, arm, run):
    env = dict(config, THRUM_VALLEY_ARM=arm, THRUM_VALLEY_TAKE=run, THRUM_WATER_WALK=route)
    subprocess.run([program, "--nocapture"], cwd=ROOT / "examples/water", env=env, check=True)


def warm():
    """Draw every arm once and keep nothing.

    Metal caches compiled shaders for this build. An arm's first launch can take minutes and a
    later one seconds, so a take after this fits the device lock's time limit.
    """
    program = build()
    with tempfile.TemporaryDirectory() as folder:
        for arm in replay.ARMS:
            launch(program, environment(folder), replay.REACHES[0], arm, "warm")


def record(counting):
    parent = current("current.json") if counting else None
    rev, fingerprint = source()
    program = build()
    replay.require(source() == (rev, fingerprint), "changed during build")
    identifier = uuid.uuid4().hex
    target = FOLDER / identifier
    target.mkdir(parents=True)
    metadata = dict(version=2, timing=parent.name if parent else None, revision=rev, inputs=fingerprint, take=identifier,
                    system=platform.platform(), build=BUILD,
                    executable_sha256=hashlib.sha256(program.read_bytes()).hexdigest(), runs=[])
    if parent:
        stamps = json.loads((parent / "manifest.json").read_bytes())
        replay.require(stamps["inputs"] == fingerprint and stamps["version"] == metadata["version"]
                       and stamps["executable_sha256"] == metadata["executable_sha256"],
                       "the timing run used a different driver")
    write(target / "manifest.json", metadata)
    config = environment(target)
    for route in replay.REACHES:
        for arm in series(counting):
            name = f"{route}-{arm}"
            run = f"{identifier}-{name}"
            begin, load = time.time_ns(), os.getloadavg()
            print(f"{run}  load {load[0]:.1f}", flush=True)
            launch(program, config, route, arm, run)
            end = time.time_ns()
            original = target / (name + ".json")
            data = original.read_bytes()
            replay.check_run(json.loads(data), arm, counting=counting)
            witness = None
            if counting:
                path = target / (name + ".mask")
                raw = path.read_bytes()
                witness = hashlib.sha256(raw).hexdigest()
                path.with_suffix(".mask.gz").write_bytes(gzip.compress(raw, compresslevel=4))
                path.unlink()
            (target / (name + ".json.gz")).write_bytes(gzip.compress(data, compresslevel=4))
            original.unlink()
            metadata["runs"].append(dict(name=name, start_ns=begin, end_ns=end,
                                         mask=witness, load=load, digest=hashlib.sha256(data).hexdigest()))
            write(target / "manifest.json", metadata)
    replay.require(source() == (rev, fingerprint), "changed during run")
    if counting:
        metadata["guards"] = valley_depth.record(target, build("flow_bands_gpu"), config, ROOT)
        replay.require(source() == (rev, fingerprint), "changed during device guards")
        write(target / "manifest.json", metadata)
        verify(parent, target)
        replay.require(current("current.json") == parent, "timing run changed during count replay")
    else:
        verify(target)
    write(FOLDER / ("counts.json" if counting else "current.json"), {"take": identifier})


def read(target, parent=None):
    counting = parent is not None
    manifest = json.loads((target / "manifest.json").read_bytes())
    replay.require(manifest["version"] == 2 and manifest["take"] == target.name and
                   manifest["timing"] == (parent["take"] if parent else None) and
                   (not parent or manifest["executable_sha256"] == parent["executable_sha256"]) and
                   manifest["build"] == BUILD, "changed comparison or build")
    changed = check_revision(manifest)
    print(f"{target.name} ran at {manifest['revision'][:12]}. {len(changed)} engine or tool files changed since.")
    names = [f"{r}-{a}" for r in replay.REACHES for a in series(counting)]
    replay.require([row["name"] for row in manifest["runs"]] == names, "incomplete comparison order")
    last = -1
    masks = {r: {} for r in replay.REACHES}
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
        if counting:
            raw = gzip.decompress((target / (name + ".mask.gz")).read_bytes())
            replay.require(hashlib.sha256(raw).hexdigest() == row["mask"], f"changed coverage {name}")
            masks[route][arm] = raw
        else:
            replay.require(row["mask"] is None, f"unexpected counter copy {name}")
    return workload, masks, manifest


def verify(target, witness=None):
    workload, _, stamps = read(target)
    summary = {k: replay.validate_work(v) for k, v in workload.items()}
    for name, result in summary.items():
        stats = result["all"]
        diff = stats["full_minus_arm_ms"]
        print(name, "GPU span ms", stats["span_ms"]["full"],
              "control variation", stats["control_absolute_ms"])
        for arm, cost in sorted(diff.items(), key=lambda item: -item[1]["median"]):
            print(f"  {arm:14} {cost['median']:+7.3f} ms  {cost['above_control']}/191 above control")
        for view, part in result["by_view"].items():
            print(f"  {view:14} full {part['span_ms']['full']['median']:.3f} ms, water",
                  f"{part['direct_ms']['full_minus_weather']['median']:+.3f}, weather",
                  f"{part['direct_ms']['full_minus_water']['median']:+.3f}, both together",
                  f"{part['water_weather_interaction_ms']['median']:+.3f}")
        full = result["workloads"]["full"]
        print("  full arm:", full["updates"], "band updates,", ", ".join(
            f"{count} {name}" for name, count in sorted(full["work"].items())))
    print("Scene span excludes present and unmeasured work. Pass durations may overlap.")
    write(target / "summary.json", summary)
    print(target / "summary.json")
    if witness:
        work, masks, receipt = read(witness, stamps)
        valley_depth.verify(witness, receipt["guards"])
        reports = {}
        for reach, arms in work.items():
            report = fragments.compare(arms, workload[reach], masks[reach])
            reports[reach] = report
            for arm in ("full", "play"):
                print(reach, arm, report[arm]["trials_per_owned"], "trials per invoked owned fragment")
        write(witness / "counts-summary.json", reports)
        print(witness / "counts-summary.json")


CASES = {
    "replay": ("water-scene", (
        "shore::valley::tests::valley_replay_has_identical_wet_support_and_flux_in_each_arm",
        "floating::draw::landscape::mesh::stand::tests::clustered_trees_retain_every_caster_and_its_rotated_crown",
    )),
    "river-depth": ("thrum-water", (
        "quality::tests::river_depth_switches_only_the_presentation_intersection",
        "river_work::tests::registered_and_plain_intersections_validate_with_and_without_observation",
        "river_work::tests::play_requires_a_short_owned_crossing_on_one_deep_unjoined_sheet",
    )),
    "chart-support": ("thrum-water", (
        "prepare::support::chart::tests::every_owned_hit_keeps_both_triangles_at_all_gauges",
        "prepare::support::chart::tests::uncertain_reach_and_joins_keep_the_rectangle",
    )),
    "reflection-quality": ("thrum-render", (
        "atmosphere::gpu::chart_schedule::tests::reflection_filter_round_trip_rebuilds_every_level",
        "atmosphere::gpu::chart_schedule::tests::reflection_filter_change_during_a_spread_refresh_keeps_each_level_consistent",
        "atmosphere::gpu::chart_schedule::tests::chained_levels_record_the_sky_of_their_own_refresh",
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
    modes.add_parser("warm")
    modes.add_parser("record")
    modes.add_parser("record-work")
    check = modes.add_parser("verify")
    check.add_argument("package", nargs=3, metavar="TARGET")
    args = parser.parse_args()
    if args.action == "guard":
        guard_cases(args.subject)
        if args.subject == "replay":
            subprocess.run([sys.executable, "-m", "unittest", "test_water_cost.ValleyReplay",
                            "test_water_cost.ValleyRevision"],
                           cwd=ROOT / "scripts", check=True)
    elif args.action == "warm":
        warm()
    elif args.action in {"record", "record-work"}:
        record(args.action == "record-work")
    elif args.package == ["WATERS", "WP50", "mac-metal"]:
        verify(current("current.json"), current("counts.json"))
    else:
        replay.require(args.package == ["RIVERS", "WP18", "mac-metal"], "unknown valley comparison")
        verify(current("current.json"))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"valley comparison failed: {error}") from error
