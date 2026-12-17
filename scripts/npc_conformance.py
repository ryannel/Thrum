#!/usr/bin/env python3
"""Reproduce the reference herd and flock's, the reference crowd's or the reference bank's retained
digests on a target, print the bank's record of why an animal chose what it did, and record or check the neighbour pass's, steering's and avoidance's costs on the Mac, or the valley
herd's cost in the proving ground's wildlife selection (WP3)."""

import argparse
import hashlib
import itertools
import json
import math
import os
import time
from pathlib import Path
import subprocess
import sys
import tempfile

from sim2d_conformance import ROOT, command, device_command, identity, load_cost_record
import simulator_lifecycle

SCRATCH = ROOT / "tmp/npc"
RETAINED = {scene: ROOT / f"examples/npc-run/tests/fixtures/{scene}-digests.txt" for scene in ("herd", "crowd", "bank", "visit", "errand", "watch", "chase", "range")}
SIM2D_COSTS = ROOT / "tests/fixtures/sim-2d/costs-mac-metal.json"
CARGO = ["rustup", "run", "stable", "cargo"]
TRIPLES = {"chrome-webgpu": "wasm32-unknown-unknown", "ios-sim": "aarch64-apple-ios-sim"}
TARGETS = ("mac-metal", *TRIPLES)
GROUPS = ("herd", "flock")


def cargo_environment():
    env = dict(os.environ, RUSTC=command(["rustup", "which", "--toolchain", "stable", "rustc"]).strip())
    env.setdefault("RUSTC_WRAPPER", "")
    return env


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def build(target, profile, *, costs=False):
    args = [*CARGO, "build", "--locked", "--offline", "-p", "npc-run"]
    args.extend(("--example", "npc-costs") if costs else ())
    if profile == "release":
        args.append("--release")
    triple = TRIPLES.get(target)
    if target == "chrome-webgpu":
        args.append("--lib")
    if triple:
        args += ["--target", triple]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True, stdout=sys.stderr)
    directory = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / (triple or "") / profile
    if costs:
        return directory / "examples/npc-costs"
    return directory / ("npc_run.wasm" if target == "chrome-webgpu" else "npc-run")


def runs(target, artifact, scratch, modes, scene="herd"):
    """Return one report for each mode of a scene, with the device's details."""
    if target == "mac-metal":
        return [(json.loads(command([artifact, scene, *([] if mode == "rewind" else [mode])])), {})
                for mode in modes]
    if target == "ios-sim":
        reports = []
        for mode in modes:
            lifecycle = scratch / f"simulator-{mode}.jsonl"
            output = simulator_lifecycle.run_case(
                [artifact, scene, *([] if mode == "rewind" else [mode])], record=lifecycle)
            events = [json.loads(line) for line in lifecycle.read_text().splitlines()]
            reports.append((json.loads(output), {"lifecycle": events, "scope": "function"}))
        return reports
    # The reused browser driver makes its profile directory under tmp/sim2d.
    (ROOT / "tmp/sim2d").mkdir(parents=True, exist_ok=True)
    binding = Path.home() / ".cargo/bin/wasm-bindgen"
    subprocess.run([binding, "--target", "web", "--out-name", "npc_run", "--out-dir", scratch, artifact],
                   cwd=ROOT, check=True)
    request = json.dumps([{"method": scene, "args": [mode == "straight", mode == "parallel"]}
                          for mode in modes])
    result = json.loads(device_command("chrome", ["node", "scripts/sim2d_browser.mjs", scratch, request, "npc_run"]))
    details = {"user_agent": result["userAgent"], "cross_origin_isolated": result["crossOriginIsolated"],
               "wasm_bindgen": command([binding, "--version"]).strip(),
               "served_wasm_sha256": digest(scratch / "npc_run_bg.wasm")}
    return [(report, details) for report in result["result"]]


def rows(report):
    return [f"{tick} {word}" for tick, word in enumerate(report["timeline"], 1)]


def compare(expected, report, scene="herd"):
    for tick, (want, got) in enumerate(itertools.zip_longest(expected, rows(report)), 1):
        if want != got:
            raise ValueError(f"{scene} tick {tick}: retained {want!r}, got {got!r}")


def validate(report, mode, target):
    """Every witness the run counts, each above zero or as stated."""
    problems = []
    if report["route_corners"] != report["route_length"] or report["route_length"] < 2:
        problems.append(f"the herd's centre reached {report['route_corners']} of {report['route_length']} route corners")
    if not report["spread_within"]:
        problems.append(f"a herd member ended beyond {report['spread_limit']} units of the centre")
    if report["below_ground"] or report["below_floor_over_ridge"]:
        problems.append(f"flyers below the ground {report['below_ground']}, below the floor over the ridge "
                        f"{report['below_floor_over_ridge']}")
    if report["over_ridge"] <= 0:
        problems.append("no flyer crossed the ridge")
    if (report["changed_rewinds"] > 0) != (mode != "straight"):
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    if report["stepped"] <= 0 or report["one_query_each"] != report["stepped"]:
        problems.append(f"one query for each member in {report['one_query_each']} of {report['stepped']} ticks")
    for name in GROUPS:
        group = report[name]
        if group["terms"] < 2 or min(group["neighbours"], group["boxes_examined"], group["pair_tests"]) <= 0:
            problems.append(f"{name} work or terms missing: {group}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} {mode}: " + "; ".join(problems))


def validate_crowd(report, mode, target):
    """The crowd's witnesses: no touching, no wall breach, everyone through, one query each."""
    problems = []
    if report["overlaps"] or report["first_overlap"] is not None:
        problems.append(f"{report['overlaps']} overlaps, first {report['first_overlap']}")
    if report["wall_breaches"]:
        problems.append(f"{report['wall_breaches']} wall breaches, closest {report['wall_closest']}")
    if report["members"] < 50 or report["beyond"] != [report["members"]] * 2:
        problems.append(f"members beyond the gap {report['beyond']} of {report['members']} each")
    if (report["changed_rewinds"] > 0) != (mode != "straight"):
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    if report["stepped"] <= 0 or report["one_query_each"] != report["stepped"]:
        problems.append(f"one query for each member to each layer in {report['one_query_each']} of "
                        f"{report['stepped']} ticks")
    if min(report["neighbours"], report["edges"], report["steps"]) <= 0:
        problems.append("neighbours, edges or steps missing")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} crowd {mode}: " + "; ".join(problems))


def validate_bank(report, mode, target):
    """The bank's witnesses: one holder to a spot, turns taken, every choice rule seen at work."""
    problems = []
    if report["deer"] < 12 or report["birds"] < 8:
        problems.append(f"{report['deer']} deer and {report['birds']} birds")
    if report["crowded_ticks"]:
        problems.append(f"{report['crowded_ticks']} ticks with two holders at a spot")
    if report["pushed"]:
        problems.append(f"{report['pushed']} moves of an animal at its spot")
    for name in ("refused", "told_closed", "claimed_target", "done_inside_stay", "kept_by_bonus",
                 "held_by_stay", "changed_on_event", "stepped"):
        if report[name] <= 0:
            problems.append(f"{name} {report[name]}")
    if report["chose_after_closed"] != report["told_closed"]:
        problems.append(f"{report['chose_after_closed']} of {report['told_closed']} told their spot closed chose again")
    if len(report["drank"]) != report["deer"] or min(report["drank"]) <= 0:
        problems.append(f"drank {report['drank']}")
    if len(report["perched"]) != report["birds"] or min(report["perched"]) <= 0:
        problems.append(f"perched {report['perched']}")
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound or (report["dropped_claims"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}, dropped claims {report['dropped_claims']}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} bank {mode}: " + "; ".join(problems))


def validate_visit(report, mode, target):
    """The visit's witnesses: one holder per spot, drinking holds spot, alarm interrupts walking
    and drinking without leaking spots, guard search times out before the fourth sweep."""
    problems = []
    if report["deer"] < 8:
        problems.append(f"only {report['deer']} deer")
    if report["crowded_ticks"]:
        problems.append(f"{report['crowded_ticks']} ticks with two holders at a spot")
    if report["unheld_drink_ticks"]:
        problems.append(f"{report['unheld_drink_ticks']} ticks drinking/head-up without holding a spot")
    if report["leaked_spot_ticks"]:
        problems.append(f"{report['leaked_spot_ticks']} ticks holding a spot outside drink routine")
    if len(report["interrupted_walking"]) < 2:
        problems.append(f"interrupted walking {report['interrupted_walking']}")
    if len(report["interrupted_drinking"]) < 1:
        problems.append(f"interrupted drinking {report['interrupted_drinking']}")
    if report["completed_drinks"] <= 0:
        problems.append("no animal completed a drink routine")
    if report["guard_timed_out"] <= 0:
        problems.append("guard search never timed out")
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} visit {mode}: " + "; ".join(problems))


def validate_errand(report, mode, target):
    """The errand's witnesses (WP11.6): mover, crossings, gate, carry, despawn, kept spot, exit, overlay."""
    problems = []
    if report["porters"] < 6:
        problems.append(f"only {report['porters']} porters")
    for zero_field in (
        "two_carrier_ticks",
        "missing_load_ticks",
        "intent_for_game_moved_ticks",
        "porter1_held_after_interrupt_ticks",
        "watchman_lost_spot_ticks",
        "animal_moved_during_exit_ticks",
        "main_ended_by_overlay",
    ):
        if report[zero_field]:
            problems.append(f"{zero_field} = {report[zero_field]}")
    for true_field in (
        "porter1_interrupted_carrying",
        "porter0_interrupted_on_crossing",
        "porter0_finished_crossing_before_flee",
        "despawned_porter_load_exists",
        "watchman_held_across_two_routines",
    ):
        if not report[true_field]:
            problems.append(f"{true_field} was false")
    for pos_field in (
        "animal_exit_ticks",
        "overlay_glanced_while_main_ran",
        "default_crossing_ticks",
        "gate_opened_events",
    ):
        if report[pos_field] <= 0:
            problems.append(f"{pos_field} = {report[pos_field]}")
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} errand {mode}: " + "; ".join(problems))


def validate_watch(report, mode, target):
    """The watch's witnesses: sight, hearing, proximity, blocked rays, deferred ticks, renew, forget, alarm, return, rewind."""
    problems = []
    if report["herd"] < 20:
        problems.append(f"herd size {report['herd']} < 20")
    if report["ray_allowance"] >= report["herd"]:
        problems.append(f"ray allowance {report['ray_allowance']} >= herd {report['herd']}")
    if report["max_rays_cast"] > report["ray_allowance"]:
        problems.append(f"max rays cast {report['max_rays_cast']} > allowance {report['ray_allowance']}")
    for pos_field in (
        "sight_formed",
        "hearing_formed",
        "proximity_formed",
        "rays_blocked",
        "ticks_with_deferred_rays",
        "renewed",
        "forgotten",
        "alarm_ticks",
        "stepped",
    ):
        if report[pos_field] <= 0:
            problems.append(f"{pos_field} = {report[pos_field]}")
    if not report["returned_after_alarm"]:
        problems.append("herd did not return after alarm")
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    if (report["dropped_percepts"] > 0) != rewound:
        problems.append(f"dropped percepts {report['dropped_percepts']}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} watch {mode}: " + "; ".join(problems))


def validate_chase(report, mode, target):
    """The chase's witnesses: known target pursuit, lost at corner, search from last known, told shout, makerless noise, told refused, rewind."""
    problems = []
    if report["guards"] < 4:
        problems.append(f"guards {report['guards']} < 4")
    if report["wrong_steering_target_ticks"]:
        problems.append(f"wrong_steering_target_ticks = {report['wrong_steering_target_ticks']}")
    for pos_field in (
        "lost_steps",
        "search_from_last_known",
        "set_out_for_told",
        "set_out_for_place",
        "told_refused",
        "stepped",
    ):
        if report[pos_field] <= 0:
            problems.append(f"{pos_field} = {report[pos_field]}")
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} chase {mode}: " + "; ".join(problems))


def validate_range(report, mode, target):
    """The range's witnesses (WP6.3): all four tiers, transitions, POI wake at itinerary place,
    sleeper rule wake, kept-awake scoring beyond far, steering savings, and rewind."""
    problems = []
    if report["characters"] < 200:
        problems.append(f"characters {report['characters']} < 200")
    tier_ticks = report.get("tier_character_ticks") or []
    if len(tier_ticks) != 4 or any(c <= 0 for c in tier_ticks):
        problems.append(f"tier_character_ticks {tier_ticks}")
    for zero_field in ("woken_at_itinerary_mismatch", "dormant_place_mismatch"):
        if report[zero_field]:
            problems.append(f"{zero_field} = {report[zero_field]}")
    if not report["made_dormant_beside_poi_and_woken"]:
        problems.append("made_dormant_beside_poi_and_woken was false")
    for pos_field in (
        "moved_nearer",
        "moved_farther",
        "woken_by_poi",
        "woken_checked",
        "woken_after_refall",
        "dormant_places_checked",
        "kept_awake_scored_beyond_far",
        "stepped",
    ):
        if report[pos_field] <= 0:
            problems.append(f"{pos_field} = {report[pos_field]}")
    if report["steering_runs"] >= report["full_only_steering_runs"]:
        problems.append(
            f"steering_runs {report['steering_runs']} >= full_only {report['full_only_steering_runs']}"
        )
    rewound = mode != "straight"
    if (report["changed_rewinds"] > 0) != rewound:
        problems.append(f"changed rewinds {report['changed_rewinds']}")
    if (report["rewind_abandoned_tier_change_prevented"] > 0) != rewound:
        problems.append(
            f"rewind_abandoned_tier_change_prevented {report['rewind_abandoned_tier_change_prevented']}"
        )
    native = target != "chrome-webgpu"
    if (report["parallel_jobs"] > 0) != (mode == "parallel" and native):
        problems.append(f"parallel jobs {report['parallel_jobs']}")
    if problems:
        raise ValueError(f"{target} range {mode}: " + "; ".join(problems))


VALIDATE = {
    "herd": validate,
    "crowd": validate_crowd,
    "bank": validate_bank,
    "visit": validate_visit,
    "errand": validate_errand,
    "watch": validate_watch,
    "chase": validate_chase,
    "range": validate_range,
}


def why(trace, character, tick):
    """The bank's, visit's or errand's record for one character at or before a tick, as lines of text."""
    artifact = build("mac-metal", "release")
    subcommand = {"bank": "why", "visit": "why-visit", "errand": "why-errand"}[trace]
    arguments = [str(character if character is not None else 0)]
    if tick is not None:
        arguments.append(str(tick))
    return command([artifact, subcommand, *arguments])


def conform(target, reference, scene="herd"):
    source = identity()
    expected = reference.read_text().splitlines()
    report_runs = []
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    modes = ("straight", "rewind", "parallel") if target == "mac-metal" else ("rewind", "straight")
    SCRATCH.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        for profile in profiles:
            artifact = build(target, profile)
            for mode, (report, details) in zip(modes, runs(target, artifact, Path(temp), modes, scene)):
                compare(expected, report, scene)
                VALIDATE[scene](report, mode, target)
                timeline = report.pop("timeline")
                report_runs.append({"scene": scene, "target": target, "profile": profile, "mode": mode, "result": "pass",
                                    "ticks": len(timeline), "artifact_sha256": digest(artifact),
                                    "timeline_sha256": hashlib.sha256("\n".join(timeline).encode()).hexdigest(),
                                    **report, **details})
    control = None
    if target == "mac-metal":
        # The same comparator refuses one changed word, while the retained file stays as it is.
        changed = expected.copy()
        tick, word = changed[99].split()
        changed[99] = f"{tick} {int(word, 16) ^ 1:016x}"
        try:
            compare(changed, {"timeline": [row.split()[1] for row in expected]}, scene)
        except ValueError as error:
            if not str(error).startswith(f"{scene} tick 100:"):
                raise
            control = str(error)
        else:
            raise ValueError(f"a changed {scene} digest was accepted")
    return {"source": source, "reference": str(reference.relative_to(ROOT)), "reference_sha256": digest(reference),
            "runs": report_runs, "changed_digest_control": control}


def retain(scene):
    artifact = build("mac-metal", "release")
    [(report, _)] = runs("mac-metal", artifact, None, ("straight",), scene)
    VALIDATE[scene](report, "straight", "mac-metal")
    RETAINED[scene].write_text("\n".join(rows(report)) + "\n")
    return {"scene": scene, "source": identity(), "profile": "release", "mode": "straight",
            "artifact_sha256": digest(artifact), "reference_sha256": digest(RETAINED[scene])}


LEVELS = {"3d": 2_000, "2d": 10_000}
KINDS = ("neighbours", "steering")
WORKERS = ("one", "all")
REPEATS = (1, 2)


def sim2d_crowd_tick():
    record = load_cost_record(SIM2D_COSTS)
    figures = []
    for run in sorted(record["runs"], key=lambda run: run["repeat"]):
        for row in run["rows"]:
            if row["trace"] == "crowd" and row["bodies"] == LEVELS["2d"]:
                figures.append({"repeat": run["repeat"], "parallel": row["parallel"],
                                "tick_median_ms": row["tick_median_ms"],
                                "neighbours_per_tick": row["neighbours_per_tick"]})
    return {"path": str(SIM2D_COSTS.relative_to(ROOT)), "sha256": digest(SIM2D_COSTS),
            "commit": record["commit"], "utc": record["utc"], "load": record["load"], "figures": figures,
            "differs": "SIM-2D times the whole crowd rules tick: its index build, every body's own nearest, "
                       "overlap and swept queries, and its movement. These rows time one part alone: "
                       "the neighbour pass over an index built beforehand, or the steering from gathered lists."}


def build_wildlife_cost():
    """The proving ground's wildlife cost run (NPC WP3.4), in release."""
    args = [*CARGO, "build", "--locked", "--offline", "--release", "-p", "v1-game", "--example", "wildlife_cost"]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True, stdout=sys.stderr)
    return ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release/examples/wildlife_cost"


# WP3's passes timed for a crossing tick, and the counts each run gives.
WILDLIFE_PASSES = ("paths", "neighbours", "steering", "avoidance")
WILDLIFE_COUNTS = ("neighbours_read", "edges_read", "paths_asked", "next_corner_questions")


def check_wildlife_rows(label, report):
    """WP3's rows: each pass's time for a crossing tick, and the counts, from a whole crossing."""
    if not isinstance(report, dict):
        raise ValueError(f"{label}: missing the wildlife report")
    for name in ("ticks", "herd", "birds"):
        if not (isinstance(report.get(name), int) and report[name] > 0):
            raise ValueError(f"{label}: missing {name}")
    passes = {row.get("pass"): row for row in report.get("rows", [])}
    for name in WILDLIFE_PASSES:
        times = (passes.get(name) or {}).get("ms") or {}
        if not all(isinstance(times.get(k), (int, float)) for k in ("mean", "p50", "p95", "max")):
            raise ValueError(f"{label}: missing the {name} row")
    counts = report.get("counts") or {}
    for name in WILDLIFE_COUNTS:
        count = counts.get(name) or {}
        if not (isinstance(count.get("total"), int) and count["total"] > 0) or not isinstance(
                (count.get("per_tick") or {}).get("mean"), (int, float)):
            raise ValueError(f"{label}: missing the {name} count")


def performance_cores():
    return int(command(["sysctl", "-n", "hw.perflevel0.logicalcpu"]).strip())


def measure(output, work_package="WP1"):
    cores = performance_cores()
    artifact = build_wildlife_cost() if work_package == "WP3" else build("mac-metal", "release", costs=True)
    rows_argument = (
        []
        if work_package == "WP1"
        else ["population"]
        if work_package == "WP6"
        else ["avoidance"]
    )
    environment = dict(os.environ, RAYON_NUM_THREADS=str(cores))
    record_runs = []
    for repeat in REPEATS:
        if repeat != REPEATS[0]:
            # Load averages refresh every five seconds: space the runs so each samples its own state.
            time.sleep(15)
        source = identity()
        load_before = list(os.getloadavg())
        arguments = [] if work_package == "WP3" else rows_argument
        measured = json.loads(subprocess.check_output([artifact, *arguments], cwd=ROOT, env=environment,
                                                      text=True))
        load_after = list(os.getloadavg())
        record_runs.append({"repeat": repeat, "profile": "release", "commit": source["commit"],
                            "dirty": source["dirty"], "utc": source["utc"], "load_before": load_before,
                            "load_after": load_after, "rows": measured})
    if work_package == "WP1":
        sim2d = sim2d_crowd_tick()
        for run in record_runs:
            for row in run["rows"]:
                if row["level"] == "2d":
                    row["sim2d_crowd_tick"] = sim2d
    record = {**({} if work_package == "WP1" else {"work_package": work_package}), "target": "mac-metal", "machine": identity()["machine"], "rustc": identity()["rustc"],
              "performance_cores": cores, "artifact_sha256": digest(artifact),
              "load_scope": "taken while other builders work; a record, with no claim about speed or scaling",
              "workers": {"one": "the serial executor on the tick caller",
                          "all": "the engine's query-row dispatch: up to seven persistent workers and the caller, "
                                 "with the Rayon pool set to the performance cores"},
              "runs": record_runs}
    if work_package == "WP3":
        record["workers"] = {"one": "the wildlife selection's serial executor on the world lane"}
        record["crossing_scope"] = ("HerdPlan::crossing and FlockPlan::circling over the navigation crop, every "
                                    "tick from the start until the herd has stood along the bank")
    if work_package == "WP2":
        record["density_scope"] = ("opposing groups through one doorway two bodies wide; a locked row is a finding "
                                   "for the design's mechanism 7, not a failure")
    check_costs(record)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    return record


DENSITY_GROUPS = (4, 16, 64)


def check_avoidance_rows(label, rows_):
    """WP2's rows: the avoidance kernel at both levels and worker counts, and the doorway record."""
    kernel = {(row.get("level"), row.get("workers")) for row in rows_ if row.get("kind") == "avoidance"}
    wanted = set(itertools.product(LEVELS, WORKERS))
    groups = sorted(row.get("group") for row in rows_ if row.get("kind") == "density")
    if kernel != wanted or groups != list(DENSITY_GROUPS) or len(rows_) != len(wanted) + len(DENSITY_GROUPS):
        raise ValueError(f"{label}: avoidance rows {sorted(kernel, key=str)}, density groups {groups}")
    for row in rows_:
        if row["kind"] == "avoidance":
            where = f"{label} avoidance {row['level']} {row['workers']}"
            if row.get("bodies") != LEVELS[row["level"]]:
                raise ValueError(f"{where}: expected {LEVELS[row['level']]} bodies")
            if not isinstance(row.get("ms"), (int, float)):
                raise ValueError(f"{where}: missing time")
            counts = row.get("counts") or {}
            if counts.get("solved") != row["bodies"] or counts.get("sources_asked") != row["bodies"]:
                raise ValueError(f"{where}: missing bodies solved or edge-source questions")
            for name in ("neighbours", "edges", "steps"):
                if not (isinstance(counts.get(name), int) and counts[name] > 0):
                    raise ValueError(f"{where}: missing {name}")
        else:
            where = f"{label} density {row['group']}"
            if row.get("bodies") != 2 * row["group"] or row.get("doorway_width") != 2:
                raise ValueError(f"{where}: expected two groups of {row['group']} and a doorway two bodies wide")
            passed, locked, ticks = row.get("passed"), row.get("locked"), row.get("ticks_until_through")
            if not isinstance(passed, int) or not isinstance(locked, bool):
                raise ValueError(f"{where}: missing how many passed or whether the groups were locked")
            # A locked row is a finding, not a failure; it must say how many had passed.
            if locked != (ticks is None) or (not locked and (not isinstance(ticks, int) or passed != row["bodies"])):
                raise ValueError(f"{where}: ticks until through {ticks}, locked {locked}, passed {passed}")


POPULATION_MODES = ("full", "tiered")
POPULATION_MS_KERNELS = ("tiers", "neighbours", "senses", "scoring", "steering", "avoidance")
POPULATION_RUN_KERNELS = ("neighbours", "senses", "scoring", "steering", "avoidance")


def check_population_rows(label, rows_):
    """WP6's rows: 2,000 in 3D and 10,000 in 2D, Full-only and four-tier, one and all workers."""
    keys = {(row.get("level"), row.get("mode"), row.get("workers")) for row in rows_}
    wanted = set(itertools.product(LEVELS, POPULATION_MODES, WORKERS))
    if keys != wanted or len(rows_) != len(wanted):
        raise ValueError(
            f"{label}: population rows missing {sorted(wanted - keys)}, unexpected {sorted(keys - wanted)}"
        )
    for row in rows_:
        where = f"{label} {row['level']} {row['mode']} {row['workers']}"
        if row.get("bodies") != LEVELS[row["level"]]:
            raise ValueError(f"{where}: expected {LEVELS[row['level']]} bodies")
        ms = row.get("ms") or {}
        for k in POPULATION_MS_KERNELS:
            v = ms.get(k)
            if not (isinstance(v, (int, float)) and math.isfinite(v)):
                raise ValueError(f"{where}: missing ms.{k}")
        chars = row.get("characters_in_tier")
        if (
            not isinstance(chars, list)
            or len(chars) != 4
            or not all(isinstance(x, int) and x >= 0 for x in chars)
            or sum(chars) != row["bodies"]
        ):
            raise ValueError(f"{where}: invalid characters_in_tier {chars}")
        if row["mode"] == "full" and chars[0] != row["bodies"]:
            raise ValueError(f"{where}: full mode must have all bodies in Full tier, got {chars}")
        if row["mode"] == "tiered" and any(x <= 0 for x in chars):
            raise ValueError(f"{where}: tiered mode must populate all four tiers, got {chars}")
        kruns = row.get("kernel_runs") or {}
        for k in POPULATION_RUN_KERNELS:
            arr = kruns.get(k)
            if (
                not isinstance(arr, list)
                or len(arr) != 4
                or not all(isinstance(x, int) and x >= 0 for x in arr)
            ):
                raise ValueError(f"{where}: missing kernel_runs.{k}")
        if not (isinstance(row.get("rays_cast"), int) and row["rays_cast"] >= 0):
            raise ValueError(f"{where}: missing rays_cast")


def check_costs(record):
    """Fail on a missing row, count, revision or load; never on a time or a moved checkout."""
    if record.get("target") != "mac-metal":
        raise ValueError("the cost record must come from the Mac")
    runs_ = record.get("runs")
    if not isinstance(runs_, list) or sorted(run.get("repeat") for run in runs_) != list(REPEATS):
        raise ValueError("the cost record needs two separate release runs")
    for run in runs_:
        label = f"run {run['repeat']}"
        commit = run.get("commit")
        if not isinstance(commit, str) or len(commit) != 40:
            raise ValueError(f"{label}: missing source revision")
        for name in ("load_before", "load_after"):
            load = run.get(name)
            if not isinstance(load, list) or len(load) != 3 or not all(
                    isinstance(x, (int, float)) and math.isfinite(x) for x in load):
                raise ValueError(f"{label}: missing machine load {name}")
        if record.get("work_package", "WP1") == "WP2":
            check_avoidance_rows(label, run.get("rows", []))
            continue
        if record.get("work_package", "WP1") == "WP3":
            check_wildlife_rows(label, run.get("rows"))
            continue
        if record.get("work_package", "WP1") == "WP6":
            check_population_rows(label, run.get("rows", []))
            continue
        if record.get("work_package", "WP1") != "WP1":
            raise ValueError(f"no cost rows are defined for {record['work_package']}")
        keys = {(row.get("kind"), row.get("level"), row.get("workers")) for row in run.get("rows", [])}
        wanted = set(itertools.product(KINDS, LEVELS, WORKERS))
        if keys != wanted or len(run["rows"]) != len(wanted):
            raise ValueError(f"{label}: rows missing {sorted(wanted - keys)}, unexpected {sorted(keys - wanted)}")
        for row in run["rows"]:
            where = f"{label} {row['kind']} {row['level']} {row['workers']}"
            if row.get("bodies") != LEVELS[row["level"]]:
                raise ValueError(f"{where}: expected {LEVELS[row['level']]} bodies")
            if not isinstance(row.get("ms"), (int, float)):
                raise ValueError(f"{where}: missing time")
            if row["kind"] == "neighbours":
                counts = row.get("counts") or {}
                if counts.get("queries") != row["bodies"] or not isinstance(counts.get("neighbours"), int):
                    raise ValueError(f"{where}: missing queries or neighbours")
                three_d = row["level"] == "3d"
                for name in ("boxes_examined", "pair_tests"):
                    value = counts.get(name)
                    if three_d and not (isinstance(value, int) and value > 0):
                        raise ValueError(f"{where}: missing {name}")
                    if not three_d and value is not None:
                        raise ValueError(f"{where}: SIM-2D's index returns no {name}, so none is claimed")
            if row["level"] == "2d":
                beside = row.get("sim2d_crowd_tick") or {}
                if not beside.get("figures") or not beside.get("differs"):
                    raise ValueError(f"{where}: SIM-2D's crowd-tick figure and what differs must stand beside it")
    return {"result": "pass", "work_package": record.get("work_package", "WP1"),
            "revisions": [run["commit"] for run in runs_]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    for scene, what in (("herd", "the recorded herd and flock"), ("crowd", "the recorded crowd"),
                        ("bank", "the recorded bank"), ("visit", "the recorded visit"),
                        ("errand", "the recorded errand"), ("watch", "the recorded watch"),
                        ("chase", "the recorded chase"), ("range", "the recorded range")):
        run = commands.add_parser(scene, help=f"compare {what} with the retained digests")
        run.add_argument("--target", required=True, choices=TARGETS)
        run.add_argument("--reference", default=RETAINED[scene], type=Path)
        run.add_argument("--output", type=Path, help="also write the report here")
    keep = commands.add_parser("retain", help="retain a straight, corrected Mac release run's digests")
    keep.add_argument("--scene", default="herd", choices=tuple(RETAINED))
    record = commands.add_parser("why", help="print why a character of a trace chose what it did: the first "
                                             "character at its last scoring when neither is named")
    record.add_argument("--trace", required=True, choices=("bank", "visit", "errand"))
    record.add_argument("--character", type=int, help="the character's slot")
    record.add_argument("--tick", type=int, help="its last record at or before this tick")
    costs = commands.add_parser("costs", help="record two Mac release cost runs, or check a record")
    mode = costs.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path, help="measure and write the record here")
    mode.add_argument("--check", type=Path, help="check a retained record")
    costs.add_argument("--work-package", default="WP1", choices=("WP1", "WP2", "WP3", "WP6"),
                       help="the rows to measure: WP1's neighbour pass and steering, WP2's avoidance, "
                            "WP3's valley herd, or WP6's large population")
    args = parser.parse_args()
    if args.command == "why":
        try:
            text = why(args.trace, args.character, args.tick)
        except (OSError, subprocess.CalledProcessError, RuntimeError) as error:
            print(error, file=sys.stderr)
            return 1
        print(text, end="")
        return 0
    try:
        if args.command in RETAINED:
            report = conform(args.target, args.reference.resolve(), args.command)
        elif args.command == "retain":
            report = retain(args.scene)
        elif args.check:
            report = check_costs(json.loads(args.check.read_text()))
        else:
            report = measure(args.output, args.work_package)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError, RuntimeError) as error:
        print(error, file=sys.stderr)
        return 1
    text = json.dumps(report, indent=2)
    if getattr(args, "output", None) and args.command in RETAINED:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text + "\n")
    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
