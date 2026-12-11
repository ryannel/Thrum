#!/usr/bin/env python3
"""Run navigation vectors and the reference trek on their targets, and make or check the cell-size comparison."""

import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from sim2d_conformance import ROOT, command, device_command, identity
import simulator_lifecycle

SCRATCH = ROOT / "tmp/nav"
RETAINED = ROOT / "examples/nav-run/tests/fixtures/nav-vectors.txt"
TREK_RETAINED = ROOT / "examples/nav-run/tests/fixtures/trek-digests.txt"
AGENT_SOURCE = ROOT / "crates/thrum-nav/src/agent.rs"
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)
FAMILIES = ("tile/", "query/", "change/", "walk/")
AGENTS = ("walker", "small")
# Witnesses on the timeline a trek ends with, and those only a rewind gives.
TREK_WITNESSES = ("built_on_demand", "stale_replaced", "incomplete_extended")
REWIND_WITNESSES = ("changed_rewinds", "abandoned_usable", "abandoned_generation")
TREK_MODES = ("straight", "rewind", "parallel")
# The fields every cell row must carry; times are recorded and never judged.
CELL_FIELDS = ("fraction", "divisions", "agent", "cell_size", "named_right", "named_wrong",
               "narrowest_gap_body_widths", "tile", "tile_cells", "tile_ms_median")
# The fields a fresh run must reproduce exactly.
CELL_ANSWERS = ("named_right", "named_wrong", "narrowest_gap_body_widths", "tile", "tile_cells",
                "tile_open_spans", "tiles_in_trek")
DEFAULT_DIVISIONS = (2, 3, 4, 6)


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
    return env


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(target, profile):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "nav-run"]
    if profile == "release":
        args.append("--release")
    triple = TRIPLES.get(target)
    if target == "chrome-webgpu":
        args.append("--lib")
    if triple:
        args += ["--target", triple]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / (triple or "") / profile
    return directory / ("nav_run.wasm" if target == "chrome-webgpu" else "nav-run")


def execute(target, artifact, scratch, method="vectors", *args):
    if target == "mac-metal":
        return command([artifact, method, *args]), {}
    if target == "ios-sim":
        lifecycle = scratch / "simulator.jsonl"
        rows = simulator_lifecycle.run_case([artifact, method, *args], record=lifecycle)
        events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
        return rows, {"lifecycle": events, "scope": "function"}
    # The reused browser driver makes its profile directory under tmp/sim2d.
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run([binding, "--target", "web", "--out-name", "nav_run", "--out-dir", scratch, artifact],
                   cwd=ROOT, check=True)
    request = json.dumps({"method": method, "args": list(args)})
    result = json.loads(device_command(
        "chrome", ["node", "scripts/sim2d_browser.mjs", scratch, request, "nav_run"]))
    return result["result"], {"user_agent": result["userAgent"],
                              "cross_origin_isolated": result["crossOriginIsolated"],
                              "wasm_bindgen": command([binding, "--version"]).strip(),
                              "served_wasm_sha256": digest(scratch / "nav_run_bg.wasm")}


def compare(expected, actual):
    for number, (want, got) in enumerate(
            itertools.zip_longest(expected.splitlines(), actual.splitlines()), start=1):
        if want != got:
            vector = (want or got or "<empty>").split(" ", 1)[0]
            words = itertools.zip_longest((want or "").split(), (got or "").split())
            word, (retained, actual_word) = next(
                ((position, pair) for position, pair in enumerate(words, start=1) if pair[0] != pair[1]),
                (0, (want, got)))
            raise ValueError(f"vector {vector} differs at row {number}, word {word}: "
                             f"retained {retained!r}, got {actual_word!r}")


def family_counts(rows):
    return {family.rstrip("/"): sum(row.startswith(family) for row in rows.splitlines())
            for family in FAMILIES}


def require_families(rows, label):
    counts = family_counts(rows)
    missing = [family for family, count in counts.items() if count == 0]
    if missing:
        raise ValueError(f"{label} is missing the {', '.join(missing)} vector families")
    return counts


def retain():
    artifact = build("mac-metal", "release")
    rows = command([artifact, "vectors"])
    counts = require_families(rows, "Mac release output")
    RETAINED.write_text(rows)
    return {"source": identity(), "artifact_sha256": digest(artifact),
            "reference_sha256": digest(RETAINED), "vectors": len(rows.splitlines()), "families": counts}


def vectors(target):
    source = identity()
    expected = RETAINED.read_text()
    require_families(expected, "the retained file")
    profiles = ["release", "debug"] if target == "mac-metal" else ["release"]
    report = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            actual, details = execute(target, artifact, Path(temp))
            counts = require_families(actual, f"{target} {profile}")
            compare(expected, actual)
            report.append({"target": target, "profile": profile, "result": "pass",
                           "vector_count": len(actual.splitlines()), "families": counts,
                           "artifact_sha256": digest(artifact),
                           "actual_sha256": hashlib.sha256(actual.encode()).hexdigest(), **details})
    return {"source": source, "reference_sha256": digest(RETAINED), "runs": report}


def trek_report(target, artifact, scratch, mode):
    """One trek run: the browser takes (straight, parallel); the executable takes the mode."""
    if target == "chrome-webgpu":
        # The browser driver has already parsed the returned JSON.
        return execute(target, artifact, scratch, "trek", mode == "straight", mode == "parallel")
    output, details = execute(target, artifact, scratch, "trek", mode)
    return json.loads(output), details


def validate_trek(report, mode):
    witnesses = report["witnesses"]
    for name in TREK_WITNESSES:
        if witnesses[name] <= 0:
            raise ValueError(f"{mode}: no trek witness {name}: {witnesses}")
    for name in REWIND_WITNESSES:
        if (witnesses[name] > 0) != (mode != "straight"):
            raise ValueError(f"{mode}: unexpected {name} count {witnesses[name]}")
    if (report["parallel_jobs"] > 0) != (mode == "parallel"):
        raise ValueError(f"{mode}: unexpected parallel job count {report['parallel_jobs']}")


def trek_rows(report):
    return [f"{tick} {word}" for tick, word in enumerate(report["timeline"], 1)]


def compare_trek(expected, report):
    for tick, (want, got) in enumerate(itertools.zip_longest(expected, trek_rows(report)), 1):
        if want != got:
            raise ValueError(f"trek tick {tick}: retained {want!r}, got {got!r}")


def retain_trek():
    artifact = build("mac-metal", "release")
    report, _ = trek_report("mac-metal", artifact, None, "straight")
    validate_trek(report, "straight")
    TREK_RETAINED.write_text("\n".join(trek_rows(report)) + "\n")
    return {"source": identity(), "profile": "release", "mode": "straight",
            "artifact_sha256": digest(artifact), "reference_sha256": digest(TREK_RETAINED),
            "ticks": len(report["timeline"]), "witnesses": report["witnesses"]}


def trek(target, reference=TREK_RETAINED):
    source = identity()
    expected = reference.read_text().splitlines()
    if not expected:
        raise ValueError(f"{reference} retains no trek digests")
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    modes = TREK_MODES if target == "mac-metal" else ("straight", "rewind")
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            for mode in modes:
                report, details = trek_report(target, artifact, Path(temp), mode)
                compare_trek(expected, report)
                validate_trek(report, mode)
                runs.append({"target": target, "profile": profile, "mode": mode, "result": "pass",
                             "ticks": len(report["timeline"]), "witnesses": report["witnesses"],
                             "parallel_jobs": report["parallel_jobs"],
                             "artifact_sha256": digest(artifact), **details})
            if target == "mac-metal" and profile == "release":
                # The same comparator must refuse one changed retained digest, naming its tick.
                tick = len(expected) // 2 + 1
                changed = expected.copy()
                number, word = changed[tick - 1].split()
                changed[tick - 1] = f"{number} {int(word, 16) ^ 1:016x}"
                try:
                    compare_trek(changed, report)
                except ValueError as error:
                    if not str(error).startswith(f"trek tick {tick}:"):
                        raise
                    control = str(error)
                else:
                    raise ValueError("a changed trek digest was accepted")
    return {"source": source, "reference_sha256": digest(reference), "ticks": len(expected),
            "runs": runs, "changed_digest_control": control if target == "mac-metal" else None}


def chosen_divisions():
    match = re.search(r"pub const CELL_DIVISIONS: i32 = (\d+);", AGENT_SOURCE.read_text())
    if not match:
        raise ValueError(f"{AGENT_SOURCE} names no CELL_DIVISIONS")
    return int(match.group(1))


def run_cells(divisions):
    artifact = build("mac-metal", "release")
    rows = json.loads(command([artifact, "cells", *map(str, divisions)]))
    return rows, artifact


def make_cells(output, divisions, why):
    rows, artifact = run_cells(divisions)
    chosen = chosen_divisions()
    record = {"source": identity(), "build": {"profile": "release", "artifact_sha256": digest(artifact),
                                              "cpu_count": os.cpu_count()},
              "machine_load": {"loadavg_1_5_15": os.getloadavg(), "quiet": False,
                               "note": "taken while other builders worked; times are a tripwire, never a gate"},
              "chosen": {"fraction": f"1/{chosen}", "divisions": chosen, "why": why},
              "rows": rows}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    check_cells(output)
    return record


def check_cells(path):
    record = json.loads(path.read_text())
    rows = record.get("rows") or []
    for row in rows:
        missing = [field for field in CELL_FIELDS if field not in row]
        if missing:
            raise ValueError(f"cell row {row.get('fraction')} {row.get('agent')} lacks {missing}")
    fractions = sorted({row["divisions"] for row in rows})
    if len(fractions) < 3:
        raise ValueError(f"the comparison has {len(fractions)} fractions; it needs at least three")
    for division, agent in itertools.product(fractions, AGENTS):
        if not any(row["divisions"] == division and row["agent"] == agent for row in rows):
            raise ValueError(f"no row for 1/{division} and the {agent}")
    chosen = record.get("chosen") or {}
    if not chosen.get("why"):
        raise ValueError("the record does not say why its fraction was chosen")
    if chosen.get("divisions") != chosen_divisions():
        raise ValueError(f"the record chose 1/{chosen.get('divisions')}, the crate uses 1/{chosen_divisions()}")
    if chosen["divisions"] not in fractions:
        raise ValueError("the chosen fraction is not among the compared ones")
    for row in rows:
        if row["divisions"] == chosen["divisions"] and row["named_wrong"]:
            raise ValueError(f"the chosen fraction gets {row['named_wrong']} wrong for the {row['agent']}")
    for field in ("build", "machine_load", "source"):
        if not record.get(field):
            raise ValueError(f"the record has no {field}")
    # A fresh run must give the same answers; times are never compared.
    fresh, _ = run_cells(fractions)
    key = lambda row: (row["divisions"], row["agent"])
    fresh_by = {key(row): row for row in fresh}
    for row in rows:
        again = fresh_by.get(key(row))
        if again is None:
            raise ValueError(f"a fresh run has no row for {key(row)}")
        for field in CELL_ANSWERS:
            if row.get(field) != again.get(field):
                raise ValueError(f"{key(row)} {field}: recorded {row.get(field)!r}, fresh {again.get(field)!r}")
    return {"record": str(path), "rows": len(rows), "fractions": [f"1/{d}" for d in fractions],
            "chosen": chosen["fraction"], "result": "pass"}


COST_TILES = ("open_ground", "post_stand", "boulder_bank")
COST_STEPS = ("rasterise", "walkable", "erode", "outline", "polygons")
COST_TILE_FIELDS = ("coord", "admitted_cost", "cells", "step_ms", "total_ms")
COST_PACES = ("walking", "running")
COST_WAIT_FIELDS = ("arrived", "ticks", "wait_ticks", "metres_per_tick")
COST_RANGES = ("short", "middle", "valley_long")
COST_QUESTION_FIELDS = ("questions", "complete", "visited_total", "visited_mean", "visited_max", "tick_ms")
COST_QUESTIONS = 2000


def cost_run():
    args = [*CARGO, "build", "--locked", "--offline", "--release", "-p", "v1-game", "--example", "nav_valley_cost"]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    artifact = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release/examples/nav_valley_cost"
    load = os.getloadavg()
    output = subprocess.run([str(artifact)], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    run = json.loads(output)
    run["build"] = {"profile": "release", "artifact_sha256": digest(artifact), "cpu_count": os.cpu_count()}
    run["machine_load"] = {"loadavg_1_5_15_before": load, "loadavg_1_5_15_after": os.getloadavg()}
    return run


def make_costs(output, quiet):
    runs = [cost_run(), cost_run()]
    record = {"source": identity(), "level": "the navigation selection over the valley crop in "
              "examples/v1-game/tests/fixtures/navigation", "quiet": quiet,
              "note": "two separate release runs; times are a tripwire, never a gate", "runs": runs}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    return check_costs(output)


def check_costs(path):
    """Fail on a missing row or count, never on a time."""
    record = json.loads(path.read_text())
    runs = record.get("runs") or []
    if len(runs) < 2:
        raise ValueError(f"the cost record has {len(runs)} runs; it needs two separate release runs")
    for field in ("source",):
        if not record.get(field):
            raise ValueError(f"the cost record has no {field}")
    for number, run in enumerate(runs, 1):
        label = f"run {number}"
        for field in ("build", "machine_load"):
            if not run.get(field):
                raise ValueError(f"{label} has no {field}")
        if run["build"].get("profile") != "release":
            raise ValueError(f"{label} is not a release build")
        tiles = {row.get("tile"): row for row in run.get("tiles") or []}
        for name in COST_TILES:
            row = tiles.get(name)
            if row is None:
                raise ValueError(f"{label} has no {name} tile")
            missing = [field for field in COST_TILE_FIELDS if field not in row]
            missing += [f"step_ms.{step}" for step in COST_STEPS if step not in (row.get("step_ms") or {})]
            if missing:
                raise ValueError(f"{label} {name} lacks {missing}")
        if not isinstance(run.get("allowance"), int) or run["allowance"] <= 0:
            raise ValueError(f"{label} names no allowance")
        waits = {row.get("pace"): row for row in run.get("waits") or []}
        for pace in COST_PACES:
            row = waits.get(pace)
            if row is None:
                raise ValueError(f"{label} has no wait row at {pace} pace")
            missing = [field for field in COST_WAIT_FIELDS if field not in row]
            if missing:
                raise ValueError(f"{label} {pace} lacks {missing}")
            if not row["arrived"]:
                raise ValueError(f"{label}: the walker at {pace} pace did not arrive")
        questions = {row.get("range"): row for row in run.get("questions") or []}
        for name in COST_RANGES:
            row = questions.get(name)
            if row is None:
                raise ValueError(f"{label} has no {name} path questions")
            missing = [field for field in COST_QUESTION_FIELDS if field not in row]
            if missing:
                raise ValueError(f"{label} {name} lacks {missing}")
            if row["questions"] != COST_QUESTIONS:
                raise ValueError(f"{label} {name} asked {row['questions']} questions, not {COST_QUESTIONS}")
    return {"record": str(path), "runs": len(runs), "result": "pass"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("retain", help="regenerate the retained vectors from a Mac release build")
    run = commands.add_parser("vectors", help="compare a target with the retained vectors")
    run.add_argument("--target", required=True, choices=TARGETS)
    commands.add_parser("retain-trek", help="retain the trek's digests from a straight, corrected Mac release run")
    trek_parser = commands.add_parser("trek", help="compare a target's trek with the retained digests")
    trek_parser.add_argument("--target", required=True, choices=TARGETS)
    trek_parser.add_argument("--reference", default=TREK_RETAINED, type=Path)
    costs = commands.add_parser("costs", help="make or check the navigation selection's cost record")
    costs_mode = costs.add_mutually_exclusive_group(required=True)
    costs_mode.add_argument("--output", type=Path, help="run two release runs and write the record")
    costs_mode.add_argument("--check", type=Path, help="check a record for every row and count")
    costs.add_argument("--quiet", action="store_true", help="the runs were taken under lock quiet")
    cells = commands.add_parser("cells", help="make or check the cell-size comparison")
    mode = cells.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path, help="run the comparison and write the record")
    mode.add_argument("--check", type=Path, help="check a record: every row, the choice, fresh answers")
    cells.add_argument("--divisions", type=int, nargs="+", default=list(DEFAULT_DIVISIONS))
    cells.add_argument("--why", default="", help="why the chosen fraction, for --output")
    args = parser.parse_args()
    try:
        if args.command == "retain":
            report = retain()
        elif args.command == "vectors":
            report = vectors(args.target)
        elif args.command == "retain-trek":
            report = retain_trek()
        elif args.command == "trek":
            report = trek(args.target, args.reference)
        elif args.command == "costs":
            report = make_costs(args.output, args.quiet) if args.output else check_costs(args.check)
        elif args.output:
            if not args.why:
                parser.error("--output needs --why")
            report = make_cells(args.output, args.divisions, args.why)
            report = {"record": str(args.output), "result": "pass"}
        else:
            report = check_cells(args.check)
    except (KeyError, OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
