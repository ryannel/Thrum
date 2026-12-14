#!/usr/bin/env python3
"""Run navigation vectors and the recorded treks on their targets, and make or check the cell-size comparison, the cost record, the route cost record and the store records."""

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
import time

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
ROUTE_TREK_RETAINED = ROOT / "examples/nav-run/tests/fixtures/route-trek-digests.txt"
ROUTE_WITNESSES = ("arrived", "no_way", "walked_on", "stale_searched", "waiting_ticks")
ROUTE_REWIND_WITNESSES = ("changed_rewinds", "abandoned_shut", "abandoned_served")
LINK_TREK_RETAINED = ROOT / "examples/nav-run/tests/fixtures/link-trek-digests.txt"
LINK_WITNESSES = ("jump_taken", "drop_taken", "ladder_taken", "stale_link")
LINK_REWIND_WITNESSES = ("changed_rewinds", "abandoned_closed")
# Each recorded trace: the runner's command and browser export, its retained
# digests, the witnesses every run counts, those only a rewind gives, and the
# label a refused tick is named with.
TRACES = {
    "reference": ("trek", "trek", TREK_RETAINED, TREK_WITNESSES, REWIND_WITNESSES, "trek"),
    "routes": ("route-trek", "route_trek", ROUTE_TREK_RETAINED, ROUTE_WITNESSES,
               ROUTE_REWIND_WITNESSES, "route trek"),
    "links": ("link-trek", "link_trek", LINK_TREK_RETAINED, LINK_WITNESSES,
              LINK_REWIND_WITNESSES, "link trek"),
}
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


def trek_report(target, artifact, scratch, mode, trace="reference", store=None):
    """One trek run: the browser takes (straight, parallel); the executable takes the mode.

    With a store, the trek's tile store is the cooked store: its root for an
    executable, and its manifest and nav tile products for the browser."""
    command_name, export, *_ = TRACES[trace]
    if target == "chrome-webgpu":
        # The browser driver has already parsed the returned JSON.
        if store:
            return execute(target, artifact, scratch, "trek_stored", mode == "straight",
                           mode == "parallel", store["pack"]["manifest"], store["pack"]["products"])
        return execute(target, artifact, scratch, export, mode == "straight", mode == "parallel")
    extra = ["--store", str(store["root"])] if store else []
    output, details = execute(target, artifact, scratch, command_name, mode, *extra)
    return json.loads(output), details


STORE_COUNTS = ("stored", "built", "refused", "built_before_close", "built_beyond_gate")


def validate_store(report, mode):
    """The stored trek takes every tile from the store until the gate first closes and
    afterwards builds only tiles the gate reaches, refusing none."""
    counts = report.get("store")
    if not counts:
        raise ValueError(f"{mode}: the stored trek reports no store counts")
    missing = [field for field in STORE_COUNTS if field not in counts]
    if missing:
        raise ValueError(f"{mode}: the store counts lack {missing}")
    if counts["stored"] <= 0 or counts["built"] <= 0:
        raise ValueError(f"{mode}: tiles taken from the store and built must both be above zero: {counts}")
    if counts["refused"] or counts["built_before_close"] or counts["built_beyond_gate"]:
        raise ValueError(f"{mode}: a refusal, a tile built before the gate closed or one the gate "
                         f"did not reach: {counts}")
    if counts.get("first_close_tick") is None:
        raise ValueError(f"{mode}: the gate never closed")
    return counts


def cook_store(temp):
    """The nav cook on the Mac writes the trek's cooked store; every target reads that store."""
    mac = build("mac-metal", "release")
    folder = Path(temp) / "cook"
    cook = json.loads(command([mac, "cook-trek", folder]))
    root = folder / "store"
    pack = json.loads(command([mac, "store-pack", root]))
    reference = {}
    for mode in TREK_MODES:
        report = json.loads(command([mac, "trek", mode, "--store", root]))
        reference[mode] = {field: report["store"][field] for field in ("stored", "built")}
    head = root / "HEAD"
    return {"root": root.resolve(), "pack": pack, "cook": cook, "mac_counts": reference,
            "head_sha256": digest(head), "mac_artifact_sha256": digest(mac)}


def validate_trek(report, mode, trace="reference"):
    _, _, _, counted, rewound, label = TRACES[trace]
    witnesses = report["witnesses"]
    for name in counted:
        if witnesses[name] <= 0:
            raise ValueError(f"{mode}: no {label} witness {name}: {witnesses}")
    for name in rewound:
        if (witnesses[name] > 0) != (mode != "straight"):
            raise ValueError(f"{mode}: unexpected {name} count {witnesses[name]}")
    if (report["parallel_jobs"] > 0) != (mode == "parallel"):
        raise ValueError(f"{mode}: unexpected parallel job count {report['parallel_jobs']}")


def trek_rows(report):
    return [f"{tick} {word}" for tick, word in enumerate(report["timeline"], 1)]


def compare_trek(expected, report, label="trek"):
    for tick, (want, got) in enumerate(itertools.zip_longest(expected, trek_rows(report)), 1):
        if want != got:
            raise ValueError(f"{label} tick {tick}: retained {want!r}, got {got!r}")


def retain_trek(trace="reference"):
    retained = TRACES[trace][2]
    artifact = build("mac-metal", "release")
    report, _ = trek_report("mac-metal", artifact, None, "straight", trace)
    validate_trek(report, "straight", trace)
    retained.write_text("\n".join(trek_rows(report)) + "\n")
    return {"source": identity(), "trace": trace, "profile": "release", "mode": "straight",
            "artifact_sha256": digest(artifact), "reference_sha256": digest(retained),
            "ticks": len(report["timeline"]), "witnesses": report["witnesses"]}


def trek(target, reference=None, trace="reference", stored=False):
    if stored and trace != "reference":
        raise ValueError("only the reference trek runs from a cooked store")
    label = TRACES[trace][5]
    reference = reference or TRACES[trace][2]
    source = identity()
    expected = reference.read_text().splitlines()
    if not expected:
        raise ValueError(f"{reference} retains no trek digests")
    profiles = ("release", "debug") if target == "mac-metal" else ("release",)
    modes = TREK_MODES if target == "mac-metal" else ("straight", "rewind")
    runs = []
    SCRATCH.mkdir(parents=True, exist_ok=True)
    store = None
    with tempfile.TemporaryDirectory(dir=SCRATCH) as temp:
        if stored:
            store = cook_store(temp)
        for profile in profiles:
            artifact = build(target, profile)
            for mode in modes:
                report, details = trek_report(target, artifact, Path(temp), mode, trace, store)
                compare_trek(expected, report, label)
                validate_trek(report, mode, trace)
                run = {"target": target, "trace": trace, "profile": profile, "mode": mode,
                       "result": "pass",
                       "ticks": len(report["timeline"]), "witnesses": report["witnesses"],
                       "parallel_jobs": report["parallel_jobs"],
                       "artifact_sha256": digest(artifact), **details}
                if store:
                    counts = validate_store(report, mode)
                    mac = store["mac_counts"][mode]
                    if {field: counts[field] for field in mac} != mac:
                        raise ValueError(f"{profile} {mode}: took {counts['stored']} tiles from the store "
                                         f"and built {counts['built']}; the Mac release run {mac}")
                    run["store"] = counts
                    print(f"{target} {profile} {mode}: stored {counts['stored']} built {counts['built']} "
                          f"refused {counts['refused']}", file=sys.stderr)
                runs.append(run)
            if target == "mac-metal" and profile == "release":
                # The same comparator must refuse one changed retained digest, naming its tick.
                tick = len(expected) // 2 + 1
                changed = expected.copy()
                number, word = changed[tick - 1].split()
                changed[tick - 1] = f"{number} {int(word, 16) ^ 1:016x}"
                try:
                    compare_trek(changed, report, label)
                except ValueError as error:
                    if not str(error).startswith(f"{label} tick {tick}:"):
                        raise
                    control = str(error)
                else:
                    raise ValueError("a changed trek digest was accepted")
    cooked = None
    if store:
        cooked = {"cook": store["cook"], "head_sha256": store["head_sha256"],
                  "nav_tile_products": len(json.loads(store["pack"]["products"])),
                  "mac_counts": store["mac_counts"], "mac_artifact_sha256": store["mac_artifact_sha256"]}
    return {"source": source, "trace": trace, "reference_sha256": digest(reference),
            "store": cooked, "ticks": len(expected),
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


ROUTE_RANGES = ("short", "middle", "valley_long")
ROUTE_PHASES = ("set", "new_goal")
ROUTE_PHASE_FIELDS = ("ticks_until_all", "per_tick", "pass_ms_serving_median", "pass_ms_idle_median")
ROUTE_TICK_FIELDS = ("tick", "run", "served", "waiting", "visited", "coarse", "edges")
ROUTE_COUNT = 2000


def route_cost_run():
    args = [*CARGO, "build", "--locked", "--offline", "--release", "-p", "v1-game",
            "--example", "nav_valley_routes_cost"]
    subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True)
    artifact = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "release/examples/nav_valley_routes_cost"
    load = os.getloadavg()
    output = subprocess.run([str(artifact)], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    run = json.loads(output)
    run["build"] = {"profile": "release", "artifact_sha256": digest(artifact), "cpu_count": os.cpu_count()}
    run["machine_load"] = {"loadavg_1_5_15_before": load, "loadavg_1_5_15_after": os.getloadavg()}
    return run


def serving_us(phase):
    # The earlier record retained aggregate times only. Normalize the same
    # statistic by the mean number served per serving tick in both runs.
    return (1000 * phase["pass_ms_serving_median"] * phase["serving_ticks"]
            / sum(tick["served"] for tick in phase["per_tick"]))


def make_route_costs(output, quiet, default, why, baseline):
    previous = json.loads(baseline.read_text())
    old = {(row["allowance"], phase["phase"]): phase
           for row in previous["run"]["allowances"] for phase in row["phases"]}
    record = {"source": identity(), "level": "the navigation selection's mesh over the valley crop in "
              "examples/v1-game/tests/fixtures/navigation", "quiet": quiet,
              "note": "one release run; times are a tripwire, never a gate",
              "default_allowance": default, "why": why, "run": route_cost_run(),
              "unit": "polygons visited plus coarse nodes settled",
              "comparison": "median serving tick in microseconds divided by mean searches per serving tick",
              "wp7": previous["source"]}
    record["allowances"] = [row["allowance"] for row in record["run"]["allowances"]]
    for row in record["run"]["allowances"]:
        for phase in row["phases"]:
            prior = old[row["allowance"], phase["phase"]]
            phase["us_per_search"] = serving_us(phase)
            phase["wp7_us_per_search"] = serving_us(prior)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    return check_route_costs(output)


def check_route_costs(path):
    """Fail on a missing row or count, never on a time."""
    record = json.loads(path.read_text())
    for field in ("source", "why"):
        if not record.get(field):
            raise ValueError(f"the route cost record has no {field}")
    run = record.get("run") or {}
    for field in ("build", "machine_load"):
        if not run.get(field):
            raise ValueError(f"the route cost record's run has no {field}")
    if run["build"].get("profile") != "release":
        raise ValueError("the route cost record's run is not a release build")
    if run.get("routes") != ROUTE_COUNT:
        raise ValueError(f"the run set {run.get('routes')} routes, not {ROUTE_COUNT}")
    ranges = run.get("ranges") or {}
    if any(not ranges.get(name) for name in ROUTE_RANGES) or sum(ranges.values()) != ROUTE_COUNT:
        raise ValueError(f"the routes' ranges are incomplete: {ranges}")
    rows = run.get("allowances") or []
    if len(rows) < 3:
        raise ValueError(f"the record has {len(rows)} allowances; it needs at least three")
    allowances = [row.get("allowance") for row in rows]
    if (allowances != record.get("allowances") or len(set(allowances)) != len(rows)
            or any(type(a) is not int or a <= 0 for a in allowances)):
        raise ValueError("missing or duplicate allowance")
    if not record.get("unit") or not record.get("wp7") or not record.get("comparison"):
        raise ValueError("missing allowance unit or comparison source")
    if record.get("default_allowance") != run.get("default_allowance"):
        raise ValueError("record and engine defaults disagree")
    if record.get("default_allowance") not in allowances:
        raise ValueError(f"the default allowance {record.get('default_allowance')} is not one measured")
    for row in rows:
        label = f"allowance {row.get('allowance')}"
        phases = {phase.get("phase"): phase for phase in row.get("phases") or []}
        for name in ROUTE_PHASES:
            phase = phases.get(name)
            if phase is None:
                raise ValueError(f"{label} has no {name} phase")
            missing = [field for field in ROUTE_PHASE_FIELDS if field not in phase]
            if missing:
                raise ValueError(f"{label} {name} lacks {missing}")
            if type(phase["ticks_until_all"]) is not int or phase["ticks_until_all"] <= 0:
                raise ValueError(f"{label} {name}: not every route got its path")
            ticks = phase["per_tick"]
            if len(ticks) != phase["ticks_until_all"] + 15:  # last serving tick starts the 16-tick tail
                raise ValueError(f"{label} {name} has {len(ticks)} tick rows")
            for number, tick in enumerate(ticks, 1):
                missing = [field for field in ROUTE_TICK_FIELDS
                           if type(tick.get(field)) is not int or tick[field] < 0]
                if missing or tick["tick"] != number:
                    raise ValueError(f"{label} {name} tick {number} lacks {missing or ['tick']}")
                if tick["run"] != tick["served"] or tick["edges"]:
                    raise ValueError(f"{label} {name} tick {number} discarded work or computed joins")
            if phase.get("serving_ticks") != sum(t["served"] > 0 for t in ticks):
                raise ValueError(f"{label} {name} missing or inconsistent serving count")
            if any(phase.get(k) is None for k in ("us_per_search", "wp7_us_per_search")):
                raise ValueError(f"{label} {name} lacks the serving comparison")
            if sum(tick["served"] for tick in ticks) < ROUTE_COUNT:
                raise ValueError(f"{label} {name} served fewer searches than routes")
            if phase["pass_ms_serving_median"] is None or phase["pass_ms_idle_median"] is None:
                raise ValueError(f"{label} {name} lacks a pass time")
    return {"record": str(path), "allowances": allowances,
            "default_allowance": record["default_allowance"], "result": "pass"}


# NAVIGATION WP3.7 and WP3.8: the selection's cooked tile store on the Mac and in Chrome.
VALLEY_STORE_BINDING = ROOT / "tmp/forest"
VALLEY_STORE_TERRAIN = ROOT / "tmp/forest-store"
VALLEY_STORE_SCRATCH = ROOT / "tmp/nav-store"
# Past the walk's end (120 ticks on the ridge, then about 2,224 walking), so the page runs the
# whole walk as it attaches the selection.
VALLEY_STORE_WALK_TICKS = 2600
VALLEY_STORE_COOK_FIELDS = ("root", "generation", "tiles", "built", "tile_bytes", "store_bytes", "cook_ms")
VALLEY_STORE_RUN_FIELDS = ("ticks", "arrived", "gate_closed_at_tick", "build_ms", "decode_ms", "tiles_built")
VALLEY_STORE_COUNTS = ("stored", "built", "refused", "built_before_gate")
VALLEY_STORE_TAKEN_FIELDS = ("identity", "coord", "digest", "bytes", "request_to_bytes_ms")


def store_example():
    """Build the store example in release and return its path and the build's description."""
    args = [*CARGO, "build", "--locked", "--offline", "--release", "-p", "v1-game", "--example",
            "nav_valley_store", "--message-format=json-render-diagnostics"]
    output = subprocess.run(args, cwd=ROOT, env=cargo_environment(), check=True, capture_output=True,
                            text=True).stdout
    artifact = None
    for line in output.splitlines():
        message = json.loads(line)
        if message.get("reason") == "compiler-artifact" and message["target"]["name"] == "nav_valley_store":
            artifact = Path(message["executable"])
    if artifact is None:
        raise RuntimeError("cargo built no nav_valley_store example")
    return artifact, {"profile": "release", "artifact_sha256": digest(artifact), "cpu_count": os.cpu_count()}


def store_step(artifact, *args):
    load = os.getloadavg()
    output = subprocess.run([str(artifact), *map(str, args)], cwd=ROOT, check=True, capture_output=True,
                            text=True).stdout
    row = json.loads(output)
    row["machine_load"] = {"loadavg_1_5_15_before": load, "loadavg_1_5_15_after": os.getloadavg()}
    return row


def binding_pin(binding):
    valley = json.loads((binding / "valley.json").read_text())
    return {"path": str(binding.relative_to(ROOT) if binding.is_relative_to(ROOT) else binding),
            "valley_json_sha256": digest(binding / "valley.json"), "ground_sha256": digest(binding / "ground.bin"),
            "terrain_root": valley.get("cooked_root"), "terrain_generation": valley.get("cooked_generation")}


def make_store_mac(output, binding, quiet):
    binding = binding.resolve()
    artifact, build_row = store_example()
    VALLEY_STORE_SCRATCH.mkdir(parents=True, exist_ok=True)
    store = VALLEY_STORE_SCRATCH / time.strftime("store-%Y%m%d-%H%M%S")
    if store.exists():
        raise ValueError(f"{store} already exists")
    cook = store_step(artifact, "cook", binding, store)
    runs = [dict(store_step(artifact, "walk", binding), run="no_store"),
            dict(store_step(artifact, "walk", binding, store), run="from_store")]
    record = {"source": identity(), "target": "mac-metal", "build": build_row, "quiet": quiet,
              "level": "the navigation selection over the forest binding, gate open and closed",
              "binding": binding_pin(binding),
              "store": str(store.relative_to(ROOT)),
              "note": "the cook and two separate release walks; times are a tripwire, never a gate",
              "cook": cook, "runs": runs}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    return check_store(output)


def make_store_chrome(output, mac, binding, terrain, web_root):
    mac_record = json.loads(mac.read_text())
    check_store_mac(mac_record, mac)
    store = ROOT / mac_record["store"]
    binding = (binding or ROOT / mac_record["binding"]["path"]).resolve()
    VALLEY_STORE_SCRATCH.mkdir(parents=True, exist_ok=True)
    scratch = Path(tempfile.mkdtemp(prefix="chrome-", dir=VALLEY_STORE_SCRATCH))
    routes = scratch / "routes"
    subprocess.run([sys.executable, "scripts/nav_valley_routes.py", binding, routes], cwd=ROOT, check=True)
    if web_root is None:
        web_root = ROOT / os.environ.get("CARGO_TARGET_DIR", "target") / "v1-game-web-nav-store"
        subprocess.run(["sh", "examples/v1-game/web/build.sh", "--proving"], cwd=ROOT, check=True,
                       env=dict(os.environ, THRUM_V1_WEB_OUTPUT=str(web_root), RUSTC_WRAPPER=""))
    capture = scratch / "capture"
    device_command("chrome", [
        "node", "scripts/capture_v1_browser.mjs", "--scene", "forest", "--mode", "fixed",
        "--forest-binding", str(routes / "binding"), "--forest-store", str(terrain.resolve()),
        "--route-file", str(routes / "nav-above.json"), "--navigation", "on",
        "--navigation-from", str(VALLEY_STORE_WALK_TICKS), "--nav-store", str(store),
        "--web-root", str(web_root), "--output", str(capture)])
    runtime = json.loads((capture / "runtime.json").read_text())
    manifest = json.loads((capture / "manifest.json").read_text())
    if "navigation_store" not in runtime:
        raise ValueError(f"the page gave no navigation store record: {runtime.get('error')}")
    run = dict(runtime["navigation_store"], run="from_store",
               publication_fetch=runtime.get("navigation_store_fetch"))
    record = {"source": identity(), "target": "chrome-webgpu",
              "mac_record": os.path.relpath(mac.absolute(), ROOT), "mac_source": mac_record["source"],
              "store": mac_record["store"], "served_store": manifest.get("nav_store"),
              "binding": binding_pin(binding),
              "browser": manifest.get("browser"), "gpu": (manifest.get("gpu") or {}).get("gpu"),
              "capture": str(capture.relative_to(ROOT)),
              "note": "the proving web build's navigation selection, run past the walk's end as it attaches; "
                      "the dev client fetches the whole publication before the walk asks for a tile, so "
                      "publication_fetch is the network time and request_to_bytes_ms the nav build's wait",
              "runs": [run]}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(record, indent=2) + "\n")
    return check_store(output)


def store_digests(run, rows):
    found = {}
    for row in run.get(rows) or []:
        if not row.get("digest") or row.get("coord") is None:
            raise ValueError(f"{run.get('run')} tile {row.get('identity')} has no digest or place")
        found[row["identity"]] = row["digest"]
    return found


def check_store_run(run, label):
    missing = [field for field in VALLEY_STORE_RUN_FIELDS if field not in run]
    missing += [f"tiles.{name}" for name in VALLEY_STORE_COUNTS if not isinstance((run.get("tiles") or {}).get(name), int)]
    if missing:
        raise ValueError(f"{label} lacks {missing}")
    if not run["arrived"]:
        raise ValueError(f"{label}: the walker did not arrive")
    if run["tiles"]["refused"]:
        raise ValueError(f"{label} refused {run['tiles']['refused']} tiles")
    return run["tiles"]


def check_store_taken(run, label):
    taken = run.get("tiles_taken")
    if taken is None:
        raise ValueError(f"{label} has no tiles_taken rows")
    for row in taken:
        missing = [field for field in VALLEY_STORE_TAKEN_FIELDS if field not in row]
        if missing:
            raise ValueError(f"{label} tile {row.get('identity')} lacks {missing}")
    if run["tiles"]["stored"] <= 0:
        raise ValueError(f"{label} took no tile from the store")
    if run["tiles"]["built_before_gate"]:
        raise ValueError(f"{label} built {run['tiles']['built_before_gate']} tiles before the gate closed")
    return store_digests(run, "tiles_taken")


def check_store_mac(record, path):
    for field in ("source", "build", "binding", "store", "cook"):
        if not record.get(field):
            raise ValueError(f"{path} has no {field}")
    if record["build"].get("profile") != "release":
        raise ValueError(f"{path} is not a release build")
    missing = [field for field in VALLEY_STORE_COOK_FIELDS if field not in record["cook"]]
    if missing:
        raise ValueError(f"the cook lacks {missing}")
    runs = {run.get("run"): run for run in record.get("runs") or []}
    for name in ("no_store", "from_store"):
        if name not in runs:
            raise ValueError(f"{path} has no {name} run")
        if not runs[name].get("machine_load"):
            raise ValueError(f"the {name} run has no machine_load")
        check_store_run(runs[name], name)
    built = store_digests(runs["no_store"], "tiles_built")
    if not built:
        raise ValueError("the no_store run built no tile")
    stored = check_store_taken(runs["from_store"], "from_store")
    if runs["from_store"].get("store", {}).get("root") != record["cook"]["root"]:
        raise ValueError("the from_store run read another publication than the cook's")
    for field in ("ticks", "gate_closed_at_tick"):
        if runs["no_store"][field] != runs["from_store"][field]:
            raise ValueError(f"the store changed the walk's {field}: {runs['no_store'][field]} "
                             f"against {runs['from_store'][field]}")
    for identity_hex, value in stored.items():
        if built.get(identity_hex, value) != value:
            raise ValueError(f"tile {identity_hex} from the store has digest {value}, built {built[identity_hex]}")
    return built, stored, runs


def check_store(path):
    """Fail on a missing row, a tile built before the gate closes from the store, a refusal or a
    differing digest; never on a time."""
    record = json.loads(path.read_text())
    if record.get("target") == "mac-metal":
        _, stored, runs = check_store_mac(record, path)
        return {"record": str(path), "target": "mac-metal", "cook_tiles": record["cook"]["tiles"],
                "store_bytes": record["cook"]["store_bytes"],
                "tiles": {name: run["tiles"] for name, run in runs.items()}, "result": "pass"}
    if record.get("target") != "chrome-webgpu":
        raise ValueError(f"{path} names no known target")
    for field in ("source", "mac_record", "store"):
        if not record.get(field):
            raise ValueError(f"{path} has no {field}")
    mac_path = ROOT / record["mac_record"]
    mac = json.loads(mac_path.read_text())
    built, mac_stored, _ = check_store_mac(mac, mac_path)
    runs = {run.get("run"): run for run in record.get("runs") or []}
    run = runs.get("from_store")
    if run is None:
        raise ValueError(f"{path} has no from_store run")
    check_store_run(run, "chrome from_store")
    taken = check_store_taken(run, "chrome from_store")
    if (run.get("store") or {}).get("root") != mac["cook"]["root"]:
        raise ValueError("Chrome read another publication than the Mac cooked")
    if not (run.get("publication_fetch") or {}).get("origin"):
        raise ValueError("the Chrome run has no publication fetch row")
    mac_digests = {**built, **mac_stored}
    for identity_hex, value in taken.items():
        if identity_hex not in mac_digests:
            raise ValueError(f"Chrome took tile {identity_hex}, which the Mac's runs never had")
        if mac_digests[identity_hex] != value:
            raise ValueError(f"tile {identity_hex}: Chrome digest {value}, Mac {mac_digests[identity_hex]}")
    return {"record": str(path), "target": "chrome-webgpu", "tiles": run["tiles"],
            "digests_compared": len(taken), "result": "pass"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("retain", help="regenerate the retained vectors from a Mac release build")
    run = commands.add_parser("vectors", help="compare a target with the retained vectors")
    run.add_argument("--target", required=True, choices=TARGETS)
    retain_parser = commands.add_parser(
        "retain-trek", help="retain a trace's digests from a straight, corrected Mac release run")
    retain_parser.add_argument("--trace", default="reference", choices=tuple(TRACES))
    trek_parser = commands.add_parser("trek", help="compare a target's trek with the retained digests")
    trek_parser.add_argument("--target", required=True, choices=TARGETS)
    trek_parser.add_argument("--trace", default="reference", choices=tuple(TRACES))
    trek_parser.add_argument("--reference", type=Path, help="retained digests; the trace's own by default")
    trek_parser.add_argument("--store", action="store_true",
                             help="connect the trek's tile store to a store the nav cook wrote on the Mac")
    costs = commands.add_parser("costs", help="make or check the navigation selection's cost record")
    costs_mode = costs.add_mutually_exclusive_group(required=True)
    costs_mode.add_argument("--output", type=Path, help="run two release runs and write the record")
    costs_mode.add_argument("--check", type=Path, help="check a record for every row and count")
    costs.add_argument("--quiet", action="store_true", help="the runs were taken under lock quiet")
    routes = commands.add_parser("routes", help="make or check the route cost record")
    routes_mode = routes.add_mutually_exclusive_group(required=True)
    routes_mode.add_argument("--output", type=Path, help="run a release run and write the record")
    routes_mode.add_argument("--check", type=Path, help="check a record for every row and count")
    routes.add_argument("--baseline", type=Path,
                        default=ROOT / ".orchestrate/evidence/NAVIGATION/WP7/routes.json",
                        help="WP7 route cost record for the per-search comparison")
    routes.add_argument("--quiet", action="store_true", help="the run was taken under lock quiet")
    routes.add_argument("--default", type=int, help="the allowance chosen as the default, for --output")
    routes.add_argument("--why", default="", help="why that allowance, for --output")
    store = commands.add_parser("store", help="make or check a store record (NAVIGATION WP3.7, WP3.8)")
    store_mode = store.add_mutually_exclusive_group(required=True)
    store_mode.add_argument("--output", type=Path, help="cook and run the walk, and write the record")
    store_mode.add_argument("--check", type=Path, help="check a record for every row, count and digest")
    store.add_argument("--target", default="mac-metal", choices=("mac-metal", "chrome-webgpu"))
    store.add_argument("--binding", type=Path, help=f"forest binding; {VALLEY_STORE_BINDING.relative_to(ROOT)} "
                       "on the Mac, the Mac record's in Chrome")
    store.add_argument("--mac", type=Path, help="the Mac store record whose store Chrome reads")
    store.add_argument("--terrain-store", type=Path, default=VALLEY_STORE_TERRAIN,
                       help="the terrain store the binding pins, for the Chrome page")
    store.add_argument("--web-root", type=Path, help="a built proving web page; built when absent")
    store.add_argument("--quiet", action="store_true", help="the Mac runs were taken under lock quiet")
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
            report = retain_trek(args.trace)
        elif args.command == "trek":
            report = trek(args.target, args.reference, args.trace, args.store)
        elif args.command == "routes":
            if args.output and (args.default is None or not args.why):
                parser.error("--output needs --default and --why")
            report = (make_route_costs(args.output, args.quiet, args.default, args.why, args.baseline) if args.output
                      else check_route_costs(args.check))
        elif args.command == "store":
            if args.check:
                report = check_store(args.check)
            elif args.target == "mac-metal":
                report = make_store_mac(args.output, args.binding or VALLEY_STORE_BINDING, args.quiet)
            elif not args.mac:
                parser.error("--target chrome-webgpu needs --mac")
            else:
                report = make_store_chrome(args.output, args.mac, args.binding, args.terrain_store,
                                           args.web_root)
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
